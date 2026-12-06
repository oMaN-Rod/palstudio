use super::*;

use crate::services::mods::deploy;

#[tokio::test]
async fn a_native_start_over_an_unreadable_mod_settings_file_says_why() {
    let mut env = TestEnv::new().await;
    let install = env._scratch.path().join("gamma");
    std::fs::create_dir_all(install.join("Mods")).unwrap();
    std::fs::write(install.join("PalServer.exe"), b"not a real executable").unwrap();
    let ini = install.join("Mods").join("PalModSettings.ini");
    std::fs::write(&ini, [0xC3, 0x28, b'A']).unwrap();
    let mut new_server = docker_new_server("gamma");
    new_server.server_type = "native".to_string();
    new_server.install_path = install.to_string_lossy().into_owned();
    let record = ps_db::servers::create_server(&*env.app.driver, new_server)
        .await
        .unwrap();
    let services = env.services.clone();
    let library = LibraryPaths::new(env._scratch.path());
    let mut ctx = env.ctx();
    handle_start_server(
        &services,
        &library,
        ServerIdData {
            server_id: record.id,
        },
        &mut ctx,
    )
    .await
    .unwrap();
    let messages = env.drain();
    let reply = messages
        .iter()
        .find(|message| message["type"] == "server_status_update")
        .unwrap_or_else(|| panic!("{messages:?}"));
    assert_eq!(reply["data"]["success"], false);
    assert_eq!(reply["data"]["error"]["code"], "settings_unreadable");
    assert!(
        reply["data"]["error"]["message"]
            .as_str()
            .unwrap()
            .contains("PalModSettings.ini"),
        "{reply}"
    );
    assert!(messages.iter().all(|message| message["type"] != "error"));
    assert_eq!(std::fs::read(&ini).unwrap(), [0xC3, 0x28, b'A']);
}

#[tokio::test]
async fn starting_an_unknown_server_is_refused_under_server_status_update() {
    let mut env = TestEnv::new().await;
    let services = env.services.clone();
    let library = LibraryPaths::new(env._scratch.path());
    let mut ctx = env.ctx();
    handle_start_server(
        &services,
        &library,
        ServerIdData { server_id: 999 },
        &mut ctx,
    )
    .await
    .unwrap();
    let messages = env.drain();
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert_eq!(messages[0]["type"], "server_status_update");
    assert_eq!(
        messages[0]["data"],
        serde_json::json!({
            "server_id": 999,
            "status": null,
            "success": false,
            "error": { "code": "not_found", "message": "Server not found" }
        })
    );
}

#[tokio::test]
async fn a_start_that_cannot_read_the_server_is_refused_under_server_status_update() {
    let mut env = TestEnv::new().await;
    let record = ps_db::servers::create_server(&*env.app.driver, docker_new_server("alpha"))
        .await
        .unwrap();
    ps_db::DbDriver::execute(
        &*env.app.driver,
        "ALTER TABLE servers RENAME TO servers_unreadable",
        &[],
    )
    .await
    .unwrap();
    let services = env.services.clone();
    let library = LibraryPaths::new(env._scratch.path());
    let mut ctx = env.ctx();
    handle_start_server(
        &services,
        &library,
        ServerIdData {
            server_id: record.id,
        },
        &mut ctx,
    )
    .await
    .unwrap();
    let messages = env.drain();
    assert!(
        messages.iter().all(|message| message["type"] != "error"),
        "{messages:?}"
    );
    let reply = messages
        .iter()
        .find(|message| message["type"] == "server_status_update")
        .unwrap_or_else(|| panic!("{messages:?}"));
    assert_eq!(reply["data"]["server_id"], record.id);
    assert_eq!(reply["data"]["success"], false);
    assert_eq!(reply["data"]["error"]["code"], "db", "{reply}");
    assert!(reply["data"]["error"]["message"].is_string(), "{reply}");
}

#[tokio::test]
async fn start_docker_server_creates_a_missing_container_and_emits_status_update() {
    let mut env = TestEnv::new().await;
    let new_server = scratch_docker_server(&env, "alpha");
    let record = ps_db::servers::create_server(&*env.app.driver, new_server)
        .await
        .unwrap();

    let messages = start(&mut env, record.id).await;

    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0]["type"], "server_status_update");
    assert_eq!(messages[0]["data"]["server_id"], record.id);
    assert_eq!(messages[0]["data"]["success"], true);
    assert_eq!(messages[0]["data"]["status"]["running"], true);
    let calls = env.docker.calls.lock().unwrap().clone();
    assert_eq!(
        calls,
        vec![
            "ensure_image:omanrod/psp-palworld-server",
            "create_and_start:alpha",
            "start:alpha",
        ]
    );
    assert!(Path::new(&record.paks_path).is_dir());
}

#[tokio::test]
async fn a_failed_container_creation_on_start_replies_under_server_status_update() {
    let mut env = TestEnv::new().await;
    let new_server = scratch_docker_server(&env, "alpha");
    let record = ps_db::servers::create_server(&*env.app.driver, new_server)
        .await
        .unwrap();
    env.docker
        .fail_create
        .lock()
        .unwrap()
        .insert("alpha".to_string());

    let messages = start(&mut env, record.id).await;

    assert_eq!(messages.len(), 1, "{messages:?}");
    assert_eq!(messages[0]["type"], "server_status_update");
    let reply = &messages[0]["data"];
    assert_eq!(reply["server_id"], record.id);
    assert_eq!(reply["success"], false);
    assert_eq!(reply["error"]["code"], "container_create_failed", "{reply}");
    assert!(reply["error"]["message"].is_string(), "{reply}");
    assert!(!calls(&env).iter().any(|call| call.starts_with("start")));
}

#[tokio::test]
async fn a_failed_recreate_on_start_replies_under_server_status_update() {
    let mut env = TestEnv::new().await;
    let new_server = scratch_docker_server(&env, "alpha");
    let record = ps_db::servers::create_server(&*env.app.driver, new_server)
        .await
        .unwrap();
    env.docker.statuses.lock().unwrap().insert(
        "alpha".to_string(),
        serde_json::json!({
            "State": {"Status": "exited", "Running": false, "StartedAt": null},
            "HostConfig": {"Binds": pre_feature_binds()}
        }),
    );
    env.docker
        .fail_create
        .lock()
        .unwrap()
        .insert("alpha".to_string());

    let messages = start(&mut env, record.id).await;

    assert_eq!(messages.len(), 1, "{messages:?}");
    assert_eq!(messages[0]["type"], "server_status_update");
    let reply = &messages[0]["data"];
    assert_eq!(reply["success"], false);
    assert_eq!(reply["error"]["code"], "container_create_failed", "{reply}");
    assert_eq!(
        calls(&env),
        vec![
            "ensure_image:omanrod/psp-palworld-server",
            "stop:alpha",
            "remove_container:alpha",
        ]
    );
}

#[tokio::test]
async fn start_is_refused_while_an_apply_holds_the_servers_target() {
    let mut env = TestEnv::new().await;
    let new_server = scratch_docker_server(&env, "alpha");
    let record = ps_db::servers::create_server(&*env.app.driver, new_server)
        .await
        .unwrap();
    let target_id =
        crate::mod_target_service::ensure_for(&*env.app.driver, &record, &env.services.app_root)
            .await
            .unwrap()
            .unwrap();
    let target = ps_db::mod_targets::get(&*env.app.driver, &target_id)
        .await
        .unwrap()
        .unwrap();
    let guard = deploy::try_lock_target(&LibraryPaths::new(env._scratch.path()), &target)
        .expect("no apply is running");

    let messages = start(&mut env, record.id).await;

    assert_eq!(messages.len(), 1, "{messages:?}");
    assert_eq!(messages[0]["type"], "server_status_update");
    let reply = &messages[0]["data"];
    assert_eq!(reply["server_id"], record.id);
    assert_eq!(reply["success"], false);
    assert_eq!(reply["error"]["code"], "apply_in_progress", "{reply}");
    assert_eq!(reply["error"]["target_id"], target_id.as_str());
    assert!(calls(&env).is_empty(), "{:?}", calls(&env));
    assert!(!Path::new(&record.paks_path).exists());

    drop(guard);
    let messages = start(&mut env, record.id).await;
    assert_eq!(data_of(&messages, "server_status_update")["success"], true);
}

#[tokio::test]
async fn start_recreates_a_container_whose_binds_lack_paks_mods() {
    let mut env = TestEnv::new().await;
    let new_server = scratch_docker_server(&env, "alpha");
    let record = ps_db::servers::create_server(&*env.app.driver, new_server)
        .await
        .unwrap();
    env.docker.statuses.lock().unwrap().insert(
        "alpha".to_string(),
        serde_json::json!({
            "State": {"Status": "exited", "Running": false, "StartedAt": null},
            "HostConfig": {"Binds": pre_feature_binds()}
        }),
    );

    let messages = start(&mut env, record.id).await;

    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0]["type"], "server_status_update");
    assert_eq!(messages[0]["data"]["success"], true);
    assert_eq!(messages[0]["data"]["status"]["running"], true);
    let calls = env.docker.calls.lock().unwrap().clone();
    assert_eq!(
        calls,
        vec![
            "ensure_image:omanrod/psp-palworld-server",
            "stop:alpha",
            "remove_container:alpha",
            "create_and_start:alpha",
            "start:alpha",
        ]
    );
    let status = env.docker.statuses.lock().unwrap()["alpha"].clone();
    assert!(crate::services::docker::mounts_paks_mods(&status));
    assert!(Path::new(&record.paks_path).is_dir());
}

#[tokio::test]
async fn start_does_not_recreate_a_container_that_mounts_paks_mods() {
    let mut env = TestEnv::new().await;
    let new_server = scratch_docker_server(&env, "alpha");
    let record = ps_db::servers::create_server(&*env.app.driver, new_server)
        .await
        .unwrap();
    let mut binds = pre_feature_binds();
    binds
        .as_array_mut()
        .unwrap()
        .push(r"\srv\alpha\paks:/palworld/Pal/Content/Paks/~mods/:rw".into());
    env.docker.statuses.lock().unwrap().insert(
        "alpha".to_string(),
        serde_json::json!({
            "State": {"Status": "exited", "Running": false, "StartedAt": null},
            "HostConfig": {"Binds": binds}
        }),
    );

    let messages = start(&mut env, record.id).await;

    assert_eq!(messages[0]["data"]["success"], true);
    let calls = env.docker.calls.lock().unwrap().clone();
    assert_eq!(calls, vec!["start:alpha"]);
    assert!(Path::new(&record.paks_path).is_dir());
}

#[tokio::test]
async fn start_does_not_create_a_missing_container_while_a_relocation_is_pending() {
    let mut env = TestEnv::new().await;
    let new_server = scratch_docker_server(&env, "alpha");
    let record = ps_db::servers::create_server(&*env.app.driver, new_server)
        .await
        .unwrap();
    crate::mod_target_service::ensure_for(&*env.app.driver, &record, &env.services.app_root)
        .await
        .unwrap();
    set_pending_relocation(&env, record.id).await;
    env.docker
        .fail_inspect
        .lock()
        .unwrap()
        .insert("alpha".to_string());

    let messages = start(&mut env, record.id).await;

    let reply = data_of(&messages, "server_status_update");
    assert_eq!(reply["success"], false);
    assert_eq!(reply["error"]["code"], "relocation_pending");
    assert_eq!(reply["error"]["apply"]["error"]["code"], "target_locked");
    let calls = env.docker.calls.lock().unwrap().clone();
    assert!(!calls
        .iter()
        .any(|call| call.starts_with("create_and_start:")));
}

#[tokio::test]
async fn two_concurrent_starts_recreate_a_pre_feature_container_once() {
    let env = TestEnv::new().await;
    let new_server = scratch_docker_server(&env, "alpha");
    let record = ps_db::servers::create_server(&*env.app.driver, new_server)
        .await
        .unwrap();
    env.docker.statuses.lock().unwrap().insert(
        "alpha".to_string(),
        serde_json::json!({
            "State": {"Status": "exited", "Running": false, "StartedAt": null},
            "HostConfig": {"Binds": pre_feature_binds()}
        }),
    );
    *env.docker.ensure_image_rendezvous.lock().unwrap() =
        Some(std::sync::Arc::new(tokio::sync::Barrier::new(2)));
    let services = env.services.clone();
    let library = LibraryPaths::new(env._scratch.path());
    let mut first_session = ps_core::session::Session::new();
    let mut second_session = ps_core::session::Session::new();
    let mut first_blueprints = crate::blueprint_registry::BlueprintRegistry::default();
    let mut second_blueprints = crate::blueprint_registry::BlueprintRegistry::default();
    let mut first = crate::dispatcher::HandlerCtx {
        session: &mut first_session,
        app: &env.app,
        emitter: &env.emitter,
        blueprints: &mut first_blueprints,
        is_loopback: false,
        write_allowed: true,
        mod_verification_subscribed: None,
        attachment: None,
    };
    let mut second = crate::dispatcher::HandlerCtx {
        session: &mut second_session,
        app: &env.app,
        emitter: &env.emitter,
        blueprints: &mut second_blueprints,
        is_loopback: false,
        write_allowed: true,
        mod_verification_subscribed: None,
        attachment: None,
    };

    let (first_result, second_result) = tokio::join!(
        handle_start_server(
            &services,
            &library,
            ServerIdData {
                server_id: record.id
            },
            &mut first
        ),
        handle_start_server(
            &services,
            &library,
            ServerIdData {
                server_id: record.id
            },
            &mut second
        ),
    );
    first_result.unwrap();
    second_result.unwrap();

    let calls = calls(&env);
    for prefix in ["stop:", "remove_container:", "create_and_start:"] {
        assert_eq!(
            calls.iter().filter(|call| call.starts_with(prefix)).count(),
            1,
            "{prefix} in {calls:?}"
        );
    }
}
