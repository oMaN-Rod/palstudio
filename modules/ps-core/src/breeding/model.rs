//! Core data types for the breeding engine: plain immutable types, no I/O and no
//! save deps. Kept tiny so the wire format (serde here, TS in the frontend)
//! mirrors it 1:1.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Wire label for a passive slot the game fills at random after inheriting from
/// the parents. We can't name that skill ahead of time, so a bred child reports
/// one of these per unknown slot instead of inventing a name.
pub const RANDOM_PASSIVE: &str = "(Random)";

/// IV slots, as `prob::IV_*` bit flags — re-exported here for callers that only
/// need the flags (the solver's candidates, the UI's "which IVs" summary).
pub use super::prob::{IV_ATTACK, IV_DEFENSE, IV_HP};

/// `Wildcard` means "could be either" — bred children start there until a
/// breeding step pins them to the gender it needs. Wire values are title-case
/// ("Male"/"Female"/"Wildcard"/"Unknown"), matching the frontend `PalGender`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Gender {
    #[serde(rename = "Male")]
    Male,
    #[serde(rename = "Female")]
    Female,
    #[serde(rename = "Wildcard")]
    Wildcard,
    #[serde(rename = "Unknown")]
    Unknown,
}

impl Gender {
    /// The title-case wire string (equals the serde serialization).
    pub fn as_value(self) -> &'static str {
        match self {
            Gender::Male => "Male",
            Gender::Female => "Female",
            Gender::Wildcard => "Wildcard",
            Gender::Unknown => "Unknown",
        }
    }

    /// Normalizes arbitrary input (save enum strings, short codes, empty).
    pub fn coerce(raw: Option<&str>) -> Gender {
        let Some(s) = raw else {
            return Gender::Unknown;
        };
        let r = s.trim();
        if r.is_empty() {
            return Gender::Unknown;
        }
        let lower = r.to_ascii_lowercase();
        match lower.as_str() {
            "male" | "m" | "epalgendertype::male" => Gender::Male,
            "female" | "f" | "epalgendertype::female" => Gender::Female,
            "wildcard" | "any" | "both" => Gender::Wildcard,
            _ => Gender::Unknown,
        }
    }

    /// A concrete gender the plan can ask for. `Unknown` is "we weren't told",
    /// which for breeding is as good as either.
    pub fn is_concrete(self) -> bool {
        matches!(self, Gender::Male | Gender::Female)
    }

    /// The gender a pal of the opposite sex has.
    pub fn opposite(self) -> Gender {
        match self {
            Gender::Female => Gender::Male,
            _ => Gender::Female,
        }
    }
}

/// A pal's IVs as the save stores them (0–100). `attack` is the save's
/// `talent_shot`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IvValues {
    #[serde(default)]
    pub hp: u8,
    #[serde(default)]
    pub attack: u8,
    #[serde(default)]
    pub defense: u8,
}

impl IvValues {
    /// Which of the target's IV thresholds this pal can supply, as `IV_*` flags.
    /// Wild IVs are a fresh 0–100 roll, so they never count.
    pub fn relevant_to(&self, target: &IvTarget) -> u8 {
        let mut mask = 0;
        if target.hp.is_some_and(|min| self.hp >= min) {
            mask |= IV_HP;
        }
        if target.attack.is_some_and(|min| self.attack >= min) {
            mask |= IV_ATTACK;
        }
        if target.defense.is_some_and(|min| self.defense >= min) {
            mask |= IV_DEFENSE;
        }
        mask
    }
}

/// Minimum IVs the result must reach. `None` means "don't care".
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IvTarget {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hp: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attack: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub defense: Option<u8>,
}

impl IvTarget {
    /// Drops thresholds at or below zero (the save floor), which say nothing.
    pub fn normalized(self) -> Self {
        let keep = |v: Option<u8>| v.filter(|min| *min > 0);
        Self {
            hp: keep(self.hp),
            attack: keep(self.attack),
            defense: keep(self.defense),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.hp.is_none() && self.attack.is_none() && self.defense.is_none()
    }

    /// The stats that matter, as `IV_*` flags.
    pub fn mask(&self) -> u8 {
        let mut mask = 0;
        if self.hp.is_some() {
            mask |= IV_HP;
        }
        if self.attack.is_some() {
            mask |= IV_ATTACK;
        }
        if self.defense.is_some() {
            mask |= IV_DEFENSE;
        }
        mask
    }
}

/// Free-form provenance for owned pals (nickname / level / instance_id), carried
/// through to the UI badge. Unused by the solver; harmless on selected/wild refs.
#[derive(Debug, Clone, Default)]
pub struct Provenance {
    pub instance_id: Option<Value>,
    pub nickname: Option<Value>,
    pub level: Option<Value>,
    pub owner_uid: Option<Value>,
    /// Always present for owned pals: the raw CharacterID before boss-prefix stripping,
    /// kept distinct from `species` so the UI can show the exact save value.
    pub raw_character_id: Option<Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Owned,
    Selected,
    Wild,
    Bred,
}

impl Origin {
    pub fn as_str(self) -> &'static str {
        match self {
            Origin::Owned => "owned",
            Origin::Selected => "selected",
            Origin::Wild => "wild",
            Origin::Bred => "bred",
        }
    }
}

/// One A+B→child edge inside a chain, flattened for serialization.
///
/// `parent_a`/`parent_b` are tribe strings for display. The lineage refs
/// (`*_step` / `*_source` indices) disambiguate *which* occurrence of a tribe is the
/// parent — a species can appear both as a bred node and as a source leaf in one
/// chain. `*_step` indexes `Chain::steps` (parents are bred earlier, so a lower
/// index); `*_source` indexes `Chain::sources`. Exactly one of the two is `Some`.
#[derive(Debug, Clone, Serialize)]
pub struct BreedingStep {
    pub parent_a: String,
    pub parent_b: String,
    pub child: String,
    pub inherited_passives: Vec<String>,
    pub gender_feasible: bool,
    pub parent_a_step: Option<usize>,
    pub parent_b_step: Option<usize>,
    pub parent_a_source: Option<usize>,
    pub parent_b_source: Option<usize>,
    /// Gender each parent must be for this step. `None` when the parent's own
    /// gender stands (an owned pal) or it was never told to us.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_a_gender: Option<Gender>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_b_gender: Option<Gender>,
    /// Gender this child must be hatched as for the rest of the plan to work.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub child_gender: Option<Gender>,
    /// Per-egg odds of this step's wanted passives and IVs. Gender is not
    /// included; it's folded into `expected_eggs` instead.
    pub chance: f64,
    /// Eggs this step averages, gender included.
    pub expected_eggs: u32,
    /// Expected seconds for this step alone (its parents excluded).
    pub seconds: f64,
}

/// `steps` is a flat, topologically-ordered list (parents before children) rather
/// than a nested tree. `sources` lists the leaf pals the chain consumes, by origin.
#[derive(Debug, Clone, Serialize)]
pub struct Chain {
    pub target: String,
    pub generations: u32,
    pub steps: Vec<BreedingStep>,
    pub final_passives: Vec<String>,
    pub sources: Vec<ChainSource>,
    pub gender_feasible: bool,
    pub matched_passives: Vec<String>,
    /// Eggs the whole chain averages.
    pub expected_eggs: u32,
    /// Expected wall-clock seconds for the whole chain, incubation overlap
    /// included. Chains are ranked by this.
    pub estimate_seconds: f64,
}

/// Shape mirrors the TS `ChainSource`: optional provenance fields are omitted when absent.
#[derive(Debug, Clone, Serialize)]
pub struct ChainSource {
    #[serde(rename = "type")]
    pub source_type: String,
    pub pal: String,
    pub display: String,
    pub gender: String,
    pub passives: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instance_id: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nickname: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner_uid: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw_character_id: Option<Value>,
}

#[derive(Debug, Clone)]
pub struct BreedingSpec {
    pub target_pal: String,
    /// Must be a subset of the child's passives. At most four: a pal has four slots.
    pub required_passives: Vec<String>,
    pub target_gender: Option<Gender>,
    pub max_generations: u32,
    pub max_results: u32,
    /// Cap on the passives a BRED pal may carry beyond the requested ones
    /// (palcalc's `MaxBredIrrelevantPassives`, default 1). Only matters when
    /// passives are requested.
    pub max_irrelevant_passives: u8,
    /// Minimum IVs the result must reach.
    pub required_ivs: IvTarget,
    /// How many caught pals a route may use (palcalc's `MaxWildPals`, default
    /// 1). `None` is unlimited. Only matters when wild pals are on offer.
    pub max_wild_pals: Option<u8>,
}

impl Default for BreedingSpec {
    fn default() -> Self {
        Self {
            target_pal: String::new(),
            required_passives: Vec::new(),
            target_gender: None,
            max_generations: 5,
            max_results: 5,
            max_irrelevant_passives: 1,
            required_ivs: IvTarget::default(),
            max_wild_pals: Some(1),
        }
    }
}

/// `parent_*_gender` is `Some` only for the unique combos the game gates on parent
/// gender (`DT_PalCombiUnique.ParentGenderA/B`) — e.g. CatMage + FoxMage yields a
/// different child depending on which parent is male. Genders are stated relative
/// to this row's own `parent_a`/`parent_b` order.
#[derive(Debug, Clone, Serialize)]
pub struct DirectResult {
    pub parent_a: String,
    pub parent_b: String,
    pub child: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub child_display: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub child_icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub child_gender_prob: Option<GenderProb>,
    pub combo_type: ComboType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_a_gender: Option<Gender>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_b_gender: Option<Gender>,
}

/// A pair usually has exactly one outcome, but a gender-gated unique pair has two,
/// one per gender assignment. Genders are relative to the queried parent order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComboOutcome {
    pub child: String,
    pub parent_a_gender: Option<Gender>,
    pub parent_b_gender: Option<Gender>,
    pub combo_type: ComboType,
}

impl ComboOutcome {
    /// `Wildcard`/`Unknown` count as "could be either", so an unresolved pal keeps
    /// every branch alive.
    pub fn admits(&self, gender_a: Gender, gender_b: Gender) -> bool {
        fn ok(req: Option<Gender>, actual: Gender) -> bool {
            match req {
                None => true,
                Some(want) => {
                    matches!(actual, Gender::Wildcard | Gender::Unknown) || actual == want
                }
            }
        }
        ok(self.parent_a_gender, gender_a) && ok(self.parent_b_gender, gender_b)
    }
}

/// `{"male": p, "female": q}` — serialized as a two-key object.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GenderProb {
    #[serde(default = "default_half")]
    pub male: f64,
    #[serde(default = "default_half")]
    pub female: f64,
}

fn default_half() -> f64 {
    0.5
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ComboType {
    Formula,
    Unique,
}
