//! Breeding calculator handlers. Pure read-only computations over the cached
//! `BreedingDB`; no `Session` access. Both transports (native WS + wasm) serve
//! the same handlers.
//!
//! Save Mode and Selection Mode are unified on the backend: both send a `pals`
//! list tagged by `origin` ("owned" / "selected"); the solver treats them
//! identically.

// `Instant::now()` panics on `wasm32-unknown-unknown` (no system clock). The
// `elapsed_ms` field is diagnostic only, so wasm skips timing instead of
// pulling in a clock crate.
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::{json, Value};

use ps_core::breeding::{
    self, direct_child, direct_parents, direct_partners, solve_detailed, BreedingSpec,
    CompositeSource, Gender, IvTarget, IvValues, OwnedPalInput, OwnedSource, SelectedPalInput,
    SelectedSource, SourceAdapter, WildSource,
};

use crate::dispatcher::HandlerCtx;
use crate::handler_error::HandlerError;
use crate::messages::MessageType;

/// Emits `{error}` under `mt` and returns `Ok`, so a missing/malformed breeding
/// data set surfaces as a structured failure the frontend (which correlates by
/// type) can render — not a generic error frame.
macro_rules! db_or_soft_error {
    ($ctx:expr, $mt:expr) => {
        match $ctx.app.breeding_db() {
            Ok(db) => db,
            Err(e) => {
                $ctx.emitter.emit($mt, &json!({ "error": e.to_string() }));
                return Ok(());
            }
        }
    };
}

pub async fn handle_get_breeding_pals(ctx: &mut HandlerCtx<'_>) -> Result<(), HandlerError> {
    let mt = MessageType::GetBreedingPals;
    let db = db_or_soft_error!(ctx, mt);
    let tribes = db.breedable_tribes();
    let pals: Vec<Value> = tribes
        .iter()
        .map(|tribe| {
            json!({
                "tribe": tribe,
                "display_name": db.display_name(tribe),
                "icon": db.icon_path(tribe),
                "combi_rank": db.combi_rank(tribe),
                "rarity": db.rarity(tribe),
                "gender_prob": db.gender_probability(tribe),
            })
        })
        .collect();
    ctx.emitter
        .emit(mt, &json!({ "pals": pals, "total": tribes.len() }));
    Ok(())
}

#[derive(Debug, Deserialize)]
pub struct DirectChildData {
    pub parent_a: String,
    pub parent_b: String,
}

pub async fn handle_breeding_direct_child(
    data: DirectChildData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let mt = MessageType::BreedingDirectChild;
    let db = db_or_soft_error!(ctx, mt);
    let results = direct_child(db, &data.parent_a, &data.parent_b);
    // `result` stays the single headline answer for back-compat; `results`
    // carries every outcome, which is >1 only for the gender-gated combos.
    ctx.emitter.emit(
        mt,
        &json!({ "result": results.first(), "results": results }),
    );
    Ok(())
}

#[derive(Debug, Deserialize)]
pub struct DirectPartnersData {
    pub parent_a: String,
    pub target_child: String,
}

pub async fn handle_breeding_direct_partners(
    data: DirectPartnersData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let mt = MessageType::BreedingDirectPartners;
    let db = db_or_soft_error!(ctx, mt);
    let partners = direct_partners(db, &data.parent_a, &data.target_child);
    ctx.emitter.emit(mt, &json!({ "partners": partners }));
    Ok(())
}

#[derive(Debug, Deserialize)]
pub struct DirectParentsData {
    pub target_child: String,
}

pub async fn handle_breeding_direct_parents(
    data: DirectParentsData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let mt = MessageType::BreedingDirectParents;
    let db = db_or_soft_error!(ctx, mt);
    let parents = direct_parents(db, &data.target_child);
    ctx.emitter.emit(mt, &json!({ "parents": parents }));
    Ok(())
}

#[derive(Debug, Deserialize)]
pub struct ChainRequest {
    pub target_pal: String,
    /// Passive skill ids the result must have (as saves store them, e.g.
    /// `MoveSpeed_up_2` for Runner). Matched case-insensitively. At most four:
    /// a pal has four passive slots.
    #[serde(default)]
    pub required_passives: Vec<String>,
    pub target_gender: Option<String>,
    #[serde(default = "default_max_generations")]
    pub max_generations: u32,
    #[serde(default = "default_max_results")]
    pub max_results: u32,
    #[serde(default)]
    pub pals: Vec<PalInput>,
    #[serde(default)]
    pub include_wild: bool,
    /// Cap on the passives a BRED pal may carry beyond the requested ones
    /// (palcalc's `MaxBredIrrelevantPassives`). Only matters when passives
    /// are requested.
    #[serde(default = "default_max_irrelevant")]
    pub max_irrelevant_passives: u8,
    /// Minimum IVs the result must reach. Left-out stats are "don't care".
    #[serde(default)]
    pub required_ivs: Option<IvTarget>,
    /// How many caught pals a route may use (palcalc's `MaxWildPals`). Absent
    /// means 1; an explicit `null` means unlimited.
    #[serde(default = "default_max_wild")]
    pub max_wild_pals: Option<u8>,
}

fn default_max_generations() -> u32 {
    5
}

fn default_max_results() -> u32 {
    5
}

fn default_max_irrelevant() -> u8 {
    1
}

fn default_max_wild() -> Option<u8> {
    Some(1)
}

/// `origin` distinguishes owned (save) vs selected (theoretical) for display
/// badges and source-adapter routing. Unrecognized origins default to "owned".
#[derive(Debug, Deserialize)]
pub struct PalInput {
    pub character_id: String,
    pub gender: Option<String>,
    #[serde(default)]
    pub passive_skills: Vec<String>,
    #[serde(default)]
    pub origin: String,
    /// `{hp, attack, defense}`; `attack` is the save's `talent_shot`. Left out
    /// when no IVs are requested or the pal's IVs are unknown.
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

/// Passive ids as the game data spells them, by lower-cased id. The frontend
/// looks skills up case-insensitively because sources don't agree on casing, so
/// a requested "Runner" must still match whatever the save calls it.
fn passive_id_index(game_data: &ps_core::gamedata::GameData) -> HashMap<String, String> {
    let mut index = HashMap::new();
    if let Some(Value::Object(skills)) = game_data.get("passive_skills") {
        for id in skills.keys() {
            index
                .entry(id.to_ascii_lowercase())
                .or_insert_with(|| id.clone());
        }
    }
    index
}

fn canonical_passive(id: &str, index: &HashMap<String, String>) -> String {
    let trimmed = id.trim();
    index
        .get(&trimmed.to_ascii_lowercase())
        .cloned()
        .unwrap_or_else(|| trimmed.to_string())
}

pub async fn handle_breeding_chain(
    data: ChainRequest,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let mt = MessageType::BreedingChain;
    let db = db_or_soft_error!(ctx, mt);
    #[cfg(not(target_arch = "wasm32"))]
    let start = Instant::now();

    let passive_ids = passive_id_index(&ctx.app.game_data);
    let mut warnings: Vec<String> = Vec::new();

    let target = breeding::normalize_species(Some(data.target_pal.trim())).to_string();
    if !db.is_breedable(&target) {
        ctx.emitter.emit(
            mt,
            &json!({
                "chains": [],
                "total": 0,
                "warnings": [format!("{target:?} is not in the breeding table")],
                "stats": null,
            }),
        );
        return Ok(());
    }

    // A pal has four passive slots, so a longer list can never be satisfied;
    // solve() returns nothing for it, and the warning says why.
    let mut required: Vec<String> = Vec::new();
    for id in &data.required_passives {
        let id = canonical_passive(id, &passive_ids);
        if !id.is_empty() && !required.contains(&id) {
            required.push(id);
        }
    }
    if required.len() > 4 {
        warnings.push(format!(
            "A pal can only hold 4 passive skills, so {} cannot all be bred onto one",
            required.len()
        ));
    }

    let mut owned: Vec<OwnedPalInput> = Vec::new();
    let mut selected: Vec<SelectedPalInput> = Vec::new();
    for pal in &data.pals {
        let passives: Vec<String> = pal
            .passive_skills
            .iter()
            .map(|id| canonical_passive(id, &passive_ids))
            .collect();
        let species = breeding::normalize_species(Some(pal.character_id.trim()));
        if pal.origin == "selected" {
            if species.is_empty() {
                continue;
            }
            if !db.is_breedable(&species) {
                warnings.push(format!("{species:?} is not in the breeding table; skipped"));
                continue;
            }
            selected.push(SelectedPalInput {
                species,
                gender: pal.gender.clone(),
                passives,
                ivs: pal.ivs,
            });
        } else {
            owned.push(OwnedPalInput {
                character_id: species,
                gender: pal.gender.clone(),
                passive_skills: passives,
                ivs: pal.ivs,
                instance_id: pal.instance_id.clone(),
                nickname: pal.nickname.clone(),
                level: pal.level.clone(),
                owner_uid: pal.owner_uid.clone(),
            });
        }
    }

    let mut adapters: Vec<Box<dyn SourceAdapter>> = Vec::new();
    if !owned.is_empty() {
        adapters.push(Box::new(OwnedSource::new(owned)));
    }
    if !selected.is_empty() {
        adapters.push(Box::new(SelectedSource::new(selected)));
    }
    if data.include_wild {
        adapters.push(Box::new(WildSource::new()));
    }
    let composite = CompositeSource::new(adapters);

    let spec = BreedingSpec {
        target_pal: target,
        required_passives: required,
        target_gender: data
            .target_gender
            .as_deref()
            .map(|g| Gender::coerce(Some(g))),
        // The UI offers 1–6 generations and 1–10 results; clamp so a
        // hand-crafted request can't ask for a search that runs for minutes.
        max_generations: data.max_generations.clamp(1, 8),
        max_results: data.max_results.clamp(1, 25),
        max_irrelevant_passives: data.max_irrelevant_passives.min(4),
        required_ivs: data.required_ivs.unwrap_or_default(),
        max_wild_pals: data.max_wild_pals,
    };

    let (chains, stats) = solve_detailed(db, &composite, &spec);
    #[cfg(not(target_arch = "wasm32"))]
    let elapsed_ms = serde_json::Value::from(start.elapsed().as_millis() as u64);
    #[cfg(target_arch = "wasm32")]
    let elapsed_ms = serde_json::Value::Null;

    ctx.emitter.emit(
        mt,
        &json!({
            "chains": chains,
            "total": chains.len(),
            "elapsed_ms": elapsed_ms,
            "warnings": warnings,
            "stats": stats,
        }),
    );
    Ok(())
}
