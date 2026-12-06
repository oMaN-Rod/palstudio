use serde_json::Value;

use ps_db::servers::NewServer;

use crate::dispatcher::HandlerCtx;
use crate::handler_error::HandlerError;
use crate::messages::MessageType;
use crate::services::mods::settings;
use crate::services::{docker, native_config, native_process, ServerServices};

use super::shared::{docker_server_dir, emit_creation_progress};
use super::{emit_business_error, server_to_wire_json};

fn default_image_name() -> String {
    "omanrod/psp-palworld-server".to_string()
}
fn default_server_type() -> String {
    "docker".to_string()
}
fn default_game_port() -> i64 {
    8211
}
fn default_query_port() -> i64 {
    27015
}
fn default_rest_api_port() -> i64 {
    8212
}
fn default_server_name() -> String {
    "PalStudio Palworld Server".to_string()
}
fn default_admin_password() -> String {
    "admin".to_string()
}
fn default_max_players() -> i64 {
    16
}

#[derive(Debug, serde::Deserialize)]
pub struct CreateServerData {
    pub name: String,
    pub container_name: String,
    #[serde(default = "default_image_name")]
    pub image_name: String,
    #[serde(default = "default_server_type")]
    pub server_type: String,
    #[serde(default = "default_game_port")]
    pub game_port: i64,
    #[serde(default = "default_query_port")]
    pub query_port: i64,
    #[serde(default = "default_rest_api_port")]
    pub rest_api_port: i64,
    #[serde(default = "default_server_name")]
    pub server_name: String,
    #[serde(default)]
    pub server_description: String,
    #[serde(default)]
    pub server_password: String,
    #[serde(default = "default_admin_password")]
    pub admin_password: String,
    #[serde(default = "default_max_players")]
    pub max_players: i64,
    #[serde(default)]
    pub env_vars: serde_json::Map<String, Value>,
    #[serde(default)]
    pub steamcmd_path: String,
    #[serde(default)]
    pub install_path: String,
    #[serde(default)]
    pub launch_args: String,
    #[serde(default)]
    pub workshop_dir: String,
}

async fn persist_steamcmd_path(
    db: &dyn ps_db::DbDriver,
    server_id: i64,
    steamcmd_path: &str,
) -> Result<(), String> {
    let mut updates = serde_json::Map::new();
    updates.insert(
        "steamcmd_path".to_string(),
        Value::String(steamcmd_path.to_string()),
    );
    ps_db::servers::update_server(db, server_id, &updates)
        .await
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// Returns `Err(String)` only for failures the caller renders as
/// "Failed to create server: {e}"; every business rejection emits its own
/// `error` frame and returns `Ok(())`.
async fn create_server_impl(
    services: &ServerServices,
    data: CreateServerData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), String> {
    let emitter = ctx.emitter;
    let db = &*ctx.app.driver;
    let is_native = data.server_type == "native";

    let allocated = ps_db::servers::allocated_ports(db)
        .await
        .map_err(|error| error.to_string())?;
    for port in [data.game_port, data.query_port, data.rest_api_port] {
        if allocated.contains(&(port as u16)) {
            emit_business_error(
                emitter,
                format!("Port {port} is already allocated to another server"),
            );
            return Ok(());
        }
    }

    if is_native {
        if data.install_path.is_empty() {
            emit_business_error(
                emitter,
                "Install path is required for native servers".to_string(),
            );
            return Ok(());
        }
        emit_creation_progress(emitter, "Validating server configuration...");

        let mut workshop_dir = data.workshop_dir.clone();
        if workshop_dir.is_empty() {
            emit_creation_progress(emitter, "Auto-detecting Steam Workshop directory...");
            workshop_dir = settings::find_steam_workshop_dir().unwrap_or_default();
            if workshop_dir.is_empty() {
                emit_creation_progress(
                    emitter,
                    "Steam Workshop directory not found (can be set later)",
                );
            } else {
                emit_creation_progress(emitter, &format!("Found Steam Workshop at {workshop_dir}"));
            }
        }

        let new_server = NewServer {
            name: data.name.clone(),
            container_name: data.container_name.clone(),
            image_name: String::new(),
            server_type: "native".to_string(),
            game_port: data.game_port,
            query_port: data.query_port,
            rest_api_port: data.rest_api_port,
            data_volume_name: String::new(),
            saves_path: native_config::saves_path(&data.install_path),
            mods_path: native_config::mods_path(&data.install_path),
            logicmods_path: native_config::logicmods_path(&data.install_path),
            nativemods_path: native_config::nativemods_path(&data.install_path),
            paks_path: native_config::paks_path(&data.install_path),
            install_path: data.install_path.clone(),
            steamcmd_path: data.steamcmd_path.clone(),
            launch_args: data.launch_args.clone(),
            workshop_dir: workshop_dir.clone(),
            server_name: data.server_name.clone(),
            server_description: data.server_description.clone(),
            server_password: data.server_password.clone(),
            admin_password: data.admin_password.clone(),
            max_players: data.max_players,
            env_vars: data.env_vars.clone(),
        };
        let mut record = ps_db::servers::create_server(db, new_server)
            .await
            .map_err(|error| error.to_string())?;

        // SteamCMD resolution: user-provided > auto-detect > auto-download.
        let mut steamcmd_path = data.steamcmd_path.clone();
        if steamcmd_path.is_empty() {
            emit_creation_progress(emitter, "Auto-detecting SteamCMD...");
            if let Some(found) = native_process::find_steamcmd() {
                emit_creation_progress(emitter, &format!("Found SteamCMD at {found}"));
                persist_steamcmd_path(db, record.id, &found).await?;
                steamcmd_path = found;
            }
        }

        emit_creation_progress(emitter, "Searching for existing PalServer installation...");
        let source_path = native_process::find_existing_server(&steamcmd_path, &data.install_path);
        if let Some(ref source) = source_path {
            emit_creation_progress(
                emitter,
                &format!("Found existing server at {source}, copying base files..."),
            );
        } else {
            if steamcmd_path.is_empty() {
                let steamcmd_dir = native_process::default_steamcmd_dir();
                emit_creation_progress(
                    emitter,
                    &format!(
                        "SteamCMD not found. Downloading to {}...",
                        steamcmd_dir.display()
                    ),
                );
                let downloaded = native_process::ensure_steamcmd(&steamcmd_dir)
                    .await
                    .map_err(|error| error.to_string())?;
                steamcmd_path = downloaded.to_string_lossy().to_string();
                persist_steamcmd_path(db, record.id, &steamcmd_path).await?;
            } else {
                let steamcmd_dir = if steamcmd_path.ends_with(".exe") {
                    std::path::Path::new(&steamcmd_path)
                        .parent()
                        .map(|parent| parent.to_path_buf())
                        .unwrap_or_default()
                } else {
                    std::path::PathBuf::from(&steamcmd_path)
                };
                emit_creation_progress(emitter, "Setting up SteamCMD...");
                native_process::ensure_steamcmd(&steamcmd_dir)
                    .await
                    .map_err(|error| error.to_string())?;
            }
            emit_creation_progress(
                emitter,
                "Downloading Palworld Dedicated Server via SteamCMD (this may take a while)...",
            );
            record = ps_db::servers::get_server(db, record.id)
                .await
                .map_err(|error| error.to_string())?
                .ok_or_else(|| "server row vanished during creation".to_string())?;
            if record.steamcmd_path.is_empty() {
                persist_steamcmd_path(db, record.id, &steamcmd_path).await?;
                record = ps_db::servers::get_server(db, record.id)
                    .await
                    .map_err(|error| error.to_string())?
                    .ok_or_else(|| "server row vanished during creation".to_string())?;
            }
        }

        let created = native_process::create_native_server(&record, source_path.as_deref()).await;
        if !created {
            ps_db::servers::delete_server(db, record.id)
                .await
                .map_err(|error| error.to_string())?;
            emit_creation_progress(emitter, "");
            emit_business_error(
                emitter,
                "Failed to create native server installation".to_string(),
            );
            return Ok(());
        }

        if let Err(error) =
            crate::mod_target_service::ensure_for(db, &record, &services.app_root).await
        {
            tracing::error!(%error, server_id = record.id, "mod target creation failed");
        }

        emit_creation_progress(emitter, "Writing server configuration files...");
        let mut warnings: Vec<String> = Vec::new();
        if let Err(error) = settings::ensure_mod_settings(&record) {
            tracing::warn!(%error, server_id = record.id, "mod settings were not prepared");
            warnings.push(error.to_string());
        }
        emit_creation_progress(emitter, "");

        let mut result = server_to_wire_json(&record);
        result["status"] =
            serde_json::to_value(native_process::process_status(record.pid)).expect("serializes");
        result["player_count"] = Value::from(0);
        if !warnings.is_empty() {
            result["warnings"] = Value::from(warnings);
        }
        emitter.emit(MessageType::CreateServer, &result);
    } else {
        emit_creation_progress(emitter, "Validating server configuration...");
        let base_path = docker_server_dir(&services.app_root, &data.container_name);
        let new_server = NewServer {
            name: data.name.clone(),
            container_name: data.container_name.clone(),
            image_name: data.image_name.clone(),
            server_type: "docker".to_string(),
            game_port: data.game_port,
            query_port: data.query_port,
            rest_api_port: data.rest_api_port,
            data_volume_name: format!("ps-{}-data", data.container_name),
            saves_path: base_path.join("saves").to_string_lossy().to_string(),
            mods_path: base_path.join("mods").to_string_lossy().to_string(),
            logicmods_path: base_path.join("logicmods").to_string_lossy().to_string(),
            nativemods_path: base_path.join("nativemods").to_string_lossy().to_string(),
            paks_path: base_path.join("paks").to_string_lossy().to_string(),
            install_path: String::new(),
            steamcmd_path: String::new(),
            launch_args: String::new(),
            workshop_dir: String::new(),
            server_name: data.server_name.clone(),
            server_description: data.server_description.clone(),
            server_password: data.server_password.clone(),
            admin_password: data.admin_password.clone(),
            max_players: data.max_players,
            env_vars: data.env_vars.clone(),
        };
        let record = ps_db::servers::create_server(db, new_server)
            .await
            .map_err(|error| error.to_string())?;

        emit_creation_progress(
            emitter,
            &format!("Pulling Docker image {}...", data.image_name),
        );
        docker::create_server_container(services.docker.as_ref(), &record)
            .await
            .map_err(|error| error.to_string())?;
        emit_creation_progress(emitter, "Container started successfully");
        emit_creation_progress(emitter, "");

        if let Err(error) =
            crate::mod_target_service::ensure_for(db, &record, &services.app_root).await
        {
            tracing::error!(%error, server_id = record.id, "mod target creation failed");
        }

        let status =
            docker::container_status(services.docker.as_ref(), &record.container_name).await;
        let mut result = server_to_wire_json(&record);
        result["status"] = serde_json::to_value(&status).expect("serializes");
        result["player_count"] = Value::from(0);
        emitter.emit(MessageType::CreateServer, &result);
    }
    Ok(())
}

pub async fn handle_create_server(
    services: &ServerServices,
    data: CreateServerData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    if let Err(message) = create_server_impl(services, data, ctx).await {
        emit_business_error(ctx.emitter, format!("Failed to create server: {message}"));
    }
    Ok(())
}
