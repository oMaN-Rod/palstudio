use std::path::Path;

use ps_core::session::{SaveKind, SaveSession};

use crate::dispatcher::HandlerCtx;
use crate::handler_error::HandlerError;
use crate::handlers::save_file;
use crate::messages::MessageType;
use crate::services::ServerServices;

use super::{emit_business_error, server_status, ServerIdData};

/// Locates the server's world under `<saves_path>/SaveGames/0/<world>/Level.sav`
/// and runs it through the SAME load pipeline `handle_select_save` uses, so the
/// two paths cannot drift in behavior or error strings.
///
/// Returns `Err(String)` only for failures the caller renders as
/// "Failed to load server save: {e}"; every business rejection (server not
/// found, still running, no save data, no Level.sav, invalid steam directory)
/// emits its own `error` frame and returns `Ok(())`.
async fn load_server_save_impl(
    services: &ServerServices,
    data: ServerIdData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), String> {
    let emitter = ctx.emitter;
    let db = &*ctx.app.driver;
    let Some(record) = ps_db::servers::get_server(db, data.server_id)
        .await
        .map_err(|error| error.to_string())?
    else {
        emit_business_error(emitter, "Server not found".to_string());
        return Ok(());
    };

    // A running server holds the save file open and will overwrite whatever we
    // write back, so refuse to load from it.
    let status = server_status(services, &record).await;
    if status
        .as_ref()
        .map(|current| current.running)
        .unwrap_or(false)
    {
        emit_business_error(
            emitter,
            "Server must be stopped before loading saves. Please stop the server first."
                .to_string(),
        );
        return Ok(());
    }

    let save_games_path = Path::new(&record.saves_path).join("SaveGames").join("0");
    if !save_games_path.is_dir() {
        emit_business_error(
            emitter,
            format!("No save data found at {}", save_games_path.display()),
        );
        return Ok(());
    }

    // The first (usually only) world directory wins; a multi-world server is
    // not addressable here.
    let world_dir = std::fs::read_dir(&save_games_path)
        .map_err(|error| error.to_string())?
        .flatten()
        .map(|entry| entry.path())
        .find(|path| path.is_dir());
    let Some(world_dir) = world_dir else {
        emit_business_error(
            emitter,
            "No world saves found in server save directory".to_string(),
        );
        return Ok(());
    };

    let level_sav_path = world_dir.join("Level.sav");
    if !level_sav_path.exists() {
        emit_business_error(emitter, "Level.sav not found in save directory".to_string());
        return Ok(());
    }

    let layout = match save_file::validate_steam_save_directory(&level_sav_path.to_string_lossy()) {
        Ok(layout) => layout,
        Err(error) => {
            emit_business_error(emitter, error.to_string());
            return Ok(());
        }
    };
    let progress = emitter.progress_sink();

    // Blocking read + parse of a potentially huge save — keep it off the async
    // workers (same rationale as api_convert). Progress frames still flow
    // through the same emitter channel, in the same order, because the tail
    // frames below only go out after the `.await`.
    let level_sav = layout.level_sav.clone();
    let level_meta = layout.level_meta.clone();
    let players_dir = layout.players_dir.clone();
    let gps_path = layout.global_pal_storage_sav.clone();
    let save_id = level_sav_path.to_string_lossy().into_owned();
    let (session, player_discovery_order) =
        tokio::task::spawn_blocking(move || -> Result<(SaveSession, Vec<uuid::Uuid>), String> {
            let level_sav_bytes = std::fs::read(&level_sav).map_err(|error| error.to_string())?;
            let level_meta_bytes = match &level_meta {
                Some(meta_path) => {
                    Some(std::fs::read(meta_path).map_err(|error| error.to_string())?)
                }
                None => None,
            };
            let (player_file_refs, player_discovery_order) =
                save_file::discover_player_file_refs(&players_dir)
                    .map_err(|error| error.to_string())?;
            let session = SaveSession::load(
                SaveKind::Steam {
                    level_path: level_sav.clone(),
                },
                save_id,
                "steam",
                &level_sav_bytes,
                level_meta_bytes.as_deref(),
                None,
                player_file_refs,
                gps_path,
                // Emit the leading generic "Loading Level.sav..." progress frame.
                true,
                &progress,
            )
            .map_err(|error| error.to_string())?;
            Ok((session, player_discovery_order))
        })
        .await
        .map_err(|join_error| join_error.to_string())??;

    // Point save_dir at the loaded world so a later write-back lands there.
    ps_db::settings::update_save_dir(&*ctx.app.driver, &world_dir.to_string_lossy())
        .await
        .map_err(|error| error.to_string())?;

    let has_gps = layout.global_pal_storage_sav.is_some();
    let session_id = ctx.register_current_session();
    emitter.emit(
        MessageType::LoadedSaveFiles,
        &serde_json::json!({
            "level": layout.level_sav.to_string_lossy().into_owned(),
            "players": player_discovery_order
                .iter()
                .map(|uid| uid.to_string())
                .collect::<Vec<_>>(),
            "world_name": session.world_name,
            "type": "steam",
            "size": session.size,
            "has_gps": has_gps,
            "world_option_present": session.world_option.is_some(),
            "server_id": record.id,
            "server_name": record.name,
            "session_id": session_id.to_string(),
        }),
    );
    save_file::emit_summary_messages(&session, emitter);

    ctx.session.save = Some(session);
    Ok(())
}

pub async fn handle_load_server_save(
    services: &ServerServices,
    data: ServerIdData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    if let Err(message) = load_server_save_impl(services, data, ctx).await {
        emit_business_error(
            ctx.emitter,
            format!("Failed to load server save: {message}"),
        );
    }
    Ok(())
}
