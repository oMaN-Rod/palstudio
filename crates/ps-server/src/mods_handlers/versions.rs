//! Wire handlers for the library mod's versions: setting the current one and
//! deleting one, with the Steam-subscribed-package refusal both share.

use serde_json::{json, Value};

use crate::dispatcher::HandlerCtx;
use crate::handler_error::HandlerError;
use crate::messages::MessageType;
use crate::services::mods::library;

use super::emit_refusal;

#[derive(Debug, serde::Deserialize)]
pub struct VersionIdData {
    pub version_id: String,
}

#[derive(Debug, serde::Deserialize)]
pub struct SetCurrentData {
    pub mod_id: String,
    pub version_id: String,
}

/// Refuses a version operation on a Steam-subscribed package, which has one
/// synthetic version and nothing to switch to or delete. Reports whether it did,
/// and fails closed on a database error.
async fn subscribed_refusal(
    ctx: &mut HandlerCtx<'_>,
    message_type: MessageType,
    context: Value,
    mod_id: Option<&str>,
    version_id: &str,
) -> bool {
    let db = &*ctx.app.driver;
    let owner = match ps_db::mod_library::get_version(db, version_id).await {
        Ok(version) => version.map(|version| version.mod_id),
        Err(error) => {
            emit_refusal(
                ctx,
                message_type,
                context,
                "db",
                error.to_string(),
                json!({}),
            );
            return true;
        }
    };
    for candidate in mod_id.into_iter().map(str::to_string).chain(owner) {
        match library::is_subscribed_mod(db, &candidate).await {
            Ok(false) => {}
            Ok(true) => {
                emit_refusal(
                    ctx,
                    message_type,
                    context,
                    "subscribed_package",
                    format!(
                        "{candidate} is a Steam-subscribed Workshop package; Steam owns its versions"
                    ),
                    json!({ "mod_id": candidate }),
                );
                return true;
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
                return true;
            }
        }
    }
    false
}

pub async fn handle_mod_version_set_current(
    data: SetCurrentData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let context = json!({ "mod_id": data.mod_id, "version_id": data.version_id });
    if subscribed_refusal(
        ctx,
        MessageType::ModVersionSetCurrent,
        context.clone(),
        Some(&data.mod_id),
        &data.version_id,
    )
    .await
    {
        return Ok(());
    }
    let db = &*ctx.app.driver;
    match ps_db::mod_library::set_current_version(db, &data.mod_id, &data.version_id).await {
        Ok(()) => ctx.emitter.emit(
            MessageType::ModVersionSetCurrent,
            &json!({ "mod_id": data.mod_id, "version_id": data.version_id }),
        ),
        Err(error) => emit_refusal(
            ctx,
            MessageType::ModVersionSetCurrent,
            context,
            "db",
            error.to_string(),
            json!({}),
        ),
    }
    Ok(())
}

pub async fn handle_mod_version_delete(
    data: VersionIdData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let context = json!({ "version_id": data.version_id });
    if subscribed_refusal(
        ctx,
        MessageType::ModVersionDelete,
        context.clone(),
        None,
        &data.version_id,
    )
    .await
    {
        return Ok(());
    }
    let db = &*ctx.app.driver;
    let usage = match ps_db::mod_library::version_usage(db, &data.version_id).await {
        Ok(usage) => usage,
        Err(error) => {
            emit_refusal(
                ctx,
                MessageType::ModVersionDelete,
                context,
                "db",
                error.to_string(),
                json!({}),
            );
            return Ok(());
        }
    };
    if usage.is_in_use() {
        emit_refusal(
            ctx,
            MessageType::ModVersionDelete,
            context,
            "version_in_use",
            format!("mod version {} is in use", data.version_id),
            json!({
                "is_current": usage.is_current,
                "targets": usage.deployed_targets,
                "profiles": usage.pinned_profiles,
                "frameworks": usage.frameworks,
                "open_applies": usage.open_applies,
            }),
        );
        return Ok(());
    }
    match library::delete_version(db, &data.version_id).await {
        Ok(()) => ctx.emitter.emit(
            MessageType::ModVersionDelete,
            &json!({ "version_id": data.version_id, "removed": true }),
        ),
        Err(error) => emit_refusal(
            ctx,
            MessageType::ModVersionDelete,
            context,
            "remove_failed",
            error.to_string(),
            json!({}),
        ),
    }
    Ok(())
}
