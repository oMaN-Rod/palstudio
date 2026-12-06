use std::collections::HashSet;
use std::path::Path;

use serde_json::Value;

use ps_db::servers::NewServer;

use crate::dispatcher::HandlerCtx;
use crate::handler_error::HandlerError;
use crate::messages::MessageType;
use crate::services::mods::settings;
use crate::services::{native_config, native_process, ServerServices};

use super::{count_total_players, emit_business_error, server_to_wire_json};

#[derive(Debug, serde::Deserialize)]
pub struct ImportServerData {
    pub install_path: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub query_port: Option<i64>,
    #[serde(default)]
    pub launch_args: Option<String>,
    #[serde(default)]
    pub workshop_dir: Option<String>,
}

fn assign_port(label: &str, wanted: i64, taken: &mut HashSet<u16>, notes: &mut Vec<String>) -> i64 {
    let mut got = wanted;
    while taken.contains(&(got as u16)) {
        got += 1;
    }
    taken.insert(got as u16);
    if got != wanted {
        notes.push(format!(
            "{label} port {wanted} was already in use; assigned {got} instead."
        ));
    }
    got
}

pub(super) fn reassign_import_ports(
    game: i64,
    query: i64,
    rest: i64,
    allocated: &HashSet<u16>,
) -> ((i64, i64, i64), Vec<String>) {
    let mut taken = allocated.clone();
    let mut notes = Vec::new();
    let game_new = assign_port("Game", game, &mut taken, &mut notes);
    let query_new = assign_port("Query", query, &mut taken, &mut notes);
    let rest_new = assign_port("REST API", rest, &mut taken, &mut notes);
    ((game_new, query_new, rest_new), notes)
}

fn import_slug(name: &str) -> String {
    let mut slug = String::new();
    let mut prev_dash = false;
    for ch in name.to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch);
            prev_dash = false;
        } else if !slug.is_empty() && !prev_dash {
            slug.push('-');
            prev_dash = true;
        }
    }
    let trimmed = slug.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "imported-server".to_string()
    } else {
        trimmed
    }
}

async fn import_server_impl(
    services: &ServerServices,
    data: ImportServerData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), String> {
    let emitter = ctx.emitter;
    let db = &*ctx.app.driver;

    let install_path = if data.install_path == "__select__" {
        if !ctx.app.config.desktop_mode {
            emit_business_error(
                emitter,
                "Desktop mode is required to browse for a folder".to_string(),
            );
            return Ok(());
        }
        match ctx.app.dialogs.pick_folder(None).await {
            Some(path) => path.to_string_lossy().into_owned(),
            None => return Ok(()), // user canceled — no error frame
        }
    } else {
        data.install_path.clone()
    };

    if !Path::new(&install_path).join("PalServer.exe").exists() {
        emit_business_error(
            emitter,
            "PalServer.exe not found in the selected folder".to_string(),
        );
        return Ok(());
    }

    if ps_db::servers::server_with_install_path(db, &install_path)
        .await
        .map_err(|error| error.to_string())?
        .is_some()
    {
        emit_business_error(emitter, "This server is already registered".to_string());
        return Ok(());
    }

    let config = native_config::parse_server_config_from_ini(&install_path);

    // Ports are reassigned in the DB only, not written back to the ini.
    let allocated = ps_db::servers::allocated_ports(db)
        .await
        .map_err(|error| error.to_string())?;
    let query_port = data.query_port.unwrap_or(27015);
    let ((game_port, query_port, rest_api_port), notifications) = reassign_import_ports(
        config.game_port,
        query_port,
        config.rest_api_port,
        &allocated,
    );

    let steamcmd_path = native_process::find_steamcmd().unwrap_or_default();
    let mut workshop_dir = data.workshop_dir.clone().unwrap_or_default();
    if workshop_dir.is_empty() {
        workshop_dir = settings::find_steam_workshop_dir().unwrap_or_default();
    }

    // Display name: user value, else parsed ServerName, else folder basename.
    let name = if data.name.trim().is_empty() {
        if !config.server_name.is_empty() {
            config.server_name.clone()
        } else {
            Path::new(&install_path)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "Imported Server".to_string())
        }
    } else {
        data.name.trim().to_string()
    };

    let new_server = NewServer {
        name: name.clone(),
        container_name: import_slug(&name),
        image_name: String::new(),
        server_type: "native".to_string(),
        game_port,
        query_port,
        rest_api_port,
        data_volume_name: String::new(),
        saves_path: native_config::saves_path(&install_path),
        mods_path: native_config::mods_path_for_import(&install_path),
        logicmods_path: native_config::logicmods_path(&install_path),
        nativemods_path: native_config::nativemods_path(&install_path),
        paks_path: native_config::paks_path(&install_path),
        install_path: install_path.clone(),
        steamcmd_path,
        launch_args: data.launch_args.clone().unwrap_or_default(),
        workshop_dir,
        server_name: config.server_name,
        server_description: config.server_description,
        server_password: config.server_password,
        admin_password: config.admin_password,
        max_players: config.max_players,
        env_vars: config.env_vars,
    };

    let record = ps_db::servers::create_server(db, new_server)
        .await
        .map_err(|error| error.to_string())?;

    if let Err(error) = crate::mod_target_service::ensure_for(db, &record, &services.app_root).await
    {
        tracing::error!(%error, server_id = record.id, "mod target creation failed");
    }

    let mut result = server_to_wire_json(&record);
    result["status"] =
        serde_json::to_value(native_process::process_status(record.pid)).expect("serializes");
    result["player_count"] = Value::from(0);
    result["total_players"] = Value::from(count_total_players(&record.saves_path));
    result["notifications"] = Value::from(notifications);
    emitter.emit(MessageType::ImportServer, &result);
    Ok(())
}

pub async fn handle_import_server(
    services: &ServerServices,
    data: ImportServerData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    if let Err(message) = import_server_impl(services, data, ctx).await {
        emit_business_error(ctx.emitter, format!("Failed to import server: {message}"));
    }
    Ok(())
}
