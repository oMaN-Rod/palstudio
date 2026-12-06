use serde_json::Value;

use ps_db::servers::ServerRecord;

use crate::dispatcher::HandlerCtx;
use crate::handler_error::HandlerError;
use crate::messages::MessageType;
use crate::services::mods::{deploy, settings, LibraryPaths};
use crate::services::{docker, native_process, ServerProcessStatus, ServerServices};

use super::lifecycle::container_needs_recreate;
use super::relocation::finish_relocation;
use super::{
    count_total_players, emit_business_error, online_player_count, server_to_wire_json,
    ServerIdData,
};

/// One inspect yields both the status and whether `start_server` would rebuild
/// the container, since the listing is polled.
async fn server_status_and_recreate_flag(
    services: &ServerServices,
    record: &ServerRecord,
) -> (Option<ServerProcessStatus>, bool) {
    if record.server_type == "native" {
        return (Some(native_process::process_status(record.pid)), false);
    }
    let inspected = services
        .docker
        .inspect_container(&record.container_name)
        .await;
    let needs_recreate =
        matches!(&inspected, Ok(Some(inspect)) if container_needs_recreate(record, inspect));
    (
        docker::status_from_inspect_result(&inspected),
        needs_recreate,
    )
}

async fn server_entry_with_runtime_fields(
    services: &ServerServices,
    record: &ServerRecord,
) -> Value {
    let (status, needs_recreate) = server_status_and_recreate_flag(services, record).await;
    let mut entry = server_to_wire_json(record);
    entry["status"] = serde_json::to_value(&status).expect("status serializes");
    entry["container_needs_recreate"] = Value::from(needs_recreate);
    entry["relocation_pending"] = Value::from(record.pending_relocation.is_some());
    entry["total_players"] = Value::from(count_total_players(&record.saves_path));
    entry["player_count"] = Value::from(online_player_count(services, record, &status).await);
    let version = server_version(services, record, &status).await;
    let latest_version = match version {
        Some(_) => services.latest_version.get().await,
        None => None,
    };
    entry["version"] = Value::from(version);
    entry["latest_version"] = Value::from(latest_version);
    entry
}

async fn server_version(
    services: &ServerServices,
    record: &ServerRecord,
    status: &Option<ServerProcessStatus>,
) -> Option<String> {
    if !status.as_ref().is_some_and(|current| current.running) {
        return None;
    }
    services
        .palworld_api
        .get_server_version(
            "127.0.0.1",
            record.rest_api_port as u16,
            &record.admin_password,
        )
        .await
}

/// Whether an apply already holds this server's target, in which case a polled
/// listing leaves the relocation to whoever is running it.
async fn relocation_apply_in_progress(
    db: &dyn ps_db::DbDriver,
    library: &LibraryPaths,
    record: &ServerRecord,
) -> bool {
    matches!(
        ps_db::mod_targets::get(db, &format!("server-{}", record.id)).await,
        Ok(Some(target)) if deploy::try_lock_target(library, &target).is_none()
    )
}

/// A server with a pending relocation gets an attempt to finish it before it is
/// listed, at most once per `RelocationRetries::INTERVAL` and without progress
/// frames, because the listing is polled. An attempt that cannot finish still
/// lists the server.
pub async fn handle_list_servers(
    services: &ServerServices,
    library: &LibraryPaths,
    _data: Value,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let db = &*ctx.app.driver;
    match ps_db::servers::list_servers(db).await {
        Ok(mut records) => {
            for record in records.iter_mut() {
                if record.pending_relocation.is_none()
                    || relocation_apply_in_progress(db, library, record).await
                {
                    continue;
                }
                let server_lock = services.server_locks.of(record.id);
                let Ok(_server_guard) = server_lock.try_lock() else {
                    continue;
                };
                if !services.relocation_retries.begin_attempt(record.id) {
                    continue;
                }
                let outcome = finish_relocation(
                    services,
                    library,
                    db,
                    ctx.emitter,
                    record.clone(),
                    true,
                    false,
                )
                .await;
                if let Some((code, message)) = &outcome.error {
                    tracing::warn!(server_id = record.id, code, %message, "a pending relocation did not finish");
                }
                *record = outcome.record;
            }
            let mut server_list = Vec::with_capacity(records.len());
            for record in &records {
                server_list.push(server_entry_with_runtime_fields(services, record).await);
            }
            ctx.emitter.emit(
                MessageType::ListServers,
                &serde_json::json!({ "servers": server_list }),
            );
        }
        Err(error) => {
            emit_business_error(ctx.emitter, format!("Failed to list servers: {error}"));
        }
    }
    Ok(())
}

pub async fn handle_get_server(
    services: &ServerServices,
    data: ServerIdData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    match ps_db::servers::get_server(&*ctx.app.driver, data.server_id).await {
        Ok(Some(record)) => {
            let entry = server_entry_with_runtime_fields(services, &record).await;
            ctx.emitter.emit(MessageType::GetServer, &entry);
        }
        Ok(None) => emit_business_error(ctx.emitter, "Server not found".to_string()),
        Err(error) => {
            emit_business_error(ctx.emitter, format!("Failed to get server: {error}"));
        }
    }
    Ok(())
}

pub async fn handle_detect_workshop_dir(
    _data: Value,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let workshop_dir = settings::find_steam_workshop_dir().unwrap_or_default();
    ctx.emitter.emit(
        MessageType::DetectWorkshopDir,
        &serde_json::json!({ "workshop_dir": workshop_dir }),
    );
    Ok(())
}

pub async fn handle_get_server_stats(
    services: &ServerServices,
    data: ServerIdData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    match ps_db::servers::get_server(&*ctx.app.driver, data.server_id).await {
        Ok(Some(record)) => {
            let stats = if record.server_type == "native" {
                native_process::process_stats(record.pid)
            } else {
                docker::container_stats(services.docker.as_ref(), &record.container_name).await
            };
            ctx.emitter.emit(
                MessageType::GetServerStats,
                &serde_json::json!({ "server_id": record.id, "stats": stats }),
            );
        }
        Ok(None) => emit_business_error(ctx.emitter, "Server not found".to_string()),
        Err(error) => {
            emit_business_error(ctx.emitter, format!("Failed to get server stats: {error}"));
        }
    }
    Ok(())
}
