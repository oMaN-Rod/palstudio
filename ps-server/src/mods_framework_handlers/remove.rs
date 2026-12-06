//! Wire handler that removes a framework slot, refusing while dependent
//! frameworks or enabled profile mods still need it.

use serde_json::json;

use crate::dispatcher::HandlerCtx;
use crate::handler_error::HandlerError;
use crate::messages::MessageType;
use crate::mods_handlers::{apply_after_selection, emit_refusal, target_or_refusal};
use crate::services::mods::{detect, LibraryPaths};
use crate::services::ServerServices;

use ps_core::mods::FrameworkKey;

#[derive(Debug, serde::Deserialize)]
pub struct FrameworkRemoveData {
    pub target_id: String,
    pub key: String,
    #[serde(default)]
    pub force: bool,
}

/// Enabled active-profile mods whose library `mod_type` is one of `mod_types`.
/// BPModLoaderMod loads `logicmods` mods, so removing UE4SS breaks them too.
async fn enabled_profile_mods_of_types(
    db: &dyn ps_db::DbDriver,
    target_id: &str,
    mod_types: &[&str],
) -> Result<Vec<String>, ps_db::DbError> {
    let mut found = Vec::new();
    if mod_types.is_empty() {
        return Ok(found);
    }
    let Some(profile) = ps_db::mod_profiles::active_for_target(db, target_id).await? else {
        return Ok(found);
    };
    for entry in ps_db::mod_profiles::mods_of(db, &profile.id).await? {
        if !entry.enabled {
            continue;
        }
        if let Some(row) = ps_db::mod_library::get_mod(db, &entry.mod_id).await? {
            if mod_types.contains(&row.mod_type.as_str()) {
                found.push(entry.mod_id.clone());
            }
        }
    }
    Ok(found)
}

const UE4SS_DEPENDENT_MOD_TYPES: &[&str] = &["ue4ss", "palschema", "hybrid", "logicmods"];

/// Other installed frameworks and enabled profile mods that need `key` to keep
/// working, so a plain `framework_remove` cannot leave them broken underneath.
async fn framework_dependents(
    db: &dyn ps_db::DbDriver,
    target_id: &str,
    key: FrameworkKey,
) -> Result<Vec<String>, ps_db::DbError> {
    let mut dependents = Vec::new();
    let profile_mod_types: &[&str] = match key {
        FrameworkKey::Ue4ss => {
            for other in [FrameworkKey::PalSchema, FrameworkKey::Amity] {
                if ps_db::mod_profiles::framework_of(db, target_id, other.as_str())
                    .await?
                    .is_some()
                {
                    dependents.push(other.as_str().to_string());
                }
            }
            UE4SS_DEPENDENT_MOD_TYPES
        }
        FrameworkKey::PalSchema => &["palschema"],
        FrameworkKey::Amity => &[],
    };
    dependents.extend(enabled_profile_mods_of_types(db, target_id, profile_mod_types).await?);
    Ok(dependents)
}

pub async fn handle_framework_remove(
    services: &ServerServices,
    library: &LibraryPaths,
    data: FrameworkRemoveData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let context = json!({ "target_id": data.target_id, "key": data.key });
    let Some(target) = target_or_refusal(
        ctx,
        MessageType::FrameworkRemove,
        &data.target_id,
        context.clone(),
    )
    .await?
    else {
        return Ok(());
    };
    let Some(key) = FrameworkKey::parse(&data.key) else {
        emit_refusal(
            ctx,
            MessageType::FrameworkRemove,
            context,
            "invalid_framework",
            format!("{} is not a known framework", data.key),
            json!({}),
        );
        return Ok(());
    };

    let db = &*ctx.app.driver;
    let slot = match ps_db::mod_profiles::framework_of(db, &target.id, key.as_str()).await {
        Ok(slot) => slot,
        Err(error) => {
            emit_refusal(
                ctx,
                MessageType::FrameworkRemove,
                context,
                "db",
                error.to_string(),
                json!({}),
            );
            return Ok(());
        }
    };
    if slot.is_none() {
        emit_refusal(
            ctx,
            MessageType::FrameworkRemove,
            context,
            "framework_not_installed",
            format!("{} has no {} installed", target.id, key.display_name()),
            json!({}),
        );
        return Ok(());
    }

    if !data.force {
        let dependents = match framework_dependents(db, &target.id, key).await {
            Ok(dependents) => dependents,
            Err(error) => {
                emit_refusal(
                    ctx,
                    MessageType::FrameworkRemove,
                    context,
                    "db",
                    error.to_string(),
                    json!({}),
                );
                return Ok(());
            }
        };
        if !dependents.is_empty() {
            emit_refusal(
                ctx,
                MessageType::FrameworkRemove,
                context,
                "framework_required",
                format!(
                    "{} is required by {}",
                    key.display_name(),
                    dependents.join(", ")
                ),
                json!({ "framework": key.as_str(), "dependents": dependents }),
            );
            return Ok(());
        }
    }

    // UE4SS is the runtime that hosts PalSchema and Amity: forcing it out with
    // them still installed would leave a target whose every future apply fails.
    let mut also_removed: Vec<String> = Vec::new();
    if key == FrameworkKey::Ue4ss && data.force {
        for other in [FrameworkKey::PalSchema, FrameworkKey::Amity] {
            let other_slot =
                match ps_db::mod_profiles::framework_of(db, &target.id, other.as_str()).await {
                    Ok(slot) => slot,
                    Err(error) => {
                        emit_refusal(
                            ctx,
                            MessageType::FrameworkRemove,
                            context,
                            "db",
                            error.to_string(),
                            json!({}),
                        );
                        return Ok(());
                    }
                };
            if other_slot.is_none() {
                continue;
            }
            if let Err(error) =
                ps_db::mod_profiles::remove_framework(db, &target.id, other.as_str()).await
            {
                emit_refusal(
                    ctx,
                    MessageType::FrameworkRemove,
                    context,
                    "db",
                    error.to_string(),
                    json!({}),
                );
                return Ok(());
            }
            also_removed.push(other.as_str().to_string());
        }
    }

    if let Err(error) = ps_db::mod_profiles::remove_framework(db, &target.id, key.as_str()).await {
        emit_refusal(
            ctx,
            MessageType::FrameworkRemove,
            context,
            "db",
            error.to_string(),
            json!({}),
        );
        return Ok(());
    }

    let selection = apply_after_selection(services, library, db, ctx.emitter, &target).await;

    if key == FrameworkKey::Ue4ss && !selection.pending && selection.apply.get("error").is_none() {
        let clear =
            match enabled_profile_mods_of_types(db, &target.id, UE4SS_DEPENDENT_MOD_TYPES).await {
                Ok(found) => found.is_empty(),
                Err(error) => {
                    tracing::warn!(
                        %error,
                        target_id = %target.id,
                        "checking active profile mods before a framework-remove refresh failed"
                    );
                    false
                }
            };
        if clear {
            if let Err(error) = detect::refresh(db, &target).await {
                tracing::warn!(
                    %error,
                    target_id = %target.id,
                    "refreshing the target after a framework remove failed"
                );
            }
        }
    }

    ctx.emitter.emit(
        MessageType::FrameworkRemove,
        &json!({
            "target_id": target.id,
            "key": key.as_str(),
            "removed": true,
            "also_removed": also_removed,
            "request_id": selection.request_id,
            "pending": selection.pending,
            "apply": selection.apply,
        }),
    );
    Ok(())
}
