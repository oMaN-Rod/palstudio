use super::*;

use crate::servers_handlers::relocation::{
    pending_relocation_was_running, relocation_changes, relocation_updates, same_host_path,
};
use crate::services::docker;

#[test]
fn a_native_install_move_carries_only_the_mod_columns_under_it() {
    let old_install = Path::new("/srv/old-install");
    let new_install = Path::new("/srv/new-install");
    let under = |base: &Path, rel: &str| base.join(rel).to_string_lossy().into_owned();
    let mut record = docker::test_support::docker_record();
    record.server_type = "native".to_string();
    record.install_path = old_install.to_string_lossy().into_owned();
    record.mods_path = under(old_install, "Pal/Binaries/Win64/Mods");
    record.logicmods_path = under(old_install, "Pal/Content/Paks/LogicMods");
    record.paks_path = under(old_install, "Pal/Content/Paks/~mods");
    record.nativemods_path = "/elsewhere/nativemods".to_string();
    let mut updates = serde_json::Map::new();
    updates.insert(
        "install_path".to_string(),
        serde_json::json!(new_install.to_string_lossy()),
    );

    let committed = relocation_updates(&record, &updates, false);

    for (column, rel) in [
        ("mods_path", "Pal/Binaries/Win64/Mods"),
        ("logicmods_path", "Pal/Content/Paks/LogicMods"),
        ("paks_path", "Pal/Content/Paks/~mods"),
    ] {
        let moved = committed[column].as_str().unwrap_or_default();
        assert!(
            same_host_path(moved, &under(new_install, rel)),
            "{column}: {moved}"
        );
    }
    assert!(committed.get("nativemods_path").is_none(), "{committed:?}");
    let flag: serde_json::Value =
        serde_json::from_str(committed["pending_relocation"].as_str().unwrap()).unwrap();
    assert!(same_host_path(
        flag["to"]["nativemods_path"].as_str().unwrap(),
        "/elsewhere/nativemods"
    ));
    assert!(same_host_path(
        flag["to"]["mods_path"].as_str().unwrap(),
        &under(new_install, "Pal/Binaries/Win64/Mods")
    ));
}

#[test]
fn a_mod_column_only_sharing_a_prefix_with_the_install_is_not_carried() {
    let mut record = docker::test_support::docker_record();
    record.server_type = "native".to_string();
    record.install_path = "/srv/old".to_string();
    record.mods_path = "/srv/old-mods/Mods".to_string();
    record.logicmods_path = "/srv/old/../escape/LogicMods".to_string();
    let mut updates = serde_json::Map::new();
    updates.insert("install_path".to_string(), serde_json::json!("/srv/new"));

    let committed = relocation_updates(&record, &updates, false);

    assert!(committed.get("mods_path").is_none(), "{committed:?}");
    assert!(committed.get("logicmods_path").is_none(), "{committed:?}");
}

#[tokio::test]
async fn changing_a_docker_mods_path_moves_managed_files_and_recreates_without_starting_a_stopped_server(
) {
    let mut env = TestEnv::new().await;
    let (record, deployed) = server_with_an_edited_mod(&mut env).await;
    let moved = moved_mods_dir(&env);

    let messages = update_mods_path(&mut env, record.id, &moved).await;

    let reply = data_of(&messages, "update_server");
    assert!(reply.get("error").is_none(), "{reply}");
    assert_eq!(reply["relocation_pending"], false);
    assert_eq!(reply["apply"]["mid_apply"], false);
    assert!(reply["apply"].get("error").is_none(), "{reply}");
    assert_eq!(
        calls(&env),
        vec![
            "stop:alpha",
            "remove_container:alpha",
            "ensure_image:omanrod/psp-palworld-server",
            "create:alpha",
        ]
    );
    assert_eq!(
        std::fs::read(moved.join("CoolMod").join("config.lua")).unwrap(),
        b"the user's settings"
    );
    assert!(!deployed.exists(), "{deployed:?}");
    let stored = stored(&env, record.id).await;
    assert_eq!(stored.pending_relocation, None);
    assert_eq!(Path::new(&stored.mods_path), moved.as_path());
    let inspect = env.docker.statuses.lock().unwrap()["alpha"].clone();
    assert_eq!(inspect["State"]["Running"], false);
    assert_eq!(
        inspect["HostConfig"]["Binds"],
        serde_json::json!(docker::build_binds(&stored))
    );
}

#[tokio::test]
async fn a_running_docker_server_is_started_again_after_relocation() {
    let mut env = TestEnv::new().await;
    let (record, _deployed) = server_with_an_edited_mod(&mut env).await;
    env.docker
        .statuses
        .lock()
        .unwrap()
        .get_mut("alpha")
        .unwrap()["State"] =
        serde_json::json!({"Status": "running", "Running": true, "StartedAt": "x"});
    let moved = moved_mods_dir(&env);

    let messages = update_mods_path(&mut env, record.id, &moved).await;

    let reply = data_of(&messages, "update_server");
    assert!(reply.get("error").is_none(), "{reply}");
    assert_eq!(reply["relocation_pending"], false);
    assert_eq!(reply["status"]["running"], true);
    assert_eq!(
        calls(&env),
        vec![
            "stop:alpha",
            "remove_container:alpha",
            "ensure_image:omanrod/psp-palworld-server",
            "create:alpha",
            "start:alpha",
        ]
    );
    assert_eq!(
        std::fs::read(moved.join("CoolMod").join("config.lua")).unwrap(),
        b"the user's settings"
    );
    assert_eq!(stored(&env, record.id).await.pending_relocation, None);
}

#[tokio::test]
async fn a_failed_relocation_keeps_the_flag_and_creates_no_container() {
    let mut env = TestEnv::new().await;
    let (record, deployed, blocker, messages) = a_blocked_relocation(&mut env).await;

    let reply = data_of(&messages, "update_server");
    assert!(reply.get("error").is_none(), "{reply}");
    assert_eq!(reply["relocation_pending"], true);
    assert_eq!(
        reply["apply"]["error"]["code"], "unmanaged_occupant",
        "{reply}"
    );
    assert!(
        !calls(&env).iter().any(|call| call.starts_with("create")),
        "{:?}",
        calls(&env)
    );
    let stored = stored(&env, record.id).await;
    assert_eq!(
        Path::new(&stored.mods_path),
        moved_mods_dir(&env).as_path(),
        "the path change committed with the flag"
    );
    let flag: serde_json::Value =
        serde_json::from_str(stored.pending_relocation.as_deref().expect("flag kept")).unwrap();
    assert_eq!(flag["was_running"], false);
    assert_eq!(
        Path::new(flag["from"]["mods_path"].as_str().unwrap()),
        Path::new(&record.mods_path)
    );
    assert_eq!(std::fs::read(&deployed).unwrap(), b"the user's settings");
    assert_eq!(std::fs::read(&blocker).unwrap(), b"someone else's");
}

#[tokio::test]
async fn starting_a_server_with_a_pending_relocation_finishes_it_first() {
    let mut env = TestEnv::new().await;
    let (record, _deployed, blocker, _) = a_blocked_relocation(&mut env).await;
    std::fs::remove_file(&blocker).unwrap();
    env.docker.calls.lock().unwrap().clear();

    let messages = start(&mut env, record.id).await;

    let reply = data_of(&messages, "server_status_update");
    assert!(reply.get("error").is_none(), "{reply}");
    assert_eq!(reply["success"], true);
    assert_eq!(stored(&env, record.id).await.pending_relocation, None);
    assert_eq!(
        calls(&env),
        vec![
            "ensure_image:omanrod/psp-palworld-server",
            "create:alpha",
            "start:alpha",
        ]
    );
    assert_eq!(
        std::fs::read(moved_mods_dir(&env).join("CoolMod").join("config.lua")).unwrap(),
        b"the user's settings"
    );
}

#[tokio::test]
async fn starting_while_the_relocation_still_cannot_finish_is_refused_with_a_code() {
    let mut env = TestEnv::new().await;
    let (record, _deployed, _blocker, _) = a_blocked_relocation(&mut env).await;
    env.docker.calls.lock().unwrap().clear();

    let messages = start(&mut env, record.id).await;

    assert!(messages.iter().all(|message| message["type"] != "error"));
    let reply = data_of(&messages, "server_status_update");
    assert_eq!(reply["server_id"], record.id);
    assert_eq!(reply["success"], false);
    assert_eq!(reply["error"]["code"], "relocation_pending");
    assert_eq!(
        reply["error"]["apply"]["error"]["code"],
        "unmanaged_occupant"
    );
    assert!(
        !calls(&env)
            .iter()
            .any(|call| call.starts_with("create") || call.starts_with("start")),
        "{:?}",
        calls(&env)
    );
    assert!(stored(&env, record.id).await.pending_relocation.is_some());
}

#[tokio::test]
async fn listing_retries_a_pending_relocation_and_lists_the_server_either_way() {
    let mut env = TestEnv::new().await;
    let (record, _deployed, blocker, _) = a_blocked_relocation(&mut env).await;
    env.docker.calls.lock().unwrap().clear();

    let messages = list(&mut env).await;
    assert_eq!(
        messages.len(),
        1,
        "a polled attempt reports no progress: {messages:?}"
    );
    let servers = data_of(&messages, "list_servers")["servers"]
        .as_array()
        .unwrap();
    assert_eq!(servers.len(), 1);
    assert!(stored(&env, record.id).await.pending_relocation.is_some());

    std::fs::remove_file(&blocker).unwrap();
    list(&mut env).await;
    assert!(
        stored(&env, record.id).await.pending_relocation.is_some(),
        "a poll inside the retry interval does not attempt again"
    );
    assert!(calls(&env).is_empty(), "{:?}", calls(&env));

    env.advance_clock(crate::services::RelocationRetries::INTERVAL);
    let messages = list(&mut env).await;
    let servers = data_of(&messages, "list_servers")["servers"]
        .as_array()
        .unwrap();
    assert_eq!(servers.len(), 1);
    assert_eq!(stored(&env, record.id).await.pending_relocation, None);
    assert_eq!(
        calls(&env),
        vec!["ensure_image:omanrod/psp-palworld-server", "create:alpha"],
        "a stopped server is recreated but not started"
    );
}

#[tokio::test]
async fn changing_only_the_server_name_still_takes_the_existing_recreate_path() {
    let mut env = TestEnv::new().await;
    let new_server = relocatable_docker_server(&env, "alpha");
    let record = ps_db::servers::create_server(&*env.app.driver, new_server)
        .await
        .unwrap();
    let mut updates = serde_json::Map::new();
    updates.insert("server_name".to_string(), serde_json::json!("Renamed"));

    let messages = update(&mut env, record.id, updates).await;

    let reply = data_of(&messages, "update_server");
    assert!(reply.get("relocation_pending").is_none(), "{reply}");
    assert_eq!(
        calls(&env),
        vec![
            "stop:alpha",
            "remove_container:alpha",
            "ensure_image:omanrod/psp-palworld-server",
            "create_and_start:alpha",
        ]
    );
    assert_eq!(stored(&env, record.id).await.pending_relocation, None);
}

#[tokio::test]
async fn a_mods_path_spelled_differently_is_not_a_relocation() {
    let mut env = TestEnv::new().await;
    let new_server = relocatable_docker_server(&env, "alpha");
    let record = ps_db::servers::create_server(&*env.app.driver, new_server)
        .await
        .unwrap();
    let respelled = if cfg!(windows) {
        record.mods_path.replace('\\', "/")
    } else {
        format!("{}/", record.mods_path)
    };
    assert_ne!(respelled, record.mods_path);
    let mut updates = serde_json::Map::new();
    updates.insert("mods_path".to_string(), serde_json::json!(respelled));

    let messages = update(&mut env, record.id, updates).await;

    let reply = data_of(&messages, "update_server");
    assert!(reply.get("relocation_pending").is_none(), "{reply}");
    assert!(calls(&env).is_empty(), "{:?}", calls(&env));
    assert_eq!(stored(&env, record.id).await.pending_relocation, None);
}

#[test]
fn the_paths_and_the_flag_are_committed_in_one_update() {
    let record = docker::test_support::docker_record();
    let mut updates = serde_json::Map::new();
    updates.insert(
        "mods_path".to_string(),
        serde_json::json!("/srv/moved/mods"),
    );
    updates.insert("server_name".to_string(), serde_json::json!("Renamed"));
    assert!(relocation_changes(&record, &updates));

    let committed = relocation_updates(&record, &updates, true);

    assert_eq!(committed["mods_path"], "/srv/moved/mods");
    assert_eq!(committed["server_name"], "Renamed");
    let flag_text = committed["pending_relocation"].as_str().unwrap();
    assert!(pending_relocation_was_running(record.id, flag_text));
    let flag: serde_json::Value = serde_json::from_str(flag_text).unwrap();
    assert_eq!(flag["op"], "relocate");
    assert_eq!(flag["from"]["mods_path"], "/srv/alpha/mods");
    assert_eq!(flag["to"]["mods_path"], "/srv/moved/mods");
    assert_eq!(flag["to"]["logicmods_path"], "/srv/alpha/logicmods");
    assert!(flag["to"].get("install_path").is_none());
}

#[tokio::test]
async fn a_client_cannot_write_the_relocation_flag() {
    let mut env = TestEnv::new().await;
    let record = ps_db::servers::create_server(&*env.app.driver, docker_new_server("alpha"))
        .await
        .unwrap();
    let mut updates = serde_json::Map::new();
    updates.insert(
        "pending_relocation".to_string(),
        serde_json::json!(r#"{"op":"relocate","was_running":true}"#),
    );

    update(&mut env, record.id, updates).await;

    assert_eq!(stored(&env, record.id).await.pending_relocation, None);
}

#[tokio::test]
async fn a_settings_save_during_a_pending_relocation_creates_no_container() {
    let mut env = TestEnv::new().await;
    let (record, _deployed, _blocker, _) = a_blocked_relocation(&mut env).await;
    env.docker.calls.lock().unwrap().clear();
    let mut updates = serde_json::Map::new();
    updates.insert(
        "env_vars".to_string(),
        serde_json::json!({"EXP_RATE": "3.0"}),
    );
    updates.insert("server_name".to_string(), serde_json::json!("Renamed"));

    let messages = update(&mut env, record.id, updates).await;

    let reply = data_of(&messages, "update_server");
    assert!(reply.get("error").is_none(), "{reply}");
    assert_eq!(reply["relocation_pending"], true);
    let calls = calls(&env);
    assert!(
        !calls
            .iter()
            .any(|call| call.starts_with("create") || call.starts_with("start")),
        "{calls:?}"
    );
    let stored = stored(&env, record.id).await;
    assert_eq!(stored.server_name, "Renamed");
    assert_eq!(stored.env_vars["EXP_RATE"], "3.0");
    assert!(stored.pending_relocation.is_some());
}

#[tokio::test]
async fn a_relocation_is_refused_whole_when_the_running_state_cannot_be_read() {
    let mut env = TestEnv::new().await;
    let (record, deployed) = server_with_an_edited_mod(&mut env).await;
    env.docker
        .fail_inspect
        .lock()
        .unwrap()
        .insert("alpha".to_string());
    let mut updates = serde_json::Map::new();
    updates.insert(
        "mods_path".to_string(),
        serde_json::json!(moved_mods_dir(&env).to_string_lossy()),
    );
    updates.insert("server_name".to_string(), serde_json::json!("Renamed"));

    let messages = update(&mut env, record.id, updates).await;

    let reply = data_of(&messages, "update_server");
    assert_eq!(reply["server_id"], record.id);
    assert_eq!(reply["error"]["code"], "server_state_unknown");
    assert!(calls(&env).is_empty(), "{:?}", calls(&env));
    let stored = stored(&env, record.id).await;
    assert_eq!(stored.pending_relocation, None);
    assert_eq!(Path::new(&stored.mods_path), Path::new(&record.mods_path));
    assert_eq!(stored.server_name, record.server_name);
    assert_eq!(std::fs::read(&deployed).unwrap(), b"the user's settings");
}
