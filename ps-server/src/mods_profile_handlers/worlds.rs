//! Wire handler that links a save world to a profile, or unlinks it.

use serde_json::json;

use crate::dispatcher::HandlerCtx;
use crate::handler_error::HandlerError;
use crate::messages::MessageType;
use crate::mods_handlers::emit_refusal;

#[derive(Debug, serde::Deserialize)]
pub struct WorldProfileSetData {
    pub world_key: String,
    pub world_name: String,
    pub profile_id: Option<String>,
}

pub async fn handle_world_profile_set(
    data: WorldProfileSetData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let message_type = MessageType::WorldProfileSet;
    let context = json!({
        "world_key": data.world_key,
        "world_name": data.world_name,
        "profile_id": data.profile_id,
    });
    let world_key = data.world_key.trim();
    let world_name = data.world_name.trim();
    if world_key.is_empty() || world_name.is_empty() {
        emit_refusal(
            ctx,
            message_type,
            context,
            "invalid_world",
            "world_key and world_name must not be empty".to_string(),
            json!({}),
        );
        return Ok(());
    }

    let db = &*ctx.app.driver;
    if let Some(profile_id) = data.profile_id.as_deref() {
        match ps_db::mod_profiles::get(db, profile_id).await {
            Ok(Some(_)) => {}
            Ok(None) => {
                emit_refusal(
                    ctx,
                    message_type,
                    context,
                    "profile_not_found",
                    format!("no profile {profile_id}"),
                    json!({}),
                );
                return Ok(());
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
                return Ok(());
            }
        }
        let linked = ps_db::mod_profiles::link_world(db, world_key, world_name, profile_id).await;
        if let Err(error) = linked {
            emit_refusal(
                ctx,
                message_type,
                context,
                "db",
                error.to_string(),
                json!({}),
            );
            return Ok(());
        }
    } else if let Err(error) = ps_db::mod_profiles::unlink_world(db, world_key).await {
        emit_refusal(
            ctx,
            message_type,
            context,
            "db",
            error.to_string(),
            json!({}),
        );
        return Ok(());
    }

    ctx.emitter.emit(
        message_type,
        &json!({
            "world_key": world_key,
            "world_name": world_name,
            "profile_id": data.profile_id,
            "linked": data.profile_id.is_some(),
        }),
    );
    Ok(())
}
