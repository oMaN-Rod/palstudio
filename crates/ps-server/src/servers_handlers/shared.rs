use std::path::Path;

use serde_json::Value;

use ps_db::servers::ServerRecord;

use crate::emitter::Emitter;
use crate::messages::MessageType;
use crate::services::mods::{deploy, LibraryPaths};
use crate::services::{docker, native_process, ServerProcessStatus, ServerServices};

#[derive(Debug, serde::Deserialize)]
pub struct ServerIdData {
    pub server_id: i64,
}

pub(crate) fn emit_business_error(emitter: &Emitter, message: String) {
    emitter.emit(
        MessageType::Error,
        &serde_json::json!({ "message": message }),
    );
}

pub fn server_to_wire_json(record: &ServerRecord) -> Value {
    serde_json::json!({
        "id": record.id,
        "name": record.name,
        "container_name": record.container_name,
        "image_name": record.image_name,
        "server_type": record.server_type,
        "game_port": record.game_port,
        "query_port": record.query_port,
        "rest_api_port": record.rest_api_port,
        "data_volume_name": record.data_volume_name,
        "saves_path": record.saves_path,
        "mods_path": record.mods_path,
        "logicmods_path": record.logicmods_path,
        "nativemods_path": record.nativemods_path,
        "paks_path": record.paks_path,
        "install_path": record.install_path,
        "steamcmd_path": record.steamcmd_path,
        "pid": record.pid,
        "launch_args": record.launch_args,
        "server_name": record.server_name,
        "server_description": record.server_description,
        "server_password": record.server_password,
        "admin_password": record.admin_password,
        "max_players": record.max_players,
        "workshop_dir": record.workshop_dir,
        "env_vars": Value::Object(record.env_vars.clone()),
        "created_at": record.created_at,
        "updated_at": record.updated_at,
    })
}

pub fn server_public_wire_json(record: &ServerRecord) -> Value {
    serde_json::json!({
        "id": record.id,
        "name": record.name,
        "container_name": record.container_name,
        "image_name": record.image_name,
        "server_type": record.server_type,
        "game_port": record.game_port,
        "query_port": record.query_port,
        "rest_api_port": record.rest_api_port,
        "data_volume_name": record.data_volume_name,
        "server_name": record.server_name,
        "server_description": record.server_description,
        "max_players": record.max_players,
        "created_at": record.created_at,
        "updated_at": record.updated_at,
    })
}

/// The FIRST world dir under saves/SaveGames/0 that has a Players dir wins;
/// later world dirs are not counted.
pub fn count_total_players(saves_path: &str) -> u64 {
    let save_games = std::path::Path::new(saves_path).join("SaveGames").join("0");
    let Ok(world_dirs) = std::fs::read_dir(&save_games) else {
        return 0;
    };
    for world_dir in world_dirs.flatten() {
        let players_dir = world_dir.path().join("Players");
        if players_dir.is_dir() {
            let Ok(player_files) = std::fs::read_dir(&players_dir) else {
                return 0;
            };
            return player_files
                .flatten()
                .filter(|file| {
                    let name = file.file_name().to_string_lossy().to_string();
                    name.ends_with(".sav") && !name.contains("_dps")
                })
                .count() as u64;
        }
    }
    0
}

pub(crate) async fn server_status(
    services: &ServerServices,
    record: &ServerRecord,
) -> Option<ServerProcessStatus> {
    if record.server_type == "native" {
        Some(native_process::process_status(record.pid))
    } else {
        docker::container_status(services.docker.as_ref(), &record.container_name).await
    }
}

pub(crate) async fn online_player_count(
    services: &ServerServices,
    record: &ServerRecord,
    status: &Option<ServerProcessStatus>,
) -> u64 {
    if status
        .as_ref()
        .map(|current| current.running)
        .unwrap_or(false)
    {
        services
            .palworld_api
            .get_player_count(
                "127.0.0.1",
                record.rest_api_port as u16,
                &record.admin_password,
            )
            .await
    } else {
        0
    }
}

pub(super) fn emit_creation_progress(emitter: &Emitter, message: &str) {
    emitter.emit(
        MessageType::ServerCreationProgress,
        &serde_json::json!({ "message": message }),
    );
}

pub(super) fn docker_server_dir(app_root: &Path, container_name: &str) -> std::path::PathBuf {
    app_root.join("servers").join(container_name)
}

pub(super) type RefusalParts = (&'static str, String, Value);

/// The apply lock of the server's mod target, or `None` when the server has no
/// target.
pub(super) async fn lock_server_target(
    library: &LibraryPaths,
    db: &dyn ps_db::DbDriver,
    server_id: i64,
) -> Result<Option<tokio::sync::OwnedMutexGuard<()>>, RefusalParts> {
    let target_id = format!("server-{server_id}");
    match ps_db::mod_targets::get(db, &target_id).await {
        Err(error) => Err(("db", error.to_string(), serde_json::json!({}))),
        Ok(None) => Ok(None),
        Ok(Some(target)) => deploy::try_lock_target(library, &target)
            .map(Some)
            .ok_or_else(|| {
                (
                    "apply_in_progress",
                    format!("an apply is running on {target_id}"),
                    serde_json::json!({ "target_id": target_id }),
                )
            }),
    }
}
