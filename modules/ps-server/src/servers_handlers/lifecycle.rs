use std::path::Path;

use serde_json::Value;

use ps_db::servers::ServerRecord;

use crate::dispatcher::HandlerCtx;
use crate::emitter::Emitter;
use crate::handler_error::HandlerError;
use crate::messages::MessageType;
use crate::mods_handlers::emit_refusal;
use crate::services::mods::LibraryPaths;
use crate::services::{docker, native_process, ServerProcessStatus, ServerServices};

use super::relocation::{finish_relocation, pending_relocation_with};
use super::shared::{docker_server_dir, emit_creation_progress, lock_server_target};
use super::{emit_business_error, server_status, ServerIdData};

/// A Docker server created before `paks_path` existed has an empty one, which
/// `start_server` backfills with this.
fn effective_docker_paks_path(app_root: &Path, record: &ServerRecord) -> String {
    if record.paks_path.is_empty() {
        docker_server_dir(app_root, &record.container_name)
            .join("paks")
            .to_string_lossy()
            .into_owned()
    } else {
        record.paks_path.clone()
    }
}

/// Whether `start_server` will rebuild this existing, inspected container
/// because it predates the `~mods` bind; a server without a `paks_path` is
/// backfilled first, so it counts too. A pending relocation owns the
/// container's lifecycle, so it never counts.
pub(super) fn container_needs_recreate(record: &ServerRecord, inspect: &Value) -> bool {
    record.server_type != "native"
        && record.pending_relocation.is_none()
        && !docker::mounts_paks_mods(inspect)
}

fn overrides_carry_paks_mods_dir(layout_overrides: &str) -> bool {
    serde_json::from_str::<Value>(layout_overrides)
        .ok()
        .and_then(|overrides| {
            overrides
                .get("paks_mods_dir")
                .and_then(Value::as_str)
                .map(|dir| !dir.is_empty())
        })
        .unwrap_or(false)
}

/// Gives a server an effective `paks_path` and its target a matching
/// `paks_mods_dir`. The overrides are written first, and a target still lacking
/// `paks_mods_dir` re-triggers this, so a failure between the two writes heals
/// on the next start.
pub(super) async fn backfill_docker_paks_path(
    app_root: &Path,
    db: &dyn ps_db::DbDriver,
    record: &mut ServerRecord,
) -> Result<(), String> {
    let target_id = format!("server-{}", record.id);
    let target = ps_db::mod_targets::get(db, &target_id)
        .await
        .map_err(|error| error.to_string())?;
    let target_lacks_paks = target
        .as_ref()
        .is_some_and(|target| !overrides_carry_paks_mods_dir(&target.layout_overrides));
    if !record.paks_path.is_empty() && !target_lacks_paks {
        return Ok(());
    }
    let mut backfilled = record.clone();
    backfilled.paks_path = effective_docker_paks_path(app_root, record);
    if target.is_some() {
        ps_db::mod_targets::set_layout_overrides(
            db,
            &target_id,
            &ps_db::mod_targets::server_layout_overrides(&backfilled),
        )
        .await
        .map_err(|error| error.to_string())?;
    }
    if record.paks_path.is_empty() {
        let mut updates = serde_json::Map::new();
        updates.insert(
            "paks_path".to_string(),
            Value::from(backfilled.paks_path.clone()),
        );
        if let Some(updated) = ps_db::servers::update_server(db, record.id, &updates)
            .await
            .map_err(|error| error.to_string())?
        {
            *record = updated;
        }
    }
    Ok(())
}

/// Brings the container in line with the record before a start. A container
/// predating the `~mods` bind is rebuilt; no host path changes, so no mod files
/// move. The image pull and directory creation run before the old container is
/// removed, so a failure there leaves it in place. A missing container is
/// created from the record unless a relocation is pending, and one Docker
/// cannot inspect is left alone.
async fn prepare_container_for_start(
    docker_api: &dyn docker::DockerApi,
    record: &ServerRecord,
) -> Result<(), String> {
    match docker_api.inspect_container(&record.container_name).await {
        Ok(Some(inspect)) if container_needs_recreate(record, &inspect) => {
            docker::prepare_server_container(docker_api, record)
                .await
                .map_err(|error| error.to_string())?;
            docker::stop_server_container(docker_api, &record.container_name).await;
            docker::remove_server_container(docker_api, &record.container_name, None).await;
            docker_api
                .create_and_start_container(docker::container_spec(record))
                .await
                .map_err(|error| error.to_string())?;
        }
        Ok(None) if record.pending_relocation.is_none() => {
            docker::create_server_container(docker_api, record)
                .await
                .map_err(|error| error.to_string())?;
        }
        _ => docker::create_bind_host_dirs(record).map_err(|error| error.to_string())?,
    }
    Ok(())
}

/// Re-enters a pending relocation; while it cannot finish, refuses the start
/// under `server_status_update` and returns false. A lookup failure returns true
/// so the start reports it as before.
async fn relocation_allows_start(
    services: &ServerServices,
    library: &LibraryPaths,
    server_id: i64,
    ctx: &mut HandlerCtx<'_>,
) -> bool {
    let record = match ps_db::servers::get_server(&*ctx.app.driver, server_id).await {
        Ok(Some(record)) if record.pending_relocation.is_some() => record,
        _ => return true,
    };
    let outcome = finish_relocation(
        services,
        library,
        &*ctx.app.driver,
        ctx.emitter,
        record,
        false,
        true,
    )
    .await;
    if outcome.closed {
        return true;
    }
    let status = server_status(services, &outcome.record).await;
    let mut detail = serde_json::json!({ "apply": outcome.apply });
    let (code, message) = match outcome.error {
        Some(failure) if outcome.server_setup_failed => failure,
        cause => {
            if let Some((code, message)) = cause {
                detail["cause"] = serde_json::json!({ "code": code, "message": message });
            }
            (
                "relocation_pending",
                "the server's mod folders have not finished moving".to_string(),
            )
        }
    };
    emit_refusal(
        ctx,
        MessageType::ServerStatusUpdate,
        serde_json::json!({ "server_id": server_id, "status": status, "success": false }),
        code,
        message,
        detail,
    );
    false
}

/// Held until the server has started, so no apply runs while it starts. `None`
/// means the start was refused and the reply sent.
async fn start_apply_guard(
    services: &ServerServices,
    library: &LibraryPaths,
    server_id: i64,
    ctx: &mut HandlerCtx<'_>,
) -> Option<Option<tokio::sync::OwnedMutexGuard<()>>> {
    let (code, message, detail) =
        match lock_server_target(library, &*ctx.app.driver, server_id).await {
            Ok(guard) => return Some(guard),
            Err(parts) => parts,
        };
    let status = match ps_db::servers::get_server(&*ctx.app.driver, server_id).await {
        Ok(Some(record)) => server_status(services, &record).await,
        _ => None,
    };
    emit_refusal(
        ctx,
        MessageType::ServerStatusUpdate,
        serde_json::json!({ "server_id": server_id, "status": status, "success": false }),
        code,
        message,
        detail,
    );
    None
}

pub async fn handle_start_server(
    services: &ServerServices,
    library: &LibraryPaths,
    data: ServerIdData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let server_lock = services.server_locks.of(data.server_id);
    let _server_guard = server_lock.lock().await;
    if !relocation_allows_start(services, library, data.server_id, ctx).await {
        return Ok(());
    }
    let Some(_apply_guard) = start_apply_guard(services, library, data.server_id, ctx).await else {
        return Ok(());
    };
    let emitter = ctx.emitter;
    let db = &*ctx.app.driver;
    let result: Result<(), StartRefusal> = async {
        let Some(mut record) = ps_db::servers::get_server(db, data.server_id)
            .await
            .map_err(|error| ("db", error.to_string(), None))?
        else {
            return Err(("not_found", "Server not found".to_string(), None));
        };
        let (failure, status) = if record.server_type == "native" {
            if native_process::update_on_boot(&record) {
                update_native_install(emitter, &record).await;
            }
            match native_process::start_server_process(&record) {
                Ok(pid) => {
                    let mut pid_update = serde_json::Map::new();
                    pid_update.insert("pid".to_string(), Value::from(pid));
                    ps_db::servers::update_server(db, record.id, &pid_update)
                        .await
                        .map_err(|error| {
                            let running = native_process::process_status(Some(i64::from(pid)));
                            ("db", error.to_string(), Some(running))
                        })?;
                    (
                        None,
                        Some(native_process::process_status(Some(i64::from(pid)))),
                    )
                }
                Err(failure) => (Some(failure), Some(native_process::process_status(None))),
            }
        } else {
            let docker_api = services.docker.as_ref();
            let prepared =
                match backfill_docker_paks_path(&services.app_root, db, &mut record).await {
                    Err(message) => Err(native_process::StartFailure {
                        code: "db",
                        message,
                    }),
                    Ok(()) => prepare_container_for_start(docker_api, &record)
                        .await
                        .map_err(|message| native_process::StartFailure {
                            code: "container_create_failed",
                            message,
                        }),
                };
            let failure = match prepared {
                Err(failure) => Some(failure),
                Ok(()) => (!docker::start_server_container(docker_api, &record.container_name)
                    .await)
                    .then(|| native_process::StartFailure {
                        code: "server_start_failed",
                        message: format!("the container {} did not start", record.container_name),
                    }),
            };
            let status = docker::container_status(docker_api, &record.container_name).await;
            (failure, status)
        };
        let mut reply = serde_json::json!({
            "server_id": record.id,
            "status": status,
            "success": failure.is_none(),
        });
        if let Some(failure) = failure {
            reply["error"] =
                serde_json::json!({ "code": failure.code, "message": failure.message });
        }
        emitter.emit(MessageType::ServerStatusUpdate, &reply);
        Ok(())
    }
    .await;
    if let Err((code, message, status)) = result {
        emit_refusal(
            ctx,
            MessageType::ServerStatusUpdate,
            serde_json::json!({ "server_id": data.server_id, "status": status, "success": false }),
            code,
            message,
            serde_json::json!({}),
        );
    }
    Ok(())
}

/// A start that failed before a status reply, with the status known at the time.
type StartRefusal = (&'static str, String, Option<ServerProcessStatus>);

/// A failed update still lets the server start on the build it already has.
async fn update_native_install(emitter: &Emitter, record: &ServerRecord) {
    if record.steamcmd_path.is_empty() {
        return;
    }
    emit_creation_progress(emitter, "Checking for server updates via SteamCMD...");
    native_process::update_server(&record.steamcmd_path, &record.install_path).await;
    emit_creation_progress(emitter, "");
}

pub async fn handle_stop_server(
    services: &ServerServices,
    data: ServerIdData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let emitter = ctx.emitter;
    let db = &*ctx.app.driver;
    let result: Result<(), String> = async {
        let Some(record) = ps_db::servers::get_server(db, data.server_id)
            .await
            .map_err(|error| error.to_string())?
        else {
            emit_business_error(emitter, "Server not found".to_string());
            return Ok(());
        };
        // An explicit stop outranks the restart a pending relocation would do.
        if let Some(flag) = &record.pending_relocation {
            let mut stopped = serde_json::Map::new();
            stopped.insert(
                "pending_relocation".to_string(),
                Value::from(pending_relocation_with(flag, false)),
            );
            ps_db::servers::update_server(db, record.id, &stopped)
                .await
                .map_err(|error| error.to_string())?;
        }
        emit_creation_progress(emitter, &format!("Stopping server \"{}\"...", record.name));
        let (success, status) = if record.server_type == "native" {
            emit_creation_progress(emitter, "Sending shutdown command to server...");
            let success =
                native_process::stop_server_process(&record, &services.palworld_api).await;
            if success {
                let mut pid_update = serde_json::Map::new();
                pid_update.insert("pid".to_string(), Value::Null);
                ps_db::servers::update_server(db, record.id, &pid_update)
                    .await
                    .map_err(|error| error.to_string())?;
            }
            (success, Some(native_process::process_status(None)))
        } else {
            emit_creation_progress(emitter, "Stopping Docker container...");
            let docker_api = services.docker.as_ref();
            let success = docker::stop_server_container(docker_api, &record.container_name).await;
            let status = docker::container_status(docker_api, &record.container_name).await;
            (success, status)
        };
        emit_creation_progress(emitter, "");
        emitter.emit(
            MessageType::ServerStatusUpdate,
            &serde_json::json!({ "server_id": record.id, "status": status, "success": success }),
        );
        Ok(())
    }
    .await;
    if let Err(message) = result {
        emit_business_error(emitter, format!("Failed to stop server: {message}"));
    }
    Ok(())
}
