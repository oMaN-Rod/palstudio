use serde_json::Value;

use crate::dispatcher::HandlerCtx;
use crate::emitter::Emitter;
use crate::handler_error::HandlerError;
use crate::messages::MessageType;
use crate::mods_handlers::emit_refusal;
use crate::services::mods::LibraryPaths;
use crate::services::ServerServices;

use super::update::apply_native_runtime_change;
use super::{emit_business_error, server_status, server_to_wire_json, ServerIdData};

const GAMEDATA_LAUNCH_ARG: &str = "-enable-gamedata-api";

fn has_launch_arg(launch_args: &str, arg: &str) -> bool {
    launch_args
        .split_whitespace()
        .any(|existing| existing.eq_ignore_ascii_case(arg))
}

fn with_launch_arg_appended(launch_args: &str, arg: &str) -> String {
    if launch_args.trim().is_empty() {
        arg.to_string()
    } else {
        format!("{launch_args} {arg}")
    }
}

fn refuse_gamedata_launch_arg(emitter: &Emitter, message: impl Into<String>) {
    emitter.emit(
        MessageType::EnsureGamedataLaunchArg,
        &serde_json::json!({ "error": message.into() }),
    );
}

async fn ensure_gamedata_launch_arg_impl(
    services: &ServerServices,
    library: &LibraryPaths,
    data: ServerIdData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), String> {
    let emitter = ctx.emitter;
    let db = &*ctx.app.driver;
    let Some(record) = ps_db::servers::get_server(db, data.server_id)
        .await
        .map_err(|error| error.to_string())?
    else {
        refuse_gamedata_launch_arg(emitter, "Server not found");
        return Ok(());
    };
    if record.server_type != "native" {
        refuse_gamedata_launch_arg(
            emitter,
            "Launch arguments are not supported for container servers yet",
        );
        return Ok(());
    }

    let (record, refusal) = if has_launch_arg(&record.launch_args, GAMEDATA_LAUNCH_ARG) {
        (record, None)
    } else {
        let mut updates = serde_json::Map::new();
        updates.insert(
            "launch_args".to_string(),
            Value::from(with_launch_arg_appended(
                &record.launch_args,
                GAMEDATA_LAUNCH_ARG,
            )),
        );
        let Some(updated) = ps_db::servers::update_server(db, record.id, &updates)
            .await
            .map_err(|error| error.to_string())?
        else {
            refuse_gamedata_launch_arg(emitter, "Failed to update server");
            return Ok(());
        };
        apply_native_runtime_change(services, library, db, updated).await?
    };

    let status = server_status(services, &record).await;
    let mut result = server_to_wire_json(&record);
    result["status"] = serde_json::to_value(&status).expect("serializes");
    match refusal {
        Some((code, message, detail)) => emit_refusal(
            ctx,
            MessageType::EnsureGamedataLaunchArg,
            result,
            code,
            message,
            detail,
        ),
        None => emitter.emit(MessageType::EnsureGamedataLaunchArg, &result),
    }
    Ok(())
}

pub async fn handle_ensure_gamedata_launch_arg(
    services: &ServerServices,
    library: &LibraryPaths,
    data: ServerIdData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    if let Err(message) = ensure_gamedata_launch_arg_impl(services, library, data, ctx).await {
        emit_business_error(
            ctx.emitter,
            format!("Failed to enable the world data endpoint: {message}"),
        );
    }
    Ok(())
}
