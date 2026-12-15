//! Static game-data handlers: forward data/json/* files, merged with the
//! l10n table for the current settings language.

use serde_json::{json, Map, Value};

use ps_core::gamedata::GameData;

use crate::dispatcher::HandlerCtx;
use crate::handler_error::HandlerError;
use crate::messages::MessageType;

async fn current_language(ctx: &HandlerCtx<'_>) -> Result<String, HandlerError> {
    Ok(ps_db::settings::get_settings(&*ctx.app.driver)
        .await?
        .language)
}

fn object_table(game_data: &GameData, key: &str) -> Map<String, Value> {
    game_data
        .get(key)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

fn raw_file(game_data: &GameData, key: &str) -> Value {
    game_data.get(key).cloned().unwrap_or_else(|| json!({}))
}

fn string_or(entry: Option<&Value>, field: &str, fallback: &str) -> Value {
    entry
        .and_then(|value| value.get(field))
        .cloned()
        .unwrap_or_else(|| Value::String(fallback.to_string()))
}

/// Wire shape `{id, localized_name, description, details}`, shared by the
/// active_skills / passive_skills / technologies responses.
fn skill_style_table(game_data: &GameData, language: &str, file: &str) -> Value {
    let base = object_table(game_data, file);
    let localization = object_table(game_data, &format!("l10n/{language}/{file}"));
    let mut merged = Map::new();
    for (entry_id, details) in base {
        let l10n_entry = localization.get(&entry_id);
        merged.insert(
            entry_id.clone(),
            json!({
                "id": entry_id,
                "localized_name": string_or(l10n_entry, "localized_name", &entry_id),
                "description": string_or(l10n_entry, "description", ""),
                "details": details,
            }),
        );
    }
    Value::Object(merged)
}

pub async fn handle_get_active_skills(ctx: &mut HandlerCtx<'_>) -> Result<(), HandlerError> {
    let language = current_language(ctx).await?;
    let payload = skill_style_table(&ctx.app.game_data, &language, "active_skills");
    ctx.emitter.emit(MessageType::GetActiveSkills, &payload);
    Ok(())
}

pub async fn handle_get_passive_skills(ctx: &mut HandlerCtx<'_>) -> Result<(), HandlerError> {
    let language = current_language(ctx).await?;
    let payload = skill_style_table(&ctx.app.game_data, &language, "passive_skills");
    ctx.emitter.emit(MessageType::GetPassiveSkills, &payload);
    Ok(())
}

pub async fn handle_get_technologies(ctx: &mut HandlerCtx<'_>) -> Result<(), HandlerError> {
    let language = current_language(ctx).await?;
    let payload = skill_style_table(&ctx.app.game_data, &language, "technologies");
    ctx.emitter.emit(MessageType::GetTechnologies, &payload);
    Ok(())
}

/// Wire shape `{localized_name, **details}` — only `localized_name` comes
/// from the l10n entry; every other field is spread from the base entry.
pub async fn handle_get_elements(ctx: &mut HandlerCtx<'_>) -> Result<(), HandlerError> {
    let language = current_language(ctx).await?;
    let base = object_table(&ctx.app.game_data, "elements");
    let localization = object_table(&ctx.app.game_data, &format!("l10n/{language}/elements"));
    let mut merged = Map::new();
    for (element_id, details) in base {
        let mut entry = Map::new();
        entry.insert(
            "localized_name".into(),
            string_or(localization.get(&element_id), "localized_name", &element_id),
        );
        if let Some(detail_fields) = details.as_object() {
            for (field, value) in detail_fields {
                entry.insert(field.clone(), value.clone());
            }
        }
        merged.insert(element_id, Value::Object(entry));
    }
    ctx.emitter
        .emit(MessageType::GetElements, &Value::Object(merged));
    Ok(())
}

/// Wire shape `{id, details, info}`, where `info` is the whole l10n entry.
pub async fn handle_get_items(ctx: &mut HandlerCtx<'_>) -> Result<(), HandlerError> {
    let language = current_language(ctx).await?;
    let base = object_table(&ctx.app.game_data, "items");
    let localization = object_table(&ctx.app.game_data, &format!("l10n/{language}/items"));
    let mut merged = Map::new();
    for (item_id, details) in base {
        let info = localization
            .get(&item_id)
            .cloned()
            .unwrap_or_else(|| json!({"localized_name": item_id, "description": ""}));
        merged.insert(
            item_id.clone(),
            json!({"id": item_id, "details": details, "info": info}),
        );
    }
    ctx.emitter
        .emit(MessageType::GetItems, &Value::Object(merged));
    Ok(())
}

/// `quest_type` and `rewards` are always present on the wire, defaulting to
/// "Main" / `{}` so the frontend never has to null-check them.
pub async fn handle_get_missions(ctx: &mut HandlerCtx<'_>) -> Result<(), HandlerError> {
    let language = current_language(ctx).await?;
    let base = object_table(&ctx.app.game_data, "missions");
    let localization = object_table(&ctx.app.game_data, &format!("l10n/{language}/missions"));
    let mut merged = Map::new();
    for (mission_id, details) in base {
        let l10n_entry = localization.get(&mission_id);
        let quest_type = details
            .get("quest_type")
            .and_then(Value::as_str)
            .map(|raw| raw.strip_prefix("EPalQuestType::").unwrap_or(raw))
            .unwrap_or("Main");
        merged.insert(
            mission_id.clone(),
            json!({
                "id": mission_id,
                "localized_name": string_or(l10n_entry, "localized_name", &mission_id),
                "description": string_or(l10n_entry, "description", ""),
                "quest_type": quest_type,
                "rewards": details.get("rewards").cloned().unwrap_or_else(|| json!({})),
            }),
        );
    }
    ctx.emitter
        .emit(MessageType::GetMissions, &Value::Object(merged));
    Ok(())
}

/// Wire shape `{localized_name, description, **details}`.
pub async fn handle_get_buildings(ctx: &mut HandlerCtx<'_>) -> Result<(), HandlerError> {
    let language = current_language(ctx).await?;
    let base = object_table(&ctx.app.game_data, "buildings");
    let localization = object_table(&ctx.app.game_data, &format!("l10n/{language}/buildings"));
    let mut merged = Map::new();
    for (building_id, details) in base {
        let l10n_entry = localization.get(&building_id);
        let mut entry = Map::new();
        entry.insert(
            "localized_name".into(),
            string_or(l10n_entry, "localized_name", &building_id),
        );
        entry.insert(
            "description".into(),
            string_or(l10n_entry, "description", ""),
        );
        if let Some(detail_fields) = details.as_object() {
            for (field, value) in detail_fields {
                entry.insert(field.clone(), value.clone());
            }
        }
        merged.insert(building_id, Value::Object(entry));
    }
    ctx.emitter
        .emit(MessageType::GetBuildings, &Value::Object(merged));
    Ok(())
}

pub async fn handle_get_work_suitability(ctx: &mut HandlerCtx<'_>) -> Result<(), HandlerError> {
    let language = current_language(ctx).await?;
    let payload = raw_file(
        &ctx.app.game_data,
        &format!("l10n/{language}/work_suitability"),
    );
    ctx.emitter.emit(MessageType::GetWorkSuitability, &payload);
    Ok(())
}

pub async fn handle_get_exp_data(ctx: &mut HandlerCtx<'_>) -> Result<(), HandlerError> {
    let payload = raw_file(&ctx.app.game_data, "exp");
    ctx.emitter.emit(MessageType::GetExpData, &payload);
    Ok(())
}

/// Localization is merged INTO the base entry (rather than nested under a sub-object),
/// so every relic on the wire carries `localized_name` and `description` alongside its
/// rank table. Same shape as `handle_get_pals`.
pub async fn handle_get_relic_data(ctx: &mut HandlerCtx<'_>) -> Result<(), HandlerError> {
    let language = current_language(ctx).await?;
    let base = object_table(&ctx.app.game_data, "relic_data");
    let localization = object_table(&ctx.app.game_data, &format!("l10n/{language}/relics"));
    let mut merged = Map::new();
    for (relic_key, mut entry_value) in base {
        let entry = entry_value.as_object_mut().ok_or_else(|| {
            HandlerError::Other(format!(
                "relic_data.json entry {relic_key} is not an object"
            ))
        })?;
        let l10n_entry = localization.get(&relic_key);
        entry.insert(
            "localized_name".into(),
            string_or(l10n_entry, "localized_name", &relic_key),
        );
        entry.insert(
            "description".into(),
            string_or(l10n_entry, "description", "No description available"),
        );
        merged.insert(relic_key, entry_value);
    }
    ctx.emitter
        .emit(MessageType::GetRelicData, &Value::Object(merged));
    Ok(())
}

pub async fn handle_get_friendship_data(ctx: &mut HandlerCtx<'_>) -> Result<(), HandlerError> {
    let payload = raw_file(&ctx.app.game_data, "friendship");
    ctx.emitter.emit(MessageType::GetFriendshipData, &payload);
    Ok(())
}

pub async fn handle_get_map_object_footprints(
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let payload = raw_file(&ctx.app.game_data, "map_object_footprints");
    ctx.emitter
        .emit(MessageType::GetMapObjectFootprints, &payload);
    Ok(())
}

#[derive(Debug, serde::Deserialize)]
pub struct GetBaseStructuresData {
    pub base_id: uuid::Uuid,
}

/// Every outcome answers under `get_base_structures`, so the frontend's
/// request/response correlation resolves — a malformed or missing `base_id`
/// is a soft `{"error": ...}` payload, never the dispatcher's hard `error`
/// frame nor an empty list the map would render as "nothing built here".
pub async fn handle_get_base_structures(
    data: Value,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let request: GetBaseStructuresData = match serde_json::from_value(data) {
        Ok(request) => request,
        Err(error) => {
            ctx.emitter.emit(
                MessageType::GetBaseStructures,
                &json!({"error": format!("Invalid base_structures request: {error}")}),
            );
            return Ok(());
        }
    };
    let Some(session) = ctx.session.save.as_ref() else {
        ctx.emitter.emit(
            MessageType::GetBaseStructures,
            &json!({"base_id": request.base_id, "error": "No save file loaded"}),
        );
        return Ok(());
    };
    let structures = ps_core::domain::guild::base_structures(session, request.base_id);
    ctx.emitter.emit(
        MessageType::GetBaseStructures,
        &json!({"base_id": request.base_id, "structures": structures}),
    );
    Ok(())
}

pub async fn handle_get_bosses(ctx: &mut HandlerCtx<'_>) -> Result<(), HandlerError> {
    let payload = raw_file(&ctx.app.game_data, "bosses");
    ctx.emitter.emit(MessageType::GetBosses, &payload);
    Ok(())
}

pub async fn handle_get_dungeons(ctx: &mut HandlerCtx<'_>) -> Result<(), HandlerError> {
    let payload = raw_file(&ctx.app.game_data, "dungeons");
    ctx.emitter.emit(MessageType::GetDungeons, &payload);
    Ok(())
}

/// All 405 collectible relics of every `EPalRelicType`; `effigies` is the
/// CapturePower subset of this same table.
pub async fn handle_get_relics(ctx: &mut HandlerCtx<'_>) -> Result<(), HandlerError> {
    let payload = raw_file(&ctx.app.game_data, "relics");
    ctx.emitter.emit(MessageType::GetRelics, &payload);
    Ok(())
}

/// Same merge shape as `handle_get_relic_data`. Watchtowers
/// (`BP_LevelObject_UnlockMapPoint_C`) flow through unchanged — the client
/// branches on `class`.
pub async fn handle_get_fast_travel_points(ctx: &mut HandlerCtx<'_>) -> Result<(), HandlerError> {
    let language = current_language(ctx).await?;
    let base = object_table(&ctx.app.game_data, "fast_travel_points");
    let localization = object_table(
        &ctx.app.game_data,
        &format!("l10n/{language}/fast_travel_points"),
    );
    let mut merged = Map::new();
    for (guid, mut entry_value) in base {
        let entry = entry_value.as_object_mut().ok_or_else(|| {
            HandlerError::Other(format!(
                "fast_travel_points.json entry {guid} is not an object"
            ))
        })?;
        let l10n_entry = localization.get(&guid);
        entry.insert(
            "localized_name".into(),
            string_or(l10n_entry, "localized_name", &guid),
        );
        merged.insert(guid, entry_value);
    }
    ctx.emitter
        .emit(MessageType::GetFastTravelPoints, &Value::Object(merged));
    Ok(())
}

pub async fn handle_get_effigies(ctx: &mut HandlerCtx<'_>) -> Result<(), HandlerError> {
    let payload = raw_file(&ctx.app.game_data, "effigies");
    ctx.emitter.emit(MessageType::GetEffigies, &payload);
    Ok(())
}

/// The marker-layer artifacts `get_map_layer` will serve. A request names a
/// file to read off disk, so an id outside this list is refused rather than
/// resolved as a path.
const MAP_LAYERS: [&str; 13] = [
    "fast_travel_points",
    "dungeons",
    "bosses",
    "relics",
    "effigies",
    "towers",
    "notes",
    "eggs_spawners",
    "chests",
    "camps",
    "ancient_ruins",
    "kinship_peach",
    "skill_fruits",
];

#[derive(Debug, serde::Deserialize)]
pub struct GetMapLayerData {
    pub layers: Vec<String>,
}

/// Folds `localized_name` onto each entry of a marker artifact from
/// `l10n/{language}/{artifact}`. Driven by the l10n file's existence, so an
/// artifact gains names the moment its table ships — no list to keep in step.
///
/// Three cases serve the artifact untouched instead:
/// - no l10n table for this artifact, or none for this language;
/// - a top-level ARRAY (`eggs_spawners`, `camps`), whose entries carry no ids to
///   key a merge on — inventing one would tie the wire shape to array order;
/// - an entry the l10n table does not cover. Unlike the per-artifact handlers,
///   which fall back to the entry's own key as its display name, this path can
///   be pointed at a table that was never meant for it: `l10n/{lang}/relics.json`
///   keys by relic TYPE, while the `relics` artifact keys by marker instance
///   id — zero keys in common. A blanket fallback would hand every marker its
///   own GUID as a name.
fn localized_map_layer(game_data: &GameData, language: &str, artifact: &str) -> Value {
    let raw = raw_file(game_data, artifact);
    let Some(localization) = game_data
        .get(&format!("l10n/{language}/{artifact}"))
        .and_then(Value::as_object)
    else {
        return raw;
    };
    let Value::Object(base) = raw else {
        return raw;
    };
    let mut merged = Map::new();
    for (entry_id, mut entry_value) in base {
        let localized_name = localization
            .get(&entry_id)
            .and_then(|l10n_entry| l10n_entry.get("localized_name"));
        if let (Some(entry), Some(localized_name)) = (entry_value.as_object_mut(), localized_name) {
            entry.insert("localized_name".into(), localized_name.clone());
        }
        merged.insert(entry_id, entry_value);
    }
    Value::Object(merged)
}

/// Batched — one request carrying N ids, never N requests — because the
/// frontend correlates responses by message TYPE alone, so two single-layer
/// requests in flight would resolve against each other.
///
/// Every outcome answers under `get_map_layer`, refusals included. An
/// unrecognized id fails the whole request rather than dropping its key: a
/// key the client asked for and never received would leave it waiting forever.
pub async fn handle_get_map_layer(
    data: Value,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let request: GetMapLayerData = match serde_json::from_value(data) {
        Ok(request) => request,
        Err(error) => {
            ctx.emitter.emit(
                MessageType::GetMapLayer,
                &json!({"error": format!("Invalid map_layer request: {error}")}),
            );
            return Ok(());
        }
    };
    if request.layers.is_empty() {
        ctx.emitter.emit(
            MessageType::GetMapLayer,
            &json!({"error": "No map layers requested"}),
        );
        return Ok(());
    }
    // Every id is checked before anything is read, so a refusal never depends
    // on the settings lookup below.
    if let Some(unknown) = request
        .layers
        .iter()
        .find(|layer_id| !MAP_LAYERS.contains(&layer_id.as_str()))
    {
        ctx.emitter.emit(
            MessageType::GetMapLayer,
            &json!({"error": format!("Unknown map layer: {unknown}")}),
        );
        return Ok(());
    }
    let language = current_language(ctx).await?;
    let mut layers = Map::new();
    for layer_id in request.layers {
        let payload = localized_map_layer(&ctx.app.game_data, &language, &layer_id);
        layers.insert(layer_id, payload);
    }
    ctx.emitter
        .emit(MessageType::GetMapLayer, &json!({"layers": layers}));
    Ok(())
}

/// Responds under the `get_active_skills` message type, NOT `get_ui_common`.
/// The frontend correlates on that type — do not "fix" it here.
pub async fn handle_get_ui_common(ctx: &mut HandlerCtx<'_>) -> Result<(), HandlerError> {
    let language = current_language(ctx).await?;
    let payload = raw_file(&ctx.app.game_data, &format!("l10n/{language}/ui"));
    ctx.emitter.emit(MessageType::GetActiveSkills, &payload);
    Ok(())
}

pub async fn handle_get_version(ctx: &mut HandlerCtx<'_>) -> Result<(), HandlerError> {
    // `1.6.0+412.a1b2c3d`: the build metadata tells iterations apart, and version
    // comparison (the update check) ignores it.
    ctx.emitter.emit(MessageType::GetVersion, &crate::build_info::FULL);
    Ok(())
}

/// Localization is merged INTO the base entry (rather than nested under a
/// sub-object), so every pal on the wire carries `localized_name` and
/// `description` alongside its base fields.
pub async fn handle_get_pals(ctx: &mut HandlerCtx<'_>) -> Result<(), HandlerError> {
    let language = current_language(ctx).await?;
    let base = object_table(&ctx.app.game_data, "pals");
    let localization = object_table(&ctx.app.game_data, &format!("l10n/{language}/pals"));
    let mut merged = Map::new();
    for (code_name, mut pal_info) in base {
        let entry = pal_info.as_object_mut().ok_or_else(|| {
            HandlerError::Other(format!("pals.json entry {code_name} is not an object"))
        })?;
        let l10n_entry = localization.get(&code_name);
        if l10n_entry.is_some() {
            entry.insert(
                "localized_name".into(),
                string_or(l10n_entry, "localized_name", &code_name),
            );
            entry.insert(
                "description".into(),
                string_or(l10n_entry, "description", "No description available"),
            );
        } else {
            entry.insert("localized_name".into(), Value::String(code_name.clone()));
            entry.insert(
                "description".into(),
                Value::String("No description available".into()),
            );
        }
        merged.insert(code_name, pal_info);
    }
    ctx.emitter
        .emit(MessageType::GetPals, &Value::Object(merged));
    Ok(())
}

/// `description` is present but `null` when the l10n table has no entry — the
/// frontend distinguishes null from an empty string here.
pub async fn handle_get_lab_research(ctx: &mut HandlerCtx<'_>) -> Result<(), HandlerError> {
    let language = current_language(ctx).await?;
    let base = object_table(&ctx.app.game_data, "lab_research");
    let localization = object_table(&ctx.app.game_data, &format!("l10n/{language}/lab_research"));
    let mut merged = Map::new();
    for (research_id, details) in base {
        let l10n_entry = localization.get(&research_id);
        let description = l10n_entry
            .and_then(|entry| entry.get("description"))
            .cloned()
            .unwrap_or(Value::Null);
        merged.insert(
            research_id.clone(),
            json!({
                "id": research_id,
                "localized_name": string_or(l10n_entry, "localized_name", &research_id),
                "description": description,
                "details": details,
            }),
        );
    }
    ctx.emitter
        .emit(MessageType::GetLabResearch, &Value::Object(merged));
    Ok(())
}

#[cfg(test)]
mod tests;
