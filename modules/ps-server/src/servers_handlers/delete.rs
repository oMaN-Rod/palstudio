use crate::dispatcher::HandlerCtx;
use crate::handler_error::HandlerError;
use crate::messages::MessageType;
use crate::mods_handlers::emit_refusal;
use crate::services::mods::LibraryPaths;
use crate::services::{docker, native_process, ServerServices};

use super::shared::lock_server_target;
use super::{emit_business_error, ServerIdData};

pub async fn handle_delete_server(
    services: &ServerServices,
    library: &LibraryPaths,
    data: ServerIdData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let server_lock = services.server_locks.of(data.server_id);
    let _server_guard = server_lock.lock().await;
    let _apply_guard = match lock_server_target(library, &*ctx.app.driver, data.server_id).await {
        Ok(guard) => guard,
        Err((code, message, detail)) => {
            emit_refusal(
                ctx,
                MessageType::DeleteServer,
                serde_json::json!({ "server_id": data.server_id }),
                code,
                message,
                detail,
            );
            return Ok(());
        }
    };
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
        if record.server_type == "native" {
            if record.pid.is_some() {
                native_process::stop_server_process(&record, &services.palworld_api).await;
            }
            // Native installs keep their files on disk; only the DB row goes.
        } else {
            let docker_api = services.docker.as_ref();
            docker::stop_server_container(docker_api, &record.container_name).await;
            // Removal result is deliberately ignored: a Docker-side failure must
            // not block deleting the DB row or change the response.
            docker::remove_server_container(
                docker_api,
                &record.container_name,
                Some(&record.data_volume_name),
            )
            .await;
        }
        if let Err(error) = crate::mod_target_service::forget(db, record.id).await {
            tracing::error!(%error, server_id = record.id, "mod target removal failed");
        }
        ps_db::servers::delete_server(db, record.id)
            .await
            .map_err(|error| error.to_string())?;
        emitter.emit(
            MessageType::DeleteServer,
            &serde_json::json!({ "server_id": record.id }),
        );
        Ok(())
    }
    .await;
    if let Err(message) = result {
        emit_business_error(emitter, format!("Failed to delete server: {message}"));
    }
    Ok(())
}
