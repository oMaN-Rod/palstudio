//! Source adapters — how the solver gets its initial breeding pool.
//!
//! Save Mode and Selection Mode are the *same solver* with different initial
//! pools. Each adapter just produces a list of `PalRef` leaves; the solver never
//! knows which mode it's in.
//!
//! * [`OwnedSource`]    — Save Mode. One ref per owned pal, carrying its real
//!   gender + passives + IVs + provenance.
//! * [`SelectedSource`] — Selection Mode. The user's theoretical picks, with
//!   whatever gender / passives / IVs they typed. Gender defaults to Wildcard
//!   so the solver treats them as flexible.
//! * [`WildSource`]     — optional. One Wildcard ref per breedable species,
//!   representing "go catch one". Composable via [`CompositeSource`].

use std::collections::HashSet;
use std::sync::Arc;

use serde::Deserialize;
use serde_json::Value;

use super::candidate::{GroupKey, PalRef, Passives, SourcePal};
use super::data::BreedingDB;
use super::model::{Gender, IvTarget, IvValues, Origin, Provenance};

/// What an adapter needs to turn its inputs into candidates: the request (so it
/// knows which passives are wanted and which IVs matter) and a counter that
/// stamps each candidate with its creation order.
pub struct SeedContext<'a> {
    pub db: &'a BreedingDB,
    pub required: &'a [String],
    pub iv_target: &'a IvTarget,
    seq: u32,
}

impl<'a> SeedContext<'a> {
    pub fn new(db: &'a BreedingDB, required: &'a [String], iv_target: &'a IvTarget) -> Self {
        Self {
            db,
            required,
            iv_target,
            seq: 0,
        }
    }

    fn next_seq(&mut self) -> u32 {
        let seq = self.seq;
        self.seq += 1;
        seq
    }

    /// How many candidates adapters have produced so far. The solver continues
    /// the numbering so every candidate's creation order is unique.
    pub fn created(&self) -> u32 {
        self.seq
    }
}

/// Produces the initial `PalRef` leaves for the solver.
pub trait SourceAdapter {
    fn initial_refs(&self, ctx: &mut SeedContext<'_>) -> Vec<Arc<PalRef>>;
}

/// Wraps owned-pal summaries. Accepts the shape the frontend sends for Save
/// Mode: `character_id` (species), `gender` ("Male"/"Female"/"Unknown"),
/// `passive_skills` ([str, ...]), optional `ivs` (`{hp, attack, defense}`), plus
/// optional provenance (`instance_id`, `nickname`, `level`, `owner_uid`).
#[derive(Debug, Default)]
pub struct OwnedSource {
    pals: Vec<OwnedPal>,
}

#[derive(Debug, Deserialize)]
struct OwnedPal {
    character_id: Option<String>,
    #[serde(default)]
    gender: Option<String>,
    #[serde(default)]
    passive_skills: Option<Vec<Value>>,
    #[serde(default)]
    ivs: Option<IvValues>,
    instance_id: Option<Value>,
    nickname: Option<Value>,
    level: Option<Value>,
    owner_uid: Option<Value>,
}

impl OwnedSource {
    pub fn from_values(pals: Vec<Value>) -> Result<Self, super::BreedingError> {
        let parsed: Vec<OwnedPal> = pals
            .into_iter()
            .map(serde_json::from_value::<OwnedPal>)
            .collect::<Result<_, _>>()?;
        Ok(Self { pals: parsed })
    }

    pub fn new(pals: Vec<OwnedPalInput>) -> Self {
        Self {
            pals: pals
                .into_iter()
                .map(|p| OwnedPal {
                    character_id: Some(p.character_id),
                    gender: p.gender,
                    passive_skills: Some(p.passive_skills.into_iter().map(Value::String).collect()),
                    ivs: p.ivs,
                    instance_id: p.instance_id,
                    nickname: p.nickname,
                    level: p.level,
                    owner_uid: p.owner_uid,
                })
                .collect(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct OwnedPalInput {
    pub character_id: String,
    pub gender: Option<String>,
    #[serde(default)]
    pub passive_skills: Vec<String>,
    /// Talent HP / shot / defense exactly as the save stores them.
    #[serde(default)]
    pub ivs: Option<IvValues>,
    #[serde(default)]
    pub instance_id: Option<Value>,
    #[serde(default)]
    pub nickname: Option<Value>,
    #[serde(default)]
    pub level: Option<Value>,
    #[serde(default)]
    pub owner_uid: Option<Value>,
}

impl SourceAdapter for OwnedSource {
    fn initial_refs(&self, ctx: &mut SeedContext<'_>) -> Vec<Arc<PalRef>> {
        let mut refs = Vec::new();
        for pal in &self.pals {
            let raw_cid = pal.character_id.clone().unwrap_or_default();
            let species = normalize_species(Some(&raw_cid));
            let Some(idx) = ctx.db.index_of(&species) else {
                continue;
            };
            let passives =
                Passives::from_skills(clean_passives(pal.passive_skills.as_deref()), ctx.required);
            let ivs = pal.ivs.map_or(0, |iv| iv.relevant_to(ctx.iv_target));
            refs.push(PalRef::source(
                ctx.db,
                SourcePal {
                    species: idx,
                    gender: Gender::coerce(pal.gender.as_deref()),
                    passives,
                    ivs,
                    origin: Origin::Owned,
                    provenance: Provenance {
                        instance_id: pal.instance_id.clone(),
                        nickname: pal.nickname.clone(),
                        level: pal.level.clone(),
                        owner_uid: pal.owner_uid.clone(),
                        raw_character_id: Some(Value::String(raw_cid)),
                    },
                },
                ctx.next_seq(),
            ));
        }
        refs
    }
}

/// User-selected theoretical pals. `gender` omitted → Wildcard. IVs left out
/// can't be counted on for an IV target, so they score as "can't supply".
#[derive(Debug, Default)]
pub struct SelectedSource {
    selected: Vec<SelectedPal>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct SelectedPal {
    species: Option<String>,
    gender: Option<String>,
    #[serde(default)]
    passives: Option<Vec<Value>>,
    #[serde(default)]
    ivs: Option<IvValues>,
}

impl SelectedSource {
    pub fn from_values(pals: Vec<Value>) -> Result<Self, super::BreedingError> {
        let parsed: Vec<SelectedPal> = pals
            .into_iter()
            .map(serde_json::from_value::<SelectedPal>)
            .collect::<Result<_, _>>()?;
        Ok(Self {
            selected: parsed,
            warnings: Vec::new(),
        })
    }

    pub fn new(picks: Vec<SelectedPalInput>) -> Self {
        Self {
            selected: picks
                .into_iter()
                .map(|p| SelectedPal {
                    species: Some(p.species),
                    gender: p.gender,
                    passives: Some(p.passives.into_iter().map(Value::String).collect()),
                    ivs: p.ivs,
                })
                .collect(),
            warnings: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct SelectedPalInput {
    pub species: String,
    pub gender: Option<String>,
    #[serde(default)]
    pub passives: Vec<String>,
    #[serde(default)]
    pub ivs: Option<IvValues>,
}

impl SourceAdapter for SelectedSource {
    fn initial_refs(&self, ctx: &mut SeedContext<'_>) -> Vec<Arc<PalRef>> {
        let mut refs = Vec::new();
        for entry in &self.selected {
            let raw = entry.species.clone().unwrap_or_default();
            let species = normalize_species(Some(&raw));
            let Some(idx) = ctx.db.index_of(&species) else {
                // The adapter trait takes `&self`, so warnings are recorded by the
                // caller (the handler filters unbreedable picks itself).
                continue;
            };
            let gender = entry
                .gender
                .as_deref()
                .filter(|s| !s.is_empty())
                .map(|g| Gender::coerce(Some(g)))
                .unwrap_or(Gender::Wildcard);
            let passives =
                Passives::from_skills(clean_passives(entry.passives.as_deref()), ctx.required);
            let ivs = entry.ivs.map_or(0, |iv| iv.relevant_to(ctx.iv_target));
            refs.push(PalRef::source(
                ctx.db,
                SourcePal {
                    species: idx,
                    gender,
                    passives,
                    ivs,
                    origin: Origin::Selected,
                    provenance: Provenance::default(),
                },
                ctx.next_seq(),
            ));
        }
        refs
    }
}

/// One Wildcard ref per breedable species not in `exclude` — wild-caught pals.
pub struct WildSource {
    exclude: HashSet<String>,
}

impl WildSource {
    pub fn new() -> Self {
        Self {
            exclude: HashSet::new(),
        }
    }

    #[allow(dead_code)]
    pub fn with_exclude(exclude: impl IntoIterator<Item = String>) -> Self {
        Self {
            exclude: exclude.into_iter().collect(),
        }
    }
}

impl Default for WildSource {
    fn default() -> Self {
        Self::new()
    }
}

impl SourceAdapter for WildSource {
    fn initial_refs(&self, ctx: &mut SeedContext<'_>) -> Vec<Arc<PalRef>> {
        let mut refs = Vec::new();
        for (idx, name) in ctx.db.all_species() {
            if self.exclude.contains(name) {
                continue;
            }
            // A wild pal's IVs are a fresh roll, so it never supplies an IV target.
            refs.push(PalRef::source(
                ctx.db,
                SourcePal {
                    species: idx,
                    gender: Gender::Wildcard,
                    passives: Passives::default(),
                    ivs: 0,
                    origin: Origin::Wild,
                    provenance: Provenance::default(),
                },
                ctx.next_seq(),
            ));
        }
        refs
    }
}

/// Merge multiple adapters' refs. De-duplicates candidates that would behave
/// identically as parents (same species, gender, effective passives and IVs).
pub struct CompositeSource {
    adapters: Vec<Box<dyn SourceAdapter>>,
}

impl CompositeSource {
    pub fn new(adapters: Vec<Box<dyn SourceAdapter>>) -> Self {
        Self { adapters }
    }
}

impl SourceAdapter for CompositeSource {
    fn initial_refs(&self, ctx: &mut SeedContext<'_>) -> Vec<Arc<PalRef>> {
        let mut out = Vec::new();
        // The earlier adapter wins: an owned pal beats another with the same
        // traits, since the handler lists owned pals first and they cost nothing.
        let mut seen: HashSet<GroupKey> = HashSet::new();
        for adapter in &self.adapters {
            for ref_pal in adapter.initial_refs(ctx) {
                if seen.insert(ref_pal.group_key()) {
                    out.push(ref_pal);
                }
            }
        }
        out
    }
}

/// Strip boss/predator prefixes so a save's CharacterID maps to its tribe.
/// Saves encode boss pals as `BOSS_Anubis`; the breeding table keys on the
/// bare tribe `Anubis`. Returns "" for falsy input.
pub fn normalize_species(raw: Option<&str>) -> String {
    let Some(s) = raw else {
        return String::new();
    };
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    for (id, species) in [
        ("BOSS_KingWhale_Otomo", "KingWhale"),
        ("BOSS_WorldTreeDragon_otomo", "WorldTreeDragon"),
    ] {
        if trimmed.eq_ignore_ascii_case(id) {
            return species.to_string();
        }
    }
    for prefix in ["BOSS_", "B_O_S_S_"] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            return rest.to_string();
        }
    }
    trimmed.to_string()
}

fn clean_passives(raw: Option<&[Value]>) -> Vec<String> {
    let Some(arr) = raw else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    for v in arr.iter().filter_map(|v| v.as_str()) {
        let s = v.trim();
        if !s.is_empty() && !out.iter().any(|x| x == s) {
            out.push(s.to_string());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_strips_boss_prefixes() {
        assert_eq!(normalize_species(Some("Anubis")), "Anubis");
        assert_eq!(normalize_species(Some("BOSS_Anubis")), "Anubis");
        assert_eq!(normalize_species(Some("B_O_S_S_Anubis")), "Anubis");
        assert_eq!(normalize_species(Some("  Anubis ")), "Anubis");
        assert_eq!(normalize_species(None), "");
        assert_eq!(normalize_species(Some("")), "");
    }

    #[test]
    fn normalize_special_boss_species() {
        for (id, expected) in [
            ("BOSS_KingWhale_Otomo", "KingWhale"),
            ("BOSS_KingWhale_otomo", "KingWhale"),
            ("BOSS_WorldTreeDragon_Otomo", "WorldTreeDragon"),
            ("BOSS_WorldTreeDragon_otomo", "WorldTreeDragon"),
            ("boss_kingwhale_otomo", "KingWhale"),
            ("GYM_KingWhale_Otomo", "GYM_KingWhale_Otomo"),
            ("BOSS_Anubis_Otomo", "Anubis_Otomo"),
            ("BOSS_Anubis", "Anubis"),
        ] {
            assert_eq!(normalize_species(Some(id)), expected);
        }
    }

    #[test]
    fn owned_special_boss_is_available_as_parent() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/json");
        let gd = crate::gamedata::GameData::load(&dir).expect("game data loads");
        let db = BreedingDB::from_game_data(&gd).expect("breeding db builds");
        let source = OwnedSource::from_values(vec![serde_json::json!({
            "character_id": "BOSS_KingWhale_Otomo",
            "instance_id": "owned-king-whale",
            "gender": "Male"
        })])
        .unwrap();
        let iv_target = IvTarget::default();
        let parents = source.initial_refs(&mut SeedContext::new(&db, &[], &iv_target));
        assert_eq!(parents.len(), 1);
        assert_eq!(db.species(parents[0].species), "KingWhale");
        assert_eq!(
            parents[0].provenance.instance_id,
            Some(serde_json::json!("owned-king-whale"))
        );
        assert_eq!(
            parents[0].provenance.raw_character_id,
            Some(serde_json::json!("BOSS_KingWhale_Otomo"))
        );
    }

    #[test]
    fn clean_passives_handles_mixed() {
        let v = vec![
            Value::String("Legend".into()),
            Value::String("  Runner ".into()),
            Value::Null,
            Value::String("".into()),
            Value::String("Runner".into()),
        ];
        let got = clean_passives(Some(&v));
        assert_eq!(got, ["Legend", "Runner"]);
    }

    #[test]
    fn passives_split_requested_from_junk() {
        let required = vec!["Legend".to_string(), "Runner".to_string()];
        let p = Passives::from_skills(
            ["Runner", "Brave", "Legend", "Brave"].map(String::from),
            &required,
        );
        assert_eq!(p.desired, 0b11);
        assert_eq!(
            p.junk_count(),
            1,
            "the same unwanted skill twice is one skill"
        );
        assert_eq!(p.to_wire(&required), ["Legend", "Runner", "Brave"]);
    }

    /// Two owned pals sharing an unwanted skill offer a smaller pool than two
    /// with different ones, which is what makes the wanted passives likelier.
    #[test]
    fn union_dedupes_shared_junk() {
        let required = vec!["Legend".to_string()];
        let a = Passives::from_skills(["Legend", "Brave"].map(String::from), &required);
        let b = Passives::from_skills(["Brave"].map(String::from), &required);
        let c = Passives::from_skills(["Swift"].map(String::from), &required);
        assert_eq!(Passives::union_count(&a, &b), 2);
        assert_eq!(Passives::union_count(&a, &c), 3);
    }
}
