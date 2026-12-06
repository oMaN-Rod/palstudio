use super::*;

#[tokio::test]
async fn load_server_save_requires_stopped_server() {
    let mut env = TestEnv::new().await;
    let record = ps_db::servers::create_server(&*env.app.driver, docker_new_server("running"))
        .await
        .unwrap();
    env.docker.statuses.lock().unwrap().insert(
        "running".to_string(),
        serde_json::json!({"State": {"Status": "running", "Running": true, "StartedAt": "x"}}),
    );
    let services = env.services.clone();
    let mut ctx = env.ctx();
    handle_load_server_save(
        &services,
        ServerIdData {
            server_id: record.id,
        },
        &mut ctx,
    )
    .await
    .unwrap();
    let messages = env.drain();
    assert_eq!(messages[0]["type"], "error");
    assert_eq!(
        messages[0]["data"]["message"],
        "Server must be stopped before loading saves. Please stop the server first."
    );
}

#[tokio::test]
async fn load_server_save_reports_missing_save_dir() {
    let mut env = TestEnv::new().await;
    let mut new_server = docker_new_server("empty-saves");
    new_server.saves_path = env
        ._scratch
        .path()
        .join("nosaves")
        .to_string_lossy()
        .to_string();
    let record = ps_db::servers::create_server(&*env.app.driver, new_server)
        .await
        .unwrap();
    let services = env.services.clone();
    let mut ctx = env.ctx();
    handle_load_server_save(
        &services,
        ServerIdData {
            server_id: record.id,
        },
        &mut ctx,
    )
    .await
    .unwrap();
    let messages = env.drain();
    assert_eq!(messages[0]["type"], "error");
    assert!(messages[0]["data"]["message"]
        .as_str()
        .unwrap()
        .starts_with("No save data found at "));
}

/// Full load path against the committed `v1_relics` world save fixture
/// (Level.sav + Players/). Never skips.
#[tokio::test]
async fn load_server_save_loads_world_and_emits_summaries() {
    let source_save_dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/saves/v1_relics");
    let mut env = TestEnv::new().await;
    // servers layout: <saves_path>/SaveGames/0/<world>/
    let saves_root = env._scratch.path().join("saves");
    let world_dir = saves_root.join("SaveGames").join("0").join("WORLD01");
    std::fs::create_dir_all(&world_dir).unwrap();
    for entry in std::fs::read_dir(&source_save_dir).unwrap().flatten() {
        let target = world_dir.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir_recursive(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
    let mut new_server = docker_new_server("world-host");
    new_server.saves_path = saves_root.to_string_lossy().to_string();
    let record = ps_db::servers::create_server(&*env.app.driver, new_server)
        .await
        .unwrap();
    // The full load path registers the loaded session in the store, which
    // needs a connection attachment; the real ws loop supplies one. Provide
    // a throwaway arc/id so the load can complete under a synthetic ctx.
    let mut session_arc: crate::SharedSession =
        std::sync::Arc::new(tokio::sync::Mutex::new(ps_core::session::Session::new()));
    let mut current_id: Option<uuid::Uuid> = None;
    let services = env.services.clone();
    let mut ctx = crate::dispatcher::HandlerCtx {
        session: &mut env.session,
        app: &env.app,
        emitter: &env.emitter,
        blueprints: &mut env.blueprints,
        is_loopback: false,
        write_allowed: true,
        mod_verification_subscribed: None,
        attachment: Some(crate::dispatcher::SessionAttachment {
            current_id: &mut current_id,
            arc: &mut session_arc,
        }),
    };
    handle_load_server_save(
        &services,
        ServerIdData {
            server_id: record.id,
        },
        &mut ctx,
    )
    .await
    .unwrap();
    let messages = env.drain();
    let types: Vec<&str> = messages
        .iter()
        .map(|message| message["type"].as_str().unwrap())
        .collect();
    // progress_message* then the three-response tail
    assert!(types.contains(&"loaded_save_files"));
    let tail: Vec<&str> = types.iter().rev().take(3).rev().copied().collect();
    assert_eq!(
        tail,
        vec![
            "loaded_save_files",
            "get_player_summaries",
            "get_guild_summaries"
        ]
    );
    let loaded = messages
        .iter()
        .find(|message| message["type"] == "loaded_save_files")
        .unwrap();
    assert_eq!(loaded["data"]["type"], "steam");
    assert_eq!(loaded["data"]["server_id"], record.id);
    assert_eq!(loaded["data"]["server_name"], record.name);
    assert!(loaded["data"]["has_gps"].is_boolean());
    assert!(env.session.save.is_some());
}
