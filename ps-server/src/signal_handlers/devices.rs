use super::*;

pub(crate) fn device_entry(
    device: &ps_db::signal_devices::SignalDevice,
    connected_device_id: Option<&str>,
) -> Value {
    let mut entry = serde_json::json!({
        "deviceId": device.device_id,
        "name": device.name,
        "createdAtMs": device.created_at_ms,
        "connected": connected_device_id == Some(device.device_id.as_str()),
    });
    if let Some(last_seen_ms) = device.last_seen_ms {
        entry["lastSeenMs"] = serde_json::json!(last_seen_ms);
    }
    entry
}

async fn device_list_payload(
    services: &ServerServices,
    ctx: &HandlerCtx<'_>,
) -> Result<Value, String> {
    let devices = ps_db::signal_devices::list_devices(&*ctx.app.driver)
        .await
        .map_err(|error| error.to_string())?;
    let connected = services.signal.lock().await.connected_device();
    let connected_id = connected.as_ref().map(|device| device.device_id.as_str());
    Ok(serde_json::json!({
        "devices": devices
            .iter()
            .map(|device| device_entry(device, connected_id))
            .collect::<Vec<_>>(),
    }))
}

async fn emit_device_list(
    services: &ServerServices,
    request: MessageType,
    ctx: &mut HandlerCtx<'_>,
) {
    match device_list_payload(services, ctx).await {
        Ok(payload) => ctx.emitter.emit(request, &payload),
        Err(message) => refuse(ctx.emitter, request, message),
    }
}

#[derive(Debug, serde::Deserialize)]
struct SignalSetArmedData {
    armed: bool,
}

#[derive(Debug, serde::Deserialize)]
struct SignalDeviceData {
    device_id: String,
}

#[derive(Debug, serde::Deserialize)]
struct SignalRenameDeviceData {
    device_id: String,
    name: String,
}

pub async fn handle_signal_set_armed(
    services: &ServerServices,
    data: Value,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    if !admit_remote_access_control(MessageType::SignalSetArmed, ctx) {
        return Ok(());
    }
    let payload: SignalSetArmedData = match parse_payload(data) {
        Ok(payload) => payload,
        Err(message) => {
            refuse(ctx.emitter, MessageType::SignalSetArmed, message);
            return Ok(());
        }
    };

    let mut manager = services.signal.lock().await;
    match manager.set_armed(payload.armed, ctx.app).await {
        Ok(()) => {
            let status = manager_status_payload(&manager, true);
            drop(manager);
            ctx.emitter.emit(MessageType::SignalSetArmed, &status);
        }
        Err(message) => {
            drop(manager);
            refuse(ctx.emitter, MessageType::SignalSetArmed, message);
        }
    }
    Ok(())
}

pub async fn handle_signal_list_devices(
    services: &ServerServices,
    _data: Value,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    if !admit_remote_access_control(MessageType::SignalListDevices, ctx) {
        return Ok(());
    }
    emit_device_list(services, MessageType::SignalListDevices, ctx).await;
    Ok(())
}

pub async fn handle_signal_rename_device(
    services: &ServerServices,
    data: Value,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    if !admit_remote_access_control(MessageType::SignalRenameDevice, ctx) {
        return Ok(());
    }
    let payload: SignalRenameDeviceData = match parse_payload(data) {
        Ok(payload) => payload,
        Err(message) => {
            refuse(ctx.emitter, MessageType::SignalRenameDevice, message);
            return Ok(());
        }
    };
    let name = payload.name.trim();
    if name.is_empty() {
        refuse(
            ctx.emitter,
            MessageType::SignalRenameDevice,
            EMPTY_DEVICE_NAME_MESSAGE,
        );
        return Ok(());
    }

    match ps_db::signal_devices::rename_device(&*ctx.app.driver, &payload.device_id, name).await {
        Ok(false) => refuse(
            ctx.emitter,
            MessageType::SignalRenameDevice,
            UNKNOWN_DEVICE_MESSAGE,
        ),
        Ok(true) => emit_device_list(services, MessageType::SignalRenameDevice, ctx).await,
        Err(error) => refuse(
            ctx.emitter,
            MessageType::SignalRenameDevice,
            error.to_string(),
        ),
    }
    Ok(())
}

pub async fn handle_signal_revoke_device(
    services: &ServerServices,
    data: Value,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    if !admit_remote_access_control(MessageType::SignalRevokeDevice, ctx) {
        return Ok(());
    }
    let payload: SignalDeviceData = match parse_payload(data) {
        Ok(payload) => payload,
        Err(message) => {
            refuse(ctx.emitter, MessageType::SignalRevokeDevice, message);
            return Ok(());
        }
    };

    match ps_db::signal_devices::delete_device(&*ctx.app.driver, &payload.device_id).await {
        Ok(false) => refuse(
            ctx.emitter,
            MessageType::SignalRevokeDevice,
            UNKNOWN_DEVICE_MESSAGE,
        ),
        Ok(true) => {
            services
                .signal
                .lock()
                .await
                .revoke_device_session(&payload.device_id)
                .await;
            emit_device_list(services, MessageType::SignalRevokeDevice, ctx).await;
        }
        Err(error) => refuse(
            ctx.emitter,
            MessageType::SignalRevokeDevice,
            error.to_string(),
        ),
    }
    Ok(())
}

pub async fn handle_signal_reset_remote_access(
    services: &ServerServices,
    _data: Value,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    if !admit_remote_access_control(MessageType::SignalResetRemoteAccess, ctx) {
        return Ok(());
    }
    let mut manager = services.signal.lock().await;
    match manager.reset_remote_access(ctx.app).await {
        Ok(()) => {
            let status = manager_status_payload(&manager, true);
            drop(manager);
            ctx.emitter
                .emit(MessageType::SignalResetRemoteAccess, &status);
        }
        Err(message) => {
            drop(manager);
            refuse(ctx.emitter, MessageType::SignalResetRemoteAccess, message);
        }
    }
    Ok(())
}
