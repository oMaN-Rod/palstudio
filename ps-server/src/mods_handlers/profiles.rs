//! Wire handlers for a target's profiles: listing, planning, applying
//! and per-mod selection changes.

use serde_json::{json, Value};

use crate::dispatcher::HandlerCtx;
use crate::emitter::Emitter;
use crate::handler_error::HandlerError;
use crate::messages::MessageType;
use crate::mods_profile_handlers::profile_or_refusal;
use crate::services::mods::{deploy, paths::LibraryPaths};
use crate::services::ServerServices;

use ps_db::mod_targets::ModTarget;

use super::apply::{apply_error_parts, enable_refusal, plan_counts, run_apply};
use super::{emit_refusal, target_or_refusal, TargetIdData};
/// Distinguishes a field that is absent (`None`) from one that is explicitly
/// `null` (`Some(None)`); paired with `#[serde(default)]`.
fn explicit_option<'de, D>(deserializer: D) -> Result<Option<Option<String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    <Option<String> as serde::Deserialize>::deserialize(deserializer).map(Some)
}

#[derive(Debug, serde::Deserialize)]
pub struct ProfileSetModData {
    pub target_id: String,
    pub mod_id: String,
    pub enabled: bool,
    /// Omitted keeps an existing entry's pin; `null` follows the mod's current
    /// version; a string pins that version.
    #[serde(default, deserialize_with = "explicit_option")]
    pub mod_version_id: Option<Option<String>>,
    #[serde(default)]
    pub profile_id: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
pub struct ProfileApplyData {
    pub target_id: String,
    #[serde(default)]
    pub replace_occupants: Vec<String>,
}

async fn active_profile_or_refusal(
    ctx: &mut HandlerCtx<'_>,
    message_type: MessageType,
    context: Value,
    target_id: &str,
) -> Option<ps_db::mod_profiles::ProfileRow> {
    match ps_db::mod_profiles::active_for_target(&*ctx.app.driver, target_id).await {
        Ok(Some(profile)) => Some(profile),
        Ok(None) => {
            emit_refusal(
                ctx,
                message_type,
                context,
                "no_active_profile",
                format!("target {target_id} has no active profile"),
                json!({}),
            );
            None
        }
        Err(error) => {
            emit_refusal(
                ctx,
                message_type,
                context,
                "db",
                error.to_string(),
                json!({}),
            );
            None
        }
    }
}

fn profile_mod_json(entry: &ps_db::mod_profiles::ProfileModRow) -> Value {
    json!({
        "profile_id": entry.profile_id,
        "mod_id": entry.mod_id,
        "mod_version_id": entry.mod_version_id,
        "enabled": entry.enabled,
        "load_order": entry.load_order,
    })
}

pub(crate) async fn profile_json(
    db: &dyn ps_db::DbDriver,
    profile: &ps_db::mod_profiles::ProfileRow,
) -> Result<Value, ps_db::DbError> {
    let entries = ps_db::mod_profiles::mods_of(db, &profile.id).await?;
    let worlds = ps_db::mod_profiles::worlds_for_profile(db, &profile.id).await?;
    Ok(json!({
        "id": profile.id,
        "target_id": profile.target_id,
        "name": profile.name,
        "is_active": profile.is_active,
        "is_default": profile.is_default,
        "ue4ss_control_mode": profile.ue4ss_control_mode,
        "force_order_ue4ss": profile.force_order_ue4ss,
        "force_order_palschema": profile.force_order_palschema,
        "created_at": profile.created_at,
        "updated_at": profile.updated_at,
        "mods": entries.iter().map(profile_mod_json).collect::<Vec<_>>(),
        "worlds": worlds
            .iter()
            .map(|w| json!({ "world_key": w.world_key, "world_name": w.world_name }))
            .collect::<Vec<_>>(),
    }))
}

/// The reply fields a committed selection change carries: `pending` means the
/// apply was refused because the target is running or another apply holds it.
pub(crate) struct SelectionApply {
    pub request_id: Value,
    pub pending: bool,
    pub apply: Value,
}

impl SelectionApply {
    pub(crate) fn none() -> Self {
        Self {
            request_id: Value::Null,
            pending: false,
            apply: Value::Null,
        }
    }
}

pub(crate) fn selection_of(apply: Value) -> SelectionApply {
    let request_id = apply.get("request_id").cloned().unwrap_or(Value::Null);
    let pending = matches!(
        apply
            .get("error")
            .and_then(|error| error.get("code"))
            .and_then(Value::as_str),
        Some("target_locked" | "apply_in_progress")
    );
    SelectionApply {
        request_id,
        pending,
        apply: if pending { Value::Null } else { apply },
    }
}

pub(crate) async fn apply_after_selection(
    services: &ServerServices,
    library: &LibraryPaths,
    db: &dyn ps_db::DbDriver,
    emitter: &Emitter,
    target: &ModTarget,
) -> SelectionApply {
    selection_of(run_apply(services, library, db, emitter, target, &[], true).await)
}

pub async fn handle_profile_list(
    data: TargetIdData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let Some(_target) = target_or_refusal(
        ctx,
        MessageType::ProfileList,
        &data.target_id,
        json!({ "target_id": data.target_id }),
    )
    .await?
    else {
        return Ok(());
    };
    let db = &*ctx.app.driver;
    let context = json!({ "target_id": data.target_id });
    let rows = match ps_db::mod_profiles::for_target(db, &data.target_id).await {
        Ok(rows) => rows,
        Err(error) => {
            emit_refusal(
                ctx,
                MessageType::ProfileList,
                context,
                "db",
                error.to_string(),
                json!({}),
            );
            return Ok(());
        }
    };
    let mut profiles = Vec::with_capacity(rows.len());
    for profile in &rows {
        match profile_json(db, profile).await {
            Ok(json) => profiles.push(json),
            Err(error) => {
                emit_refusal(
                    ctx,
                    MessageType::ProfileList,
                    context,
                    "db",
                    error.to_string(),
                    json!({}),
                );
                return Ok(());
            }
        }
    }
    ctx.emitter.emit(
        MessageType::ProfileList,
        &json!({ "target_id": data.target_id, "profiles": profiles }),
    );
    Ok(())
}

pub async fn handle_profile_plan(
    data: TargetIdData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let Some(target) = target_or_refusal(
        ctx,
        MessageType::ProfilePlan,
        &data.target_id,
        json!({ "target_id": data.target_id }),
    )
    .await?
    else {
        return Ok(());
    };
    let context = json!({ "target_id": data.target_id });
    let Some(profile) =
        active_profile_or_refusal(ctx, MessageType::ProfilePlan, context.clone(), &target.id).await
    else {
        return Ok(());
    };
    match deploy::apply::plan_for(&*ctx.app.driver, &target, &profile.id).await {
        Ok((plan, _, _)) => ctx.emitter.emit(
            MessageType::ProfilePlan,
            &json!({
                "target_id": data.target_id,
                "profile_id": profile.id,
                "entries": plan.entries,
                "counts": plan_counts(&plan),
            }),
        ),
        Err(error) => {
            let (code, detail) = apply_error_parts(&error);
            let mut context = context;
            context["profile_id"] = json!(profile.id);
            emit_refusal(
                ctx,
                MessageType::ProfilePlan,
                context,
                code,
                error.to_string(),
                detail,
            );
        }
    }
    Ok(())
}

pub async fn handle_profile_apply(
    services: &ServerServices,
    library: &LibraryPaths,
    data: ProfileApplyData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let Some(target) = target_or_refusal(
        ctx,
        MessageType::ProfileApply,
        &data.target_id,
        json!({ "target_id": data.target_id }),
    )
    .await?
    else {
        return Ok(());
    };
    let replace: Vec<std::path::PathBuf> = data
        .replace_occupants
        .iter()
        .map(std::path::PathBuf::from)
        .collect();
    let reply = run_apply(
        services,
        library,
        &*ctx.app.driver,
        ctx.emitter,
        &target,
        &replace,
        true,
    )
    .await;
    ctx.emitter.emit(MessageType::ProfileApply, &reply);
    Ok(())
}

/// A selection mutation: it commits even while the target is running, because
/// desired state may differ from applied state. What a pure preflight can
/// detect against the proposed selection -- two versions routing one
/// destination -- is refused with the previous entry restored, so nothing
/// remains written.
pub async fn handle_profile_set_mod(
    services: &ServerServices,
    library: &LibraryPaths,
    data: ProfileSetModData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let Some(target) = target_or_refusal(
        ctx,
        MessageType::ProfileSetMod,
        &data.target_id,
        json!({ "target_id": data.target_id }),
    )
    .await?
    else {
        return Ok(());
    };
    let mut context = json!({
        "target_id": data.target_id,
        "profile_id": data.profile_id,
        "mod_id": data.mod_id,
        "enabled": data.enabled,
    });
    let Some(profile) = profile_or_refusal(
        ctx,
        MessageType::ProfileSetMod,
        context.clone(),
        &target.id,
        data.profile_id.as_deref(),
    )
    .await
    else {
        return Ok(());
    };
    context["profile_id"] = json!(profile.id);
    let db = &*ctx.app.driver;
    let existing = match ps_db::mod_profiles::mods_of(db, &profile.id).await {
        Ok(entries) => entries,
        Err(error) => {
            emit_refusal(
                ctx,
                MessageType::ProfileSetMod,
                context,
                "db",
                error.to_string(),
                json!({}),
            );
            return Ok(());
        }
    };
    let previous = existing
        .iter()
        .find(|entry| entry.mod_id == data.mod_id)
        .cloned();

    if let Some(Some(version_id)) = &data.mod_version_id {
        match ps_db::mod_library::get_version(db, version_id).await {
            Ok(Some(version)) if version.mod_id == data.mod_id => {}
            Ok(_) => {
                emit_refusal(
                    ctx,
                    MessageType::ProfileSetMod,
                    context,
                    "version_not_of_mod",
                    format!("{version_id} is not a version of {}", data.mod_id),
                    json!({ "mod_version_id": version_id }),
                );
                return Ok(());
            }
            Err(error) => {
                emit_refusal(
                    ctx,
                    MessageType::ProfileSetMod,
                    context,
                    "db",
                    error.to_string(),
                    json!({}),
                );
                return Ok(());
            }
        }
    }

    if data.enabled {
        let pinned = match &data.mod_version_id {
            Some(pin) => pin.clone(),
            None => previous.as_ref().and_then(|p| p.mod_version_id.clone()),
        };
        let refusal = match enable_refusal(db, &target, &data.mod_id, pinned.as_deref()).await {
            Ok(refusal) => refusal,
            Err(error) => Some(("db", error.to_string(), json!({}))),
        };
        if let Some((code, message, detail)) = refusal {
            emit_refusal(
                ctx,
                MessageType::ProfileSetMod,
                context,
                code,
                message,
                detail,
            );
            return Ok(());
        }
    }

    let load_order = previous.as_ref().map(|p| p.load_order).unwrap_or_else(|| {
        existing
            .iter()
            .map(|entry| entry.load_order)
            .max()
            .map(|max| max + 1)
            .unwrap_or(0)
    });
    let entry = ps_db::mod_profiles::ProfileModRow {
        profile_id: profile.id.clone(),
        mod_id: data.mod_id.clone(),
        mod_version_id: match &data.mod_version_id {
            Some(pin) => pin.clone(),
            None => previous.as_ref().and_then(|p| p.mod_version_id.clone()),
        },
        enabled: data.enabled,
        load_order,
    };
    if let Err(error) = ps_db::mod_profiles::set_mod(db, &entry).await {
        emit_refusal(
            ctx,
            MessageType::ProfileSetMod,
            context,
            "db",
            error.to_string(),
            json!({}),
        );
        return Ok(());
    }

    if let Err(deploy::apply::ApplyError::Preflight(
        ps_core::mods::PreflightError::DestinationConflict {
            path,
            mod_version_ids,
        },
    )) = deploy::apply::plan_for(db, &target, &profile.id).await
    {
        let restored = match &previous {
            Some(previous) => ps_db::mod_profiles::set_mod(db, previous).await,
            None => ps_db::mod_profiles::unset_mod(db, &profile.id, &data.mod_id)
                .await
                .map(|_| ()),
        };
        let mut detail = json!({ "path": path, "mod_version_ids": mod_version_ids });
        if let Err(error) = restored {
            detail["restore_error"] = json!(error.to_string());
        }
        emit_refusal(
            ctx,
            MessageType::ProfileSetMod,
            context,
            "destination_conflict",
            format!("two mod versions resolve to {path}"),
            detail,
        );
        return Ok(());
    }

    let selection = if profile.is_active {
        apply_after_selection(services, library, db, ctx.emitter, &target).await
    } else {
        SelectionApply::none()
    };
    ctx.emitter.emit(
        MessageType::ProfileSetMod,
        &json!({
            "target_id": data.target_id,
            "profile_id": profile.id,
            "mod_id": entry.mod_id,
            "enabled": entry.enabled,
            "mod_version_id": entry.mod_version_id,
            "request_id": selection.request_id,
            "pending": selection.pending,
            "apply": selection.apply,
        }),
    );
    Ok(())
}
