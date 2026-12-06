use serde_json::Value;

use crate::dispatcher::HandlerCtx;
use crate::handler_error::HandlerError;
use crate::messages::MessageType;
use crate::services::ServerServices;

use super::emit_business_error;

fn default_api_method() -> String {
    "GET".to_string()
}

#[derive(Debug, serde::Deserialize)]
pub struct ServerApiCallData {
    pub server_id: i64,
    pub endpoint: String,
    #[serde(default = "default_api_method")]
    pub method: String,
    #[serde(default)]
    pub payload: Option<Value>,
}

/// Proxies to the Palworld dedicated-server REST API at
/// 127.0.0.1:{rest_api_port} using the server's admin_password.
pub async fn handle_server_api_call(
    services: &ServerServices,
    data: ServerApiCallData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let emitter = ctx.emitter;
    let record = match ps_db::servers::get_server(&*ctx.app.driver, data.server_id).await {
        Ok(Some(record)) => record,
        Ok(None) => {
            emit_business_error(emitter, "Server not found".to_string());
            return Ok(());
        }
        Err(error) => {
            emit_business_error(emitter, format!("API call failed: {error}"));
            return Ok(());
        }
    };
    match services
        .palworld_api
        .rest_api_call(
            "127.0.0.1",
            record.rest_api_port as u16,
            &record.admin_password,
            &data.endpoint,
            &data.method,
            data.payload.as_ref(),
        )
        .await
    {
        Ok(result) => emitter.emit(
            MessageType::ServerApiResponse,
            &serde_json::json!({
                "server_id": record.id,
                "endpoint": data.endpoint,
                "result": result
            }),
        ),
        Err(error) => emit_business_error(emitter, format!("API call failed: {error}")),
    }
    Ok(())
}
