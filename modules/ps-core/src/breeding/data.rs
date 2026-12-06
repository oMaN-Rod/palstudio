//! Loads the three breeding JSONs (surfaced via `GameData`) and builds the
//! lookup indexes the rest of the engine needs.
//!
//! `child_to_parents_formula` is keyed child→[parent pairs]; it is inverted once
//! into `pair_formula` for O(1) "A+B → ?" lookups. Unique combos take precedence
//! over formula results, mirroring the game's `DT_PalCombiUnique` precedence.
//!
//! Every species gets a dense `u16` index so the solver's hot path (tens of
//! thousands of pair lookups per generation) never hashes a species name.

use std::collections::HashMap;
use std::sync::Arc;

use serde::Deserialize;

use crate::gamedata::GameData;

use super::effort;
use super::hash::FastBuild;
use super::model::{ComboOutcome, ComboType, DirectResult, Gender, GenderProb};
use super::BreedingError;

#[derive(Debug, Deserialize)]
struct BreedingFile {
    pal_info: HashMap<String, PalInfo>,
    unique_combos: Vec<RawCombo>,
    child_to_parents_formula: HashMap<String, Vec<RawPair>>,
    #[serde(default)]
    child_to_parents_unique: HashMap<String, Vec<RawPair>>,
}

#[derive(Debug, Deserialize)]
struct PalInfo {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    combi_rank: Option<i64>,
    #[serde(default)]
    rarity: Option<i64>,
    #[allow(dead_code)]
    #[serde(default)]
    ignore_combi: bool,
    #[serde(default)]
    icon: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawCombo {
    parent_a: String,
    parent_b: String,
    child: String,
    /// `DT_PalCombiUnique.ParentGenderA`; absent/null for the usual
    /// gender-agnostic combo.
    #[serde(default)]
    parent_a_gender: Option<String>,
    #[serde(default)]
    parent_b_gender: Option<String>,
}

#[derive(Debug, Deserialize, Clone)]
struct RawPair {
    parent_a: String,
    parent_b: String,
    #[serde(default)]
    parent_a_gender: Option<String>,
    #[serde(default)]
    parent_b_gender: Option<String>,
}

fn parse_gender(raw: &Option<String>) -> Option<Gender> {
    raw.as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|s| Gender::coerce(Some(s)))
        .filter(|g| matches!(g, Gender::Male | Gender::Female))
}

#[derive(Debug, Clone)]
pub struct ParentPair {
    pub parent_a: String,
    pub parent_b: String,
    pub parent_a_gender: Option<Gender>,
    pub parent_b_gender: Option<Gender>,
    pub combo_type: ComboType,
}

impl ParentPair {
    /// Re-states the pair with `pinned` as `parent_a`, moving its gender gate with it.
    fn oriented(&self, pinned: &str) -> Option<ParentPair> {
        if self.parent_a == pinned {
            Some(self.clone())
        } else if self.parent_b == pinned {
            Some(ParentPair {
                parent_a: self.parent_b.clone(),
                parent_b: self.parent_a.clone(),
                parent_a_gender: self.parent_b_gender,
                parent_b_gender: self.parent_a_gender,
                combo_type: self.combo_type,
            })
        } else {
            None
        }
    }
}

#[derive(Debug, Deserialize, Default)]
struct MetaFile {
    #[serde(default)]
    gender_prob: HashMap<String, GenderProb>,
    #[allow(dead_code)]
    #[serde(default)]
    breedable_genders: HashMap<String, String>,
    #[serde(default)]
    display_names: HashMap<String, String>,
}

impl Default for GenderProb {
    fn default() -> Self {
        Self {
            male: 0.5,
            female: 0.5,
        }
    }
}

/// Sorted (min, max) pair key — order-independent, `Hash + Eq`.
fn pair_key(a: &str, b: &str) -> (String, String) {
    if a <= b {
        (a.to_string(), b.to_string())
    } else {
        (b.to_string(), a.to_string())
    }
}

fn raw_to_pair(raw: &RawPair, combo_type: ComboType) -> ParentPair {
    ParentPair {
        parent_a: raw.parent_a.clone(),
        parent_b: raw.parent_b.clone(),
        parent_a_gender: parse_gender(&raw.parent_a_gender),
        parent_b_gender: parse_gender(&raw.parent_b_gender),
        combo_type,
    }
}

/// Compared after normalizing parent order, so (A♂,B♀) and (B♀,A♂) are one gate.
fn same_gate(x: &ParentPair, y: &ParentPair) -> bool {
    let norm = |p: &ParentPair| {
        let mut sides = [
            (p.parent_a.clone(), p.parent_a_gender),
            (p.parent_b.clone(), p.parent_b_gender),
        ];
        sides.sort_by(|l, r| {
            l.0.cmp(&r.0)
                .then_with(|| format!("{:?}", l.1).cmp(&format!("{:?}", r.1)))
        });
        sides
    };
    norm(x) == norm(y)
}

fn push_pair(bucket: &mut Vec<ParentPair>, pair: ParentPair) {
    if !bucket.iter().any(|p| same_gate(p, &pair)) {
        bucket.push(pair);
    }
}

/// One thing a pair can produce. Genders are stated relative to the pair's
/// `(low, high)` index order; `forward_idx` flips them for the other order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PairOutcome {
    pub child: u16,
    pub gender_low: Option<Gender>,
    pub gender_high: Option<Gender>,
    pub combo_type: ComboType,
}

impl PairOutcome {
    /// `Wildcard`/`Unknown` count as "could be either", so an unresolved pal
    /// keeps every branch alive.
    pub fn admits(&self, gender_low: Gender, gender_high: Gender) -> bool {
        fn ok(req: Option<Gender>, actual: Gender) -> bool {
            match req {
                None => true,
                Some(want) => {
                    matches!(actual, Gender::Wildcard | Gender::Unknown) || actual == want
                }
            }
        }
        ok(self.gender_low, gender_low) && ok(self.gender_high, gender_high)
    }
}

/// Everything the solver and the UI need to know about one species, by index.
#[derive(Debug, Clone)]
struct SpeciesFacts {
    rarity: Option<i64>,
    male: f64,
    female: f64,
    display: String,
    /// Seconds this species' egg sits in an incubator.
    incubation: f64,
    /// Rough seconds to catch one in the wild.
    catch: f64,
}

pub struct BreedingDB {
    pal_info: HashMap<String, PalInfo>,
    /// Species id → dense index.
    index: HashMap<Arc<str>, u16>,
    species: Vec<Arc<str>>,
    facts: Vec<SpeciesFacts>,
    /// `unique_combos` reindexed by child, for `is_unique_combo`.
    child_to_parents_unique: HashMap<String, Vec<RawPair>>,
    /// Sorted-(a,b) → the formula child. One entry per pair.
    pair_formula: HashMap<(u16, u16), u16, FastBuild>,
    /// Sorted-(a,b) → every unique combo for that pair. Usually one, but a
    /// gender-gated pair has one entry per gender assignment, so this cannot
    /// collapse to a single child the way a plain map would.
    pair_unique: HashMap<(u16, u16), Vec<PairOutcome>, FastBuild>,
    /// child → deduped parent pairs (unique-first, then formula).
    child_to_parents_merged: HashMap<String, Vec<ParentPair>>,
    /// `[from][to]` → fewest breeding steps; `UNREACHABLE` when there is no path.
    min_steps: Vec<Vec<i16>>,
}

/// palcalc's `NotReachableBreedingSteps` sentinel, as shipped in the distance map.
pub const UNREACHABLE: i64 = 10000;

impl BreedingDB {
    /// Keys in `GameData`: `breeding`, `breeding_meta`, `breeding_distance`.
    pub fn from_game_data(game_data: &GameData) -> Result<Self, super::BreedingError> {
        let breeding = game_data
            .get("breeding")
            .ok_or(BreedingError::MissingData("breeding".to_string()))?;
        let meta = game_data
            .get("breeding_meta")
            .ok_or(BreedingError::MissingData("breeding_meta".to_string()))?;
        let distance = game_data
            .get("breeding_distance")
            .ok_or(BreedingError::MissingData("breeding_distance".to_string()))?;

        let breeding_file: BreedingFile = serde_json::from_value(breeding.clone())?;
        let meta_file: MetaFile = serde_json::from_value(meta.clone())?;
        let min_steps_raw: HashMap<String, HashMap<String, i64>> =
            serde_json::from_value(distance.clone())?;

        // Ordinal species order keeps the indices stable across runs, which keeps
        // the solver's output deterministic.
        let species: Vec<Arc<str>> = {
            let mut names: Vec<String> = breeding_file.pal_info.keys().cloned().collect();
            names.sort();
            names.into_iter().map(Arc::<str>::from).collect()
        };
        let index: HashMap<Arc<str>, u16> = species
            .iter()
            .enumerate()
            .map(|(i, s)| (Arc::clone(s), i as u16))
            .collect();
        let n = species.len();
        let facts: Vec<SpeciesFacts> = species
            .iter()
            .map(|s| {
                let info = &breeding_file.pal_info[s.as_ref()];
                let prob = meta_file
                    .gender_prob
                    .get(s.as_ref())
                    .cloned()
                    .unwrap_or_default();
                let display = meta_file
                    .display_names
                    .get(s.as_ref())
                    .cloned()
                    .or_else(|| info.name.clone())
                    .unwrap_or_else(|| s.to_string());
                SpeciesFacts {
                    rarity: info.rarity,
                    male: prob.male,
                    female: prob.female,
                    display,
                    incubation: effort::incubation_seconds(info.rarity),
                    catch: effort::catch_seconds(info.rarity),
                }
            })
            .collect();

        let idx = |name: &str| index.get(name).copied();
        // Rows naming a species outside `pal_info` can't be reached anyway; the
        // distance map only covers indexed species, so drop them up front.
        let mut pair_formula: HashMap<(u16, u16), u16, FastBuild> = HashMap::default();
        for (child, pairs) in &breeding_file.child_to_parents_formula {
            let Some(child_idx) = idx(child) else {
                continue;
            };
            for pair in pairs {
                if let (Some(a), Some(b)) = (idx(&pair.parent_a), idx(&pair.parent_b)) {
                    let key = if a <= b { (a, b) } else { (b, a) };
                    pair_formula.insert(key, child_idx);
                }
            }
        }

        // Unique combos are collected per pair rather than overwriting, so a
        // gender-gated pair keeps both of its children. The generator already
        // orders each row's parents to match `(low, high)`; sort defensively.
        let mut pair_unique: HashMap<(u16, u16), Vec<PairOutcome>, FastBuild> = HashMap::default();
        for combo in &breeding_file.unique_combos {
            let (Some(mut a), Some(mut b), Some(child)) = (
                idx(&combo.parent_a),
                idx(&combo.parent_b),
                idx(&combo.child),
            ) else {
                continue;
            };
            let mut gender_a = parse_gender(&combo.parent_a_gender);
            let mut gender_b = parse_gender(&combo.parent_b_gender);
            if a > b {
                std::mem::swap(&mut a, &mut b);
                std::mem::swap(&mut gender_a, &mut gender_b);
            }
            let outcome = PairOutcome {
                child,
                gender_low: gender_a,
                gender_high: gender_b,
                combo_type: ComboType::Unique,
            };
            let bucket = pair_unique.entry((a, b)).or_default();
            if !bucket.contains(&outcome) {
                bucket.push(outcome);
            }
        }

        // child_to_parents_merged: unique-first, symmetric dedupe. The gender
        // gate is part of the identity, so both CatMage/FoxMage rows survive.
        let mut merged: HashMap<String, Vec<ParentPair>> = HashMap::new();
        for (child, pairs) in &breeding_file.child_to_parents_unique {
            let bucket = merged.entry(child.clone()).or_default();
            for pair in pairs {
                push_pair(bucket, raw_to_pair(pair, ComboType::Unique));
            }
        }
        for (child, pairs) in &breeding_file.child_to_parents_formula {
            let bucket = merged.entry(child.clone()).or_default();
            for pair in pairs {
                push_pair(bucket, raw_to_pair(pair, ComboType::Formula));
            }
        }

        // Dense distance rows. A species the map doesn't mention is unreachable
        // from everywhere but itself.
        let mut min_steps: Vec<Vec<i16>> = vec![vec![UNREACHABLE as i16; n]; n];
        for (from, row) in &min_steps_raw {
            let Some(from_idx) = idx(from) else {
                continue;
            };
            for (to, steps) in row {
                if let Some(to_idx) = idx(to) {
                    min_steps[from_idx as usize][to_idx as usize] = *steps as i16;
                }
            }
        }
        for (i, row) in min_steps.iter_mut().enumerate() {
            row[i] = 0;
        }

        Ok(Self {
            pal_info: breeding_file.pal_info,
            index,
            species,
            facts,
            child_to_parents_unique: breeding_file.child_to_parents_unique,
            pair_formula,
            pair_unique,
            child_to_parents_merged: merged,
            min_steps,
        })
    }

    /// Dense index for a species id, or `None` when it isn't in `pal_info`.
    pub fn index_of(&self, species: &str) -> Option<u16> {
        self.index.get(species).copied()
    }

    pub fn species(&self, idx: u16) -> &str {
        &self.species[idx as usize]
    }

    /// Every known species with its index, in index order.
    pub fn all_species(&self) -> impl Iterator<Item = (u16, &str)> {
        self.species
            .iter()
            .enumerate()
            .map(|(i, name)| (i as u16, name.as_ref()))
    }

    /// Every child a pair can produce, with the gender gate (if any) that
    /// selects it. Genders are stated relative to the queried `(a, b)` order.
    /// Writes at most two outcomes into `out` and returns the filled slice.
    ///
    /// Precedence mirrors the game:
    /// 1. `DT_PalCombiUnique` entries for the pair.
    /// 2. The rank formula.
    ///
    /// Self-pairs are ordinary table rows: the generator runs them through the
    /// same recipe → rank path, which is why `KingWhale + KingWhale` gives
    /// DomeArmorDragon rather than KingWhale. A pair with no row (an unreleased
    /// placeholder) has no outcome — we don't invent "breeds true" for it.
    pub fn forward_idx<'a>(
        &self,
        a: u16,
        b: u16,
        out: &'a mut [PairOutcome; 2],
    ) -> &'a [PairOutcome] {
        let (lo, hi, flip) = if a <= b { (a, b, false) } else { (b, a, true) };
        if let Some(entries) = self.pair_unique.get(&(lo, hi)) {
            let count = entries.len().min(out.len());
            for (slot, entry) in out.iter_mut().zip(entries.iter()) {
                *slot = if flip {
                    PairOutcome {
                        child: entry.child,
                        gender_low: entry.gender_high,
                        gender_high: entry.gender_low,
                        combo_type: entry.combo_type,
                    }
                } else {
                    *entry
                };
            }
            return &out[..count];
        }
        if let Some(child) = self.pair_formula.get(&(lo, hi)) {
            out[0] = PairOutcome {
                child: *child,
                gender_low: None,
                gender_high: None,
                combo_type: ComboType::Formula,
            };
            return &out[..1];
        }
        &out[..0]
    }

    /// Fewest breeding steps `from → to` (`0` for the same pal), or `None`
    /// when no path is known.
    pub fn steps_between(&self, from: u16, to: u16) -> Option<i64> {
        let steps = self.min_steps[from as usize][to as usize] as i64;
        (steps < UNREACHABLE).then_some(steps)
    }

    /// Whether `from` can become `to` within `budget` breeds. The `10000`
    /// unreachable sentinel naturally fails `<= budget` for any sane budget.
    pub fn reachable_idx(&self, from: u16, to: u16, budget: i64) -> bool {
        (self.min_steps[from as usize][to as usize] as i64) <= budget
    }

    /// Same as [`Self::forward_idx`] with species names; empty when either
    /// species is unknown.
    pub fn forward_all(&self, parent_a: &str, parent_b: &str) -> Vec<ComboOutcome> {
        let (Some(a), Some(b)) = (self.index_of(parent_a), self.index_of(parent_b)) else {
            return Vec::new();
        };
        let mut buf = [EMPTY_OUTCOME; 2];
        self.forward_idx(a, b, &mut buf)
            .iter()
            .map(|o| ComboOutcome {
                child: self.species(o.child).to_string(),
                parent_a_gender: o.gender_low,
                parent_b_gender: o.gender_high,
                combo_type: o.combo_type,
            })
            .collect()
    }

    /// Outcomes reachable given concrete parent genders. `Wildcard`/`Unknown`
    /// keeps every branch — an unresolved pal could still turn out either way.
    pub fn forward_gendered(
        &self,
        parent_a: &str,
        gender_a: Gender,
        parent_b: &str,
        gender_b: Gender,
    ) -> Vec<ComboOutcome> {
        self.forward_all(parent_a, parent_b)
            .into_iter()
            .filter(|o| o.admits(gender_a, gender_b))
            .collect()
    }

    /// A + B → child tribe, ignoring gender gates. Returns the first outcome,
    /// so a gender-gated pair reports only one of its two children — prefer
    /// [`Self::forward_all`] anywhere both matter.
    pub fn forward(&self, parent_a: &str, parent_b: &str) -> Option<String> {
        self.forward_all(parent_a, parent_b)
            .into_iter()
            .next()
            .map(|o| o.child)
    }

    pub fn child_to_parents(&self, child: &str) -> &[ParentPair] {
        self.child_to_parents_merged
            .get(child)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// Given Parent A + target child, return the candidate pairs re-stated with
    /// `parent_a` pinned to the first slot (so any gender gate travels with it).
    pub fn reverse(&self, parent_a: &str, target_child: &str) -> Vec<ParentPair> {
        self.child_to_parents(target_child)
            .iter()
            .filter_map(|p| p.oriented(parent_a))
            .collect()
    }

    /// Same pal → 0 steps. Pairs absent from the distance map are unreachable.
    pub fn reachable(&self, start_pal: &str, target_pal: &str, budget: i64) -> bool {
        match (self.index_of(start_pal), self.index_of(target_pal)) {
            (Some(a), Some(b)) => self.reachable_idx(a, b, budget),
            // Nothing is known about an unindexed species; it can only be itself.
            _ => start_pal == target_pal && budget >= 0,
        }
    }

    /// Fewest breeding steps `start → target` by name (palcalc
    /// `MinBreedingSteps`), or `None` when unknown or unreachable.
    pub fn min_steps(&self, start: &str, target: &str) -> Option<i64> {
        let (a, b) = (self.index_of(start)?, self.index_of(target)?);
        self.steps_between(a, b)
    }

    pub fn display_name(&self, tribe: &str) -> String {
        match self.index_of(tribe) {
            Some(idx) => self.display_name_idx(idx).to_string(),
            None => tribe.to_string(),
        }
    }

    pub fn display_name_idx(&self, idx: u16) -> &str {
        &self.facts[idx as usize].display
    }

    pub fn icon_path(&self, tribe: &str) -> Option<String> {
        self.pal_info.get(tribe).and_then(|i| i.icon.clone())
    }

    pub fn combi_rank(&self, tribe: &str) -> Option<i64> {
        self.pal_info.get(tribe).and_then(|i| i.combi_rank)
    }

    /// Rarity (1-10). `None` if absent.
    pub fn rarity(&self, tribe: &str) -> Option<i64> {
        self.pal_info.get(tribe).and_then(|i| i.rarity)
    }

    pub fn rarity_idx(&self, idx: u16) -> Option<i64> {
        self.facts[idx as usize].rarity
    }

    /// `{"male": p, "female": q}`; defaults to 50/50 when unknown.
    pub fn gender_probability(&self, tribe: &str) -> GenderProb {
        match self.index_of(tribe) {
            Some(idx) => self.gender_probability_idx(idx),
            None => GenderProb::default(),
        }
    }

    pub fn gender_probability_idx(&self, idx: u16) -> GenderProb {
        let facts = &self.facts[idx as usize];
        GenderProb {
            male: facts.male,
            female: facts.female,
        }
    }

    /// Seconds this species' egg takes to hatch.
    pub fn incubation_seconds(&self, idx: u16) -> f64 {
        self.facts[idx as usize].incubation
    }

    /// Rough seconds to catch one of these in the wild.
    pub fn catch_seconds(&self, idx: u16) -> f64 {
        self.facts[idx as usize].catch
    }

    /// A pal is breedable if it appears in the combo table at all.
    pub fn is_breedable(&self, tribe: &str) -> bool {
        self.pal_info.contains_key(tribe)
    }

    pub fn breedable_tribes(&self) -> Vec<String> {
        let mut tribes: Vec<String> = self.pal_info.keys().cloned().collect();
        tribes.sort_by(|a, b| {
            self.display_name(a)
                .to_lowercase()
                .cmp(&self.display_name(b).to_lowercase())
        });
        tribes
    }

    pub fn is_unique_combo(&self, parent_a: &str, parent_b: &str, child: &str) -> bool {
        let Some(unique_pairs) = self.child_to_parents_unique.get(child) else {
            return false;
        };
        let key = pair_key(parent_a, parent_b);
        unique_pairs
            .iter()
            .any(|p| pair_key(&p.parent_a, &p.parent_b) == key)
    }

    /// `gender_a`/`gender_b` carry a unique combo's gender gate, if any.
    pub fn direct_result(
        &self,
        parent_a: &str,
        parent_b: &str,
        child: &str,
        combo_type: ComboType,
        gender_a: Option<Gender>,
        gender_b: Option<Gender>,
    ) -> DirectResult {
        DirectResult {
            parent_a: parent_a.to_string(),
            parent_b: parent_b.to_string(),
            child: child.to_string(),
            child_display: Some(self.display_name(child)),
            child_icon: self.icon_path(child),
            child_gender_prob: Some(self.gender_probability(child)),
            combo_type,
            parent_a_gender: gender_a,
            parent_b_gender: gender_b,
        }
    }
}

const EMPTY_OUTCOME: PairOutcome = PairOutcome {
    child: 0,
    gender_low: None,
    gender_high: None,
    combo_type: ComboType::Formula,
};

#[cfg(test)]
mod tests;
