//! Servers-handler tests, grouped by concern.

use std::path::Path;

use ps_db::servers::{NewServer, ServerRecord};

use super::*;

use crate::servers_handlers::relocation::apply_closed_cleanly;
use crate::servers_handlers::test_env::{docker_new_server, TestEnv};
use crate::services::docker;
use crate::services::mods::LibraryPaths;

mod backfill;
mod create;
mod delete;
mod gamedata;
mod import;
mod list_get;
mod relocation;
mod relocation_locks;
mod save_ops;
mod start;
mod stop_api;
mod update;
mod wire_json;

fn pre_feature_binds() -> serde_json::Value {
    serde_json::json!([
        "ps-alpha-data:/palworld/:rw",
        "/srv/alpha/saves:/palworld/Pal/Saved/:rw",
        "/srv/alpha/mods:/palworld/Pal/Binaries/Win64/Mods/:rw",
        "/srv/alpha/logicmods:/palworld/Pal/Content/Paks/LogicMods/:rw",
        "/srv/alpha/nativemods:/palworld/nativemods/:rw",
    ])
}

fn scratch_docker_server(env: &TestEnv, container_name: &str) -> NewServer {
    let mut new_server = docker_new_server(container_name);
    new_server.paks_path = env
        ._scratch
        .path()
        .join(container_name)
        .join("paks")
        .to_string_lossy()
        .into_owned();
    new_server
}

async fn set_pending_relocation(env: &TestEnv, server_id: i64) {
    let mut updates = serde_json::Map::new();
    updates.insert(
        "pending_relocation".to_string(),
        serde_json::json!(r#"{"op":"relocate","was_running":false}"#),
    );
    ps_db::servers::update_server(&*env.app.driver, server_id, &updates)
        .await
        .unwrap()
        .unwrap();
}

async fn start(env: &mut TestEnv, server_id: i64) -> Vec<serde_json::Value> {
    let services = env.services.clone();
    let library = LibraryPaths::new(env._scratch.path());
    let mut ctx = env.ctx();
    handle_start_server(&services, &library, ServerIdData { server_id }, &mut ctx)
        .await
        .unwrap();
    env.drain()
}

fn relocatable_docker_server(env: &TestEnv, container_name: &str) -> NewServer {
    let base = env._scratch.path().join(container_name);
    let column = |name: &str| base.join(name).to_string_lossy().into_owned();
    let mut new_server = docker_new_server(container_name);
    new_server.saves_path = column("saves");
    new_server.mods_path = column("mods");
    new_server.logicmods_path = column("logicmods");
    new_server.nativemods_path = column("nativemods");
    new_server.paks_path = column("paks");
    new_server
}

async fn store_cool_mod(db: &dyn ps_db::DbDriver, library: &LibraryPaths, scratch: &Path) {
    use crate::services::mods::library;
    use ps_core::mods::{FileRoute, InstallManifest, ModType, RouteKind, SourceHint};
    let extracted = scratch.join("cool-mod-extracted");
    std::fs::create_dir_all(extracted.join("CoolMod")).unwrap();
    std::fs::write(extracted.join("CoolMod").join("config.lua"), b"defaults").unwrap();
    let manifest = InstallManifest {
        folder_name: "CoolMod".to_string(),
        display_name: "CoolMod".to_string(),
        mod_type: ModType::Ue4ss,
        version: "1.0".to_string(),
        routes: vec![FileRoute {
            archive_path: "CoolMod/config.lua".to_string(),
            rel_path: "CoolMod/config.lua".to_string(),
            kind: RouteKind::Ue4ss,
        }],
        decisions: Vec::new(),
        platform_filtered: None,
        source: SourceHint::default(),
    };
    library::store(
        db,
        library,
        &library::StoreRequest {
            mod_id: "coolmod",
            manifest: &manifest,
            extracted_root: &extracted,
            archive: None,
            source_kind: "local",
            source_ref: "{}",
            custom_name: None,
        },
    )
    .await
    .unwrap();
}

/// A stopped docker server `alpha` whose applied mod file the user has edited.
async fn server_with_an_edited_mod(env: &mut TestEnv) -> (ServerRecord, std::path::PathBuf) {
    let db = env.app.driver.clone();
    let record = ps_db::servers::create_server(&*db, relocatable_docker_server(env, "alpha"))
        .await
        .unwrap();
    let target_id = crate::mod_target_service::ensure_for(&*db, &record, &env.services.app_root)
        .await
        .unwrap()
        .expect("a new server has no target yet");
    let library = LibraryPaths::new(env._scratch.path());
    store_cool_mod(&*db, &library, env._scratch.path()).await;
    ps_db::mod_profiles::set_mod(
        &*db,
        &ps_db::mod_profiles::ProfileModRow {
            profile_id: format!("{target_id}/default"),
            mod_id: "coolmod".to_string(),
            mod_version_id: None,
            enabled: true,
            load_order: 0,
        },
    )
    .await
    .unwrap();
    let target = ps_db::mod_targets::get(&*db, &target_id)
        .await
        .unwrap()
        .unwrap();
    let applied = crate::mods_handlers::run_apply(
        &env.services,
        &library,
        &*db,
        &env.emitter,
        &target,
        &[],
        true,
    )
    .await;
    assert!(
        !applied.is_null() && apply_closed_cleanly(&applied),
        "{applied}"
    );
    let deployed = Path::new(&record.mods_path)
        .join("CoolMod")
        .join("config.lua");
    assert!(deployed.is_file(), "{deployed:?}");
    std::fs::write(&deployed, b"the user's settings").unwrap();
    env.docker.statuses.lock().unwrap().insert(
        "alpha".to_string(),
        serde_json::json!({
            "State": {"Status": "exited", "Running": false, "StartedAt": null},
            "HostConfig": {"Binds": docker::build_binds(&record)}
        }),
    );
    env.drain();
    env.docker.calls.lock().unwrap().clear();
    (record, deployed)
}

fn moved_mods_dir(env: &TestEnv) -> std::path::PathBuf {
    env._scratch.path().join("alpha").join("mods-moved")
}

async fn update(
    env: &mut TestEnv,
    server_id: i64,
    updates: serde_json::Map<String, serde_json::Value>,
) -> Vec<serde_json::Value> {
    let services = env.services.clone();
    let library = LibraryPaths::new(env._scratch.path());
    let mut ctx = env.ctx();
    handle_update_server(
        &services,
        &library,
        UpdateServerData { server_id, updates },
        &mut ctx,
    )
    .await
    .unwrap();
    env.drain()
}

async fn update_mods_path(
    env: &mut TestEnv,
    server_id: i64,
    mods_path: &Path,
) -> Vec<serde_json::Value> {
    let mut updates = serde_json::Map::new();
    updates.insert(
        "mods_path".to_string(),
        serde_json::json!(mods_path.to_string_lossy()),
    );
    update(env, server_id, updates).await
}

async fn list(env: &mut TestEnv) -> Vec<serde_json::Value> {
    let services = env.services.clone();
    let library = LibraryPaths::new(env._scratch.path());
    let mut ctx = env.ctx();
    handle_list_servers(&services, &library, serde_json::Value::Null, &mut ctx)
        .await
        .unwrap();
    env.drain()
}

fn data_of<'a>(messages: &'a [serde_json::Value], message_type: &str) -> &'a serde_json::Value {
    &messages
        .iter()
        .find(|message| message["type"] == message_type)
        .unwrap_or_else(|| panic!("no {message_type} frame in {messages:?}"))["data"]
}

fn calls(env: &TestEnv) -> Vec<String> {
    env.docker.calls.lock().unwrap().clone()
}

async fn stored(env: &TestEnv, server_id: i64) -> ServerRecord {
    ps_db::servers::get_server(&*env.app.driver, server_id)
        .await
        .unwrap()
        .unwrap()
}

/// Relocates `alpha`'s mods onto a directory already holding an unmanaged
/// file at the mod's destination. Returns the edited file, the blocker, and
/// the update's frames.
async fn a_blocked_relocation(
    env: &mut TestEnv,
) -> (
    ServerRecord,
    std::path::PathBuf,
    std::path::PathBuf,
    Vec<serde_json::Value>,
) {
    let (record, deployed) = server_with_an_edited_mod(env).await;
    let moved = moved_mods_dir(env);
    let blocker = moved.join("CoolMod").join("config.lua");
    std::fs::create_dir_all(blocker.parent().unwrap()).unwrap();
    std::fs::write(&blocker, b"someone else's").unwrap();
    let messages = update_mods_path(env, record.id, &moved).await;
    (record, deployed, blocker, messages)
}

fn set_running(env: &TestEnv, container_name: &str) {
    env.docker
        .statuses
        .lock()
        .unwrap()
        .get_mut(container_name)
        .unwrap()["State"] =
        serde_json::json!({"Status": "running", "Running": true, "StartedAt": "x"});
}

fn write_blocker(dir: &Path) -> std::path::PathBuf {
    let blocker = dir.join("CoolMod").join("config.lua");
    std::fs::create_dir_all(blocker.parent().unwrap()).unwrap();
    std::fs::write(&blocker, b"someone else's").unwrap();
    blocker
}

fn copy_dir_recursive(source: &std::path::Path, dest: &std::path::Path) {
    std::fs::create_dir_all(dest).unwrap();
    for entry in std::fs::read_dir(source).unwrap().flatten() {
        let target = dest.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir_recursive(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}
