use std::path::PathBuf;

use crate::signal::manager::SourceSelection;
use crate::signal::peer::IceServerConfig;

use super::*;

pub(crate) fn pairing_allowed(is_loopback: bool, allow_remote: bool) -> bool {
    is_loopback || allow_remote
}

pub(crate) fn remote_pairing_env_allows(value: Option<&str>) -> bool {
    value == Some("1")
}

pub(crate) fn pairing_control_allowed(ctx: &HandlerCtx<'_>) -> bool {
    let allow_remote = remote_pairing_env_allows(
        std::env::var(ALLOW_REMOTE_PAIRING_VAR)
            .or_else(|_| std::env::var(LEGACY_ALLOW_REMOTE_PAIRING_VAR))
            .ok()
            .as_deref(),
    );
    pairing_allowed(ctx.is_loopback, allow_remote)
}

pub(crate) fn admit_pairing_control(request: MessageType, ctx: &HandlerCtx<'_>) -> bool {
    admit(request, ctx, PAIRING_GATE_MESSAGE)
}

pub(crate) fn admit_remote_access_control(request: MessageType, ctx: &HandlerCtx<'_>) -> bool {
    admit(request, ctx, REMOTE_ACCESS_GATE_MESSAGE)
}

fn admit(request: MessageType, ctx: &HandlerCtx<'_>, message: &str) -> bool {
    if pairing_control_allowed(ctx) {
        return true;
    }
    refuse(ctx.emitter, request, message);
    false
}

#[derive(Debug, Default, serde::Deserialize)]
pub(crate) struct SignalStartPairingData {
    #[serde(default)]
    turn: Option<TurnServerData>,
}

#[derive(serde::Deserialize)]
struct TurnServerData {
    urls: Vec<String>,
    #[serde(default)]
    username: Option<String>,
    #[serde(default)]
    credential: Option<String>,
}

impl std::fmt::Debug for TurnServerData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TurnServerData")
            .field("urls", &self.urls)
            .field("username", &self.username.as_ref().map(|_| "<redacted>"))
            .field(
                "credential",
                &self.credential.as_ref().map(|_| "<redacted>"),
            )
            .finish()
    }
}

pub(crate) fn parse_ice_servers(data: Value) -> Result<Vec<IceServerConfig>, String> {
    if data.is_null() {
        return Ok(Vec::new());
    }
    let parsed: SignalStartPairingData =
        serde_json::from_value(data).map_err(|error| error.to_string())?;
    Ok(parsed
        .turn
        .map(|turn| {
            vec![IceServerConfig {
                urls: turn.urls,
                username: turn.username,
                credential: turn.credential,
            }]
        })
        .unwrap_or_default())
}

pub(crate) fn parse_selection(data: &SignalSetSourceData) -> Result<SourceSelection, String> {
    match data.kind.as_str() {
        "off" => Ok(SourceSelection::Off),
        "file" => Ok(SourceSelection::File {
            path: data.path.clone().map(PathBuf::from),
        }),
        "server" => match data.server_id {
            Some(server_id) => Ok(SourceSelection::Server { server_id }),
            None => Err("server_id is required for kind \"server\"".to_string()),
        },
        other => Err(format!("Unknown source kind: {other}")),
    }
}
