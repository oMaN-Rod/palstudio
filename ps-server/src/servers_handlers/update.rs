use serde_json::Value;

use ps_db::servers::ServerRecord;

use crate::dispatcher::HandlerCtx;
use crate::handler_error::HandlerError;
use crate::messages::MessageType;
use crate::mods_handlers::emit_refusal;
use crate::services::mods::LibraryPaths;
use crate::services::{docker, native_config, native_process, ServerServices};

use super::relocation::{
    finish_relocation, pending_relocation_was_running, relocation_changes, relocation_updates,
};
use super::shared::{lock_server_target, RefusalParts};
use super::{emit_business_error, server_status, server_to_wire_json};

#[derive(Debug, serde::Deserialize)]
pub struct UpdateServerData {
    pub server_id: i64,
    pub updates: serde_json::Map<String, Value>,
}

/// A running server is restarted under its target's apply lock, so no apply
/// lands between the stop and the start. While an apply holds the lock the
/// server is left running and the refusal is returned with the record.
pub(super) async fn apply_native_runtime_change(
    services: &ServerServices,
    library: &LibraryPaths,
    db: &dyn ps_db::DbDriver,
    mut record: ServerRecord,
) -> Result<(ServerRecord, Option<RefusalParts>), String> {
    native_config::write_palworld_settings(&record).map_err(|error| error.to_string())?;
    if !native_process::process_status(record.pid).running {
        return Ok((record, None));
    }
    let _apply_guard = match lock_server_target(library, db, record.id).await {
        Ok(guard) => guard,
        Err(refusal) => return Ok((record, Some(refusal))),
    };
    native_process::stop_server_process(&record, &services.palworld_api).await;
    if let Ok(new_pid) = native_process::start_server_process(&record) {
        let mut pid_update = serde_json::Map::new();
        pid_update.insert("pid".to_string(), Value::from(new_pid));
        if let Some(refreshed) = ps_db::servers::update_server(db, record.id, &pid_update)
            .await
            .map_err(|error| error.to_string())?
        {
            record = refreshed;
        }
    }
    Ok((record, None))
}

/// Stop, commit the paths with the flag, apply, and only on a clean close
/// recreate the container.
async fn relocate_server(
    services: &ServerServices,
    library: &LibraryPaths,
    old_record: ServerRecord,
    updates: &serde_json::Map<String, Value>,
    write_native_settings: bool,
    ctx: &mut HandlerCtx<'_>,
) {
    let context = serde_json::json!({ "server_id": old_record.id });
    let Some(status) = server_status(services, &old_record).await else {
        emit_refusal(
            ctx,
            MessageType::UpdateServer,
            context,
            "server_state_unknown",
            "the server's running state could not be read, so none of the requested changes \
             were applied"
                .to_string(),
            serde_json::json!({}),
        );
        return;
    };
    let running = status.running;
    let was_running = running
        || old_record
            .pending_relocation
            .as_deref()
            .is_some_and(|flag| pending_relocation_was_running(old_record.id, flag));
    let mut committed = relocation_updates(&old_record, updates, was_running);
    if old_record.server_type == "native" {
        if running && native_process::stop_server_process(&old_record, &services.palworld_api).await
        {
            committed.insert("pid".to_string(), Value::Null);
        }
    } else {
        let docker_api = services.docker.as_ref();
        docker::stop_server_container(docker_api, &old_record.container_name).await;
        docker::remove_server_container(docker_api, &old_record.container_name, None).await;
    }

    let record =
        match ps_db::servers::update_server(&*ctx.app.driver, old_record.id, &committed).await {
            Ok(Some(record)) => record,
            Ok(None) => {
                emit_refusal(
                    ctx,
                    MessageType::UpdateServer,
                    context,
                    "not_found",
                    "Server not found".to_string(),
                    serde_json::json!({}),
                );
                return;
            }
            Err(error) => {
                emit_refusal(
                    ctx,
                    MessageType::UpdateServer,
                    context,
                    "db",
                    error.to_string(),
                    serde_json::json!({}),
                );
                return;
            }
        };
    let settings_error = if record.server_type == "native" && write_native_settings {
        native_config::write_palworld_settings(&record)
            .err()
            .map(|error| ("settings_write_failed", error.to_string()))
    } else {
        None
    };

    let outcome = finish_relocation(
        services,
        library,
        &*ctx.app.driver,
        ctx.emitter,
        record,
        true,
        true,
    )
    .await;
    let status = server_status(services, &outcome.record).await;
    let mut reply = server_to_wire_json(&outcome.record);
    reply["status"] = serde_json::to_value(&status).expect("serializes");
    reply["relocation_pending"] = Value::from(!outcome.closed);
    reply["apply"] = outcome.apply;
    match outcome.error.or(settings_error) {
        Some((code, message)) => emit_refusal(
            ctx,
            MessageType::UpdateServer,
            reply,
            code,
            message,
            serde_json::json!({}),
        ),
        None => ctx.emitter.emit(MessageType::UpdateServer, &reply),
    }
}

async fn update_server_impl(
    services: &ServerServices,
    library: &LibraryPaths,
    data: UpdateServerData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), String> {
    let server_lock = services.server_locks.of(data.server_id);
    let _server_guard = server_lock.lock().await;
    let emitter = ctx.emitter;
    let db = &*ctx.app.driver;
    let Some(old_record) = ps_db::servers::get_server(db, data.server_id)
        .await
        .map_err(|error| error.to_string())?
    else {
        emit_business_error(emitter, "Server not found".to_string());
        return Ok(());
    };
    let mut updates = data.updates;
    updates.remove("pending_relocation");

    let env_changed = updates
        .get("env_vars")
        .map(|value| !value.is_null())
        .unwrap_or(false);
    let ports_changed = ["game_port", "query_port", "rest_api_port"]
        .iter()
        .any(|key| updates.contains_key(*key));
    let identity_changed = [
        "server_name",
        "server_description",
        "server_password",
        "admin_password",
        "max_players",
    ]
    .iter()
    .any(|key| updates.contains_key(*key));
    let needs_apply = env_changed || ports_changed || identity_changed;
    // Only consumed when spawning PalServer.exe, so they matter to native only.
    let native_runtime_changed = ["launch_args", "workshop_dir"]
        .iter()
        .any(|key| updates.contains_key(*key));

    if relocation_changes(&old_record, &updates) {
        let write_native_settings = needs_apply || native_runtime_changed;
        relocate_server(
            services,
            library,
            old_record,
            &updates,
            write_native_settings,
            ctx,
        )
        .await;
        return Ok(());
    }

    let Some(mut record) = ps_db::servers::update_server(db, data.server_id, &updates)
        .await
        .map_err(|error| error.to_string())?
    else {
        emit_business_error(emitter, "Failed to update server".to_string());
        return Ok(());
    };

    let mut refusal = None;
    let relocation_pending = record.pending_relocation.is_some();
    if relocation_pending {
        // The relocation's close creates the container from every current setting.
        if record.server_type == "native" && (needs_apply || native_runtime_changed) {
            native_config::write_palworld_settings(&record).map_err(|error| error.to_string())?;
        }
    } else if record.server_type == "native" {
        if needs_apply || native_runtime_changed {
            (record, refusal) = apply_native_runtime_change(services, library, db, record).await?;
        }
    } else if needs_apply {
        match lock_server_target(library, db, record.id).await {
            Err(parts) => refusal = Some(parts),
            Ok(_apply_guard) => {
                let docker_api = services.docker.as_ref();
                docker::stop_server_container(docker_api, &old_record.container_name).await;
                docker::remove_server_container(docker_api, &old_record.container_name, None).await;
                docker::create_server_container(docker_api, &record)
                    .await
                    .map_err(|error| error.to_string())?;
            }
        }
    }

    let status = server_status(services, &record).await;
    let mut result = server_to_wire_json(&record);
    result["status"] = serde_json::to_value(&status).expect("serializes");
    if relocation_pending {
        result["relocation_pending"] = Value::from(true);
    }
    match refusal {
        Some((code, message, detail)) => emit_refusal(
            ctx,
            MessageType::UpdateServer,
            result,
            code,
            message,
            detail,
        ),
        None => emitter.emit(MessageType::UpdateServer, &result),
    }
    Ok(())
}

pub async fn handle_update_server(
    services: &ServerServices,
    library: &LibraryPaths,
    data: UpdateServerData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    if let Err(message) = update_server_impl(services, library, data, ctx).await {
        emit_business_error(ctx.emitter, format!("Failed to update server: {message}"));
    }
    Ok(())
}
