use super::*;

use crate::servers_handlers::relocation::{pending_relocation_was_running, relocation_updates};
use crate::services::mods::deploy;

#[tokio::test]
async fn a_failed_container_creation_after_a_clean_close_keeps_the_flag_and_its_restart() {
    let mut env = TestEnv::new().await;
    let (record, _deployed) = server_with_an_edited_mod(&mut env).await;
    set_running(&env, "alpha");
    env.docker
        .fail_create
        .lock()
        .unwrap()
        .insert("alpha".to_string());
    let moved = moved_mods_dir(&env);

    let messages = update_mods_path(&mut env, record.id, &moved).await;

    let reply = data_of(&messages, "update_server");
    assert_eq!(reply["error"]["code"], "container_create_failed", "{reply}");
    assert_eq!(reply["relocation_pending"], true);
    assert!(reply["apply"].get("error").is_none(), "{reply}");
    assert_eq!(
        std::fs::read(moved.join("CoolMod").join("config.lua")).unwrap(),
        b"the user's settings"
    );
    let flag = stored(&env, record.id)
        .await
        .pending_relocation
        .expect("the flag is written back");
    assert!(pending_relocation_was_running(record.id, &flag));

    list(&mut env).await;
    assert!(
        stored(&env, record.id).await.pending_relocation.is_some(),
        "a listing that meets the same failure keeps the flag"
    );

    env.docker.calls.lock().unwrap().clear();
    let messages = start(&mut env, record.id).await;
    let reply = data_of(&messages, "server_status_update");
    assert_eq!(reply["success"], false);
    assert_eq!(reply["error"]["code"], "container_create_failed", "{reply}");
    assert!(
        !calls(&env).iter().any(|call| call.starts_with("start")),
        "{:?}",
        calls(&env)
    );

    env.docker.fail_create.lock().unwrap().clear();
    env.docker.calls.lock().unwrap().clear();
    let messages = start(&mut env, record.id).await;
    let reply = data_of(&messages, "server_status_update");
    assert_eq!(reply["success"], true, "{reply}");
    assert_eq!(stored(&env, record.id).await.pending_relocation, None);
    assert_eq!(
        calls(&env),
        vec![
            "ensure_image:omanrod/psp-palworld-server",
            "create:alpha",
            "start:alpha",
        ]
    );
}

#[tokio::test]
async fn stopping_a_server_with_a_pending_relocation_keeps_recovery_from_starting_it() {
    let mut env = TestEnv::new().await;
    let (record, _deployed) = server_with_an_edited_mod(&mut env).await;
    set_running(&env, "alpha");
    let moved = moved_mods_dir(&env);
    let blocker = write_blocker(&moved);
    update_mods_path(&mut env, record.id, &moved).await;
    let flag = stored(&env, record.id).await.pending_relocation.unwrap();
    assert!(pending_relocation_was_running(record.id, &flag));

    let services = env.services.clone();
    let mut ctx = env.ctx();
    handle_stop_server(
        &services,
        ServerIdData {
            server_id: record.id,
        },
        &mut ctx,
    )
    .await
    .unwrap();
    env.drain();

    let flag = stored(&env, record.id)
        .await
        .pending_relocation
        .expect("stopping leaves the relocation pending");
    assert!(!pending_relocation_was_running(record.id, &flag));
    let flag: serde_json::Value = serde_json::from_str(&flag).unwrap();
    assert!(flag["to"]["mods_path"].is_string(), "{flag}");

    std::fs::remove_file(&blocker).unwrap();
    env.docker.calls.lock().unwrap().clear();
    list(&mut env).await;
    assert_eq!(stored(&env, record.id).await.pending_relocation, None);
    let calls = calls(&env);
    assert!(calls.contains(&"create:alpha".to_string()), "{calls:?}");
    assert!(
        !calls.iter().any(|call| call.starts_with("start")),
        "{calls:?}"
    );
}

#[tokio::test]
async fn a_client_cannot_clear_a_pending_relocation_flag() {
    let mut env = TestEnv::new().await;
    let (record, _deployed, _blocker, _) = a_blocked_relocation(&mut env).await;
    let mut updates = serde_json::Map::new();
    updates.insert("pending_relocation".to_string(), serde_json::Value::Null);

    update(&mut env, record.id, updates).await;

    assert!(stored(&env, record.id).await.pending_relocation.is_some());
}

#[tokio::test]
async fn a_crash_between_the_path_commit_and_the_overrides_rewrite_still_moves_the_files() {
    let mut env = TestEnv::new().await;
    let (record, deployed) = server_with_an_edited_mod(&mut env).await;
    let moved = moved_mods_dir(&env);
    env.docker.statuses.lock().unwrap().remove("alpha");
    let mut updates = serde_json::Map::new();
    updates.insert(
        "mods_path".to_string(),
        serde_json::json!(moved.to_string_lossy()),
    );
    ps_db::servers::update_server(
        &*env.app.driver,
        record.id,
        &relocation_updates(&record, &updates, false),
    )
    .await
    .unwrap()
    .unwrap();
    let target = ps_db::mod_targets::for_server(&*env.app.driver, record.id)
        .await
        .unwrap()
        .unwrap();
    let overrides: serde_json::Value = serde_json::from_str(&target.layout_overrides).unwrap();
    assert_eq!(
        Path::new(overrides["ue4ss_mods_dir"].as_str().unwrap()),
        Path::new(&record.mods_path),
        "the overrides were never rewritten"
    );

    let messages = start(&mut env, record.id).await;

    let reply = data_of(&messages, "server_status_update");
    assert_eq!(reply["success"], true, "{reply}");
    assert_eq!(
        std::fs::read(moved.join("CoolMod").join("config.lua")).unwrap(),
        b"the user's settings"
    );
    assert!(!deployed.exists(), "{deployed:?}");
    assert_eq!(stored(&env, record.id).await.pending_relocation, None);
}

#[tokio::test]
async fn a_relocation_requested_over_a_pending_one_keeps_the_first_ones_restart() {
    let mut env = TestEnv::new().await;
    let (record, deployed) = server_with_an_edited_mod(&mut env).await;
    set_running(&env, "alpha");
    let first = moved_mods_dir(&env);
    let blocker = write_blocker(&first);
    update_mods_path(&mut env, record.id, &first).await;
    assert!(stored(&env, record.id).await.pending_relocation.is_some());
    env.docker.calls.lock().unwrap().clear();
    let second = env._scratch.path().join("alpha").join("mods-second");

    let messages = update_mods_path(&mut env, record.id, &second).await;

    let reply = data_of(&messages, "update_server");
    assert!(reply.get("error").is_none(), "{reply}");
    assert_eq!(reply["relocation_pending"], false);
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
        std::fs::read(second.join("CoolMod").join("config.lua")).unwrap(),
        b"the user's settings"
    );
    assert!(!deployed.exists(), "{deployed:?}");
    assert_eq!(std::fs::read(&blocker).unwrap(), b"someone else's");
    assert_eq!(stored(&env, record.id).await.pending_relocation, None);
}

#[tokio::test]
async fn an_unreadable_flag_is_finished_as_a_relocation_to_the_current_paths() {
    let mut env = TestEnv::new().await;
    let (record, deployed) = server_with_an_edited_mod(&mut env).await;
    env.docker.statuses.lock().unwrap().remove("alpha");
    let mut updates = serde_json::Map::new();
    updates.insert(
        "pending_relocation".to_string(),
        serde_json::json!("not json"),
    );
    ps_db::servers::update_server(&*env.app.driver, record.id, &updates)
        .await
        .unwrap()
        .unwrap();

    let messages = start(&mut env, record.id).await;

    let reply = data_of(&messages, "server_status_update");
    assert_eq!(reply["success"], true, "{reply}");
    assert_eq!(stored(&env, record.id).await.pending_relocation, None);
    assert_eq!(std::fs::read(&deployed).unwrap(), b"the user's settings");
    assert_eq!(
        calls(&env),
        vec![
            "ensure_image:omanrod/psp-palworld-server",
            "create:alpha",
            "start:alpha",
        ]
    );
}

#[tokio::test]
async fn a_relocation_meeting_an_apply_in_progress_stays_pending() {
    let mut env = TestEnv::new().await;
    let (record, _deployed, blocker, _) = a_blocked_relocation(&mut env).await;
    std::fs::remove_file(&blocker).unwrap();
    env.docker.calls.lock().unwrap().clear();
    let target = ps_db::mod_targets::for_server(&*env.app.driver, record.id)
        .await
        .unwrap()
        .unwrap();
    let held = deploy::try_lock_target(&LibraryPaths::new(env._scratch.path()), &target)
        .expect("nothing else holds the target");

    let messages = list(&mut env).await;
    assert_eq!(
        messages.len(),
        1,
        "the listing skips silently: {messages:?}"
    );
    assert!(stored(&env, record.id).await.pending_relocation.is_some());

    let messages = start(&mut env, record.id).await;
    let reply = data_of(&messages, "server_status_update");
    assert_eq!(reply["success"], false);
    assert_eq!(reply["error"]["code"], "relocation_pending");
    assert_eq!(
        reply["error"]["apply"]["error"]["code"], "apply_in_progress",
        "{reply}"
    );
    assert!(stored(&env, record.id).await.pending_relocation.is_some());
    assert!(
        !calls(&env)
            .iter()
            .any(|call| call.starts_with("create") || call.starts_with("start")),
        "{:?}",
        calls(&env)
    );

    drop(held);
    let messages = start(&mut env, record.id).await;
    assert_eq!(data_of(&messages, "server_status_update")["success"], true);
    assert_eq!(stored(&env, record.id).await.pending_relocation, None);
}

#[tokio::test]
async fn a_listing_that_meets_a_held_apply_lock_retries_on_the_next_poll() {
    let mut env = TestEnv::new().await;
    let (record, _deployed, blocker, _) = a_blocked_relocation(&mut env).await;
    std::fs::remove_file(&blocker).unwrap();
    env.docker.calls.lock().unwrap().clear();
    let target = ps_db::mod_targets::for_server(&*env.app.driver, record.id)
        .await
        .unwrap()
        .unwrap();
    let held = deploy::try_lock_target(&LibraryPaths::new(env._scratch.path()), &target)
        .expect("nothing else holds the target");

    list(&mut env).await;
    assert!(stored(&env, record.id).await.pending_relocation.is_some());
    assert!(calls(&env).is_empty(), "{:?}", calls(&env));

    drop(held);
    list(&mut env).await;
    assert_eq!(
        stored(&env, record.id).await.pending_relocation,
        None,
        "the skipped poll stamped no retry time, so the next one finishes it"
    );
    assert!(
        calls(&env).contains(&"create:alpha".to_string()),
        "{:?}",
        calls(&env)
    );
}

#[tokio::test]
async fn a_relocations_restart_runs_under_the_servers_apply_lock() {
    let mut env = TestEnv::new().await;
    let (record, _deployed) = server_with_an_edited_mod(&mut env).await;
    env.docker
        .statuses
        .lock()
        .unwrap()
        .get_mut("alpha")
        .unwrap()["State"] =
        serde_json::json!({"Status": "running", "Running": true, "StartedAt": "x"});
    let target = ps_db::mod_targets::for_server(&*env.app.driver, record.id)
        .await
        .unwrap()
        .unwrap();
    let library = LibraryPaths::new(env._scratch.path());
    let observed = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let (seen, probe_library, probe_target) = (observed.clone(), library.clone(), target.clone());
    *env.docker.on_create_or_start.lock().unwrap() = Some(Box::new(move |call| {
        let free = deploy::try_lock_target(&probe_library, &probe_target).is_some();
        seen.lock().unwrap().push((call.to_string(), free));
    }));
    let moved = moved_mods_dir(&env);

    let messages = update_mods_path(&mut env, record.id, &moved).await;

    let reply = data_of(&messages, "update_server");
    assert!(reply.get("error").is_none(), "{reply}");
    assert_eq!(reply["relocation_pending"], false);
    assert_eq!(
        *observed.lock().unwrap(),
        vec![
            ("create:alpha".to_string(), false),
            ("start:alpha".to_string(), false)
        ],
        "the target's apply lock was free while the relocation restarted the server"
    );
    assert!(deploy::try_lock_target(&library, &target).is_some());
}

#[tokio::test]
async fn a_docker_settings_update_meeting_a_held_apply_lock_leaves_the_container_alone() {
    let mut env = TestEnv::new().await;
    let (record, _deployed) = server_with_an_edited_mod(&mut env).await;
    let target = ps_db::mod_targets::for_server(&*env.app.driver, record.id)
        .await
        .unwrap()
        .unwrap();
    let held = deploy::try_lock_target(&LibraryPaths::new(env._scratch.path()), &target)
        .expect("nothing else holds the target");
    let before = calls(&env).len();
    let mut updates = serde_json::Map::new();
    updates.insert("game_port".to_string(), serde_json::json!(8212));

    let messages = update(&mut env, record.id, updates).await;

    let reply = data_of(&messages, "update_server");
    assert_eq!(reply["error"]["code"], "apply_in_progress", "{reply}");
    assert!(calls(&env)[before..].is_empty(), "{:?}", calls(&env));
    drop(held);
}

#[tokio::test]
async fn a_relocation_update_meeting_a_held_apply_lock_stays_pending() {
    let mut env = TestEnv::new().await;
    let (record, deployed) = server_with_an_edited_mod(&mut env).await;
    let target = ps_db::mod_targets::for_server(&*env.app.driver, record.id)
        .await
        .unwrap()
        .unwrap();
    let held = deploy::try_lock_target(&LibraryPaths::new(env._scratch.path()), &target)
        .expect("nothing else holds the target");
    let moved = moved_mods_dir(&env);

    let messages = update_mods_path(&mut env, record.id, &moved).await;

    let reply = data_of(&messages, "update_server");
    assert!(reply.get("error").is_none(), "{reply}");
    assert_eq!(reply["relocation_pending"], true);
    assert_eq!(
        reply["apply"]["error"]["code"], "apply_in_progress",
        "{reply}"
    );
    assert!(
        !calls(&env)
            .iter()
            .any(|call| call.starts_with("create") || call.starts_with("start")),
        "{:?}",
        calls(&env)
    );
    assert!(stored(&env, record.id).await.pending_relocation.is_some());
    assert_eq!(std::fs::read(&deployed).unwrap(), b"the user's settings");
    drop(held);
}

#[tokio::test]
async fn moving_a_native_install_moves_its_managed_mods_with_it() {
    let mut env = TestEnv::new().await;
    let db = env.app.driver.clone();
    let old_install = env._scratch.path().join("gamma-a");
    let new_install = env._scratch.path().join("gamma-b");
    let columns = [
        "Pal/Binaries/Win64/Mods",
        "Pal/Content/Paks/LogicMods",
        "Pal/Binaries/Win64/NativeMods",
        "Pal/Content/Paks/~mods",
    ];
    let under = |rel: &str| old_install.join(rel).to_string_lossy().into_owned();
    let mut new_server = docker_new_server("gamma");
    new_server.server_type = "native".to_string();
    new_server.install_path = old_install.to_string_lossy().into_owned();
    new_server.mods_path = under(columns[0]);
    new_server.logicmods_path = under(columns[1]);
    new_server.nativemods_path = under(columns[2]);
    new_server.paks_path = under(columns[3]);
    let record = ps_db::servers::create_server(&*db, new_server)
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
    let old_file = Path::new(&record.mods_path)
        .join("CoolMod")
        .join("config.lua");
    assert!(old_file.is_file(), "{old_file:?}");
    std::fs::write(&old_file, b"the user's settings").unwrap();
    env.drain();

    let mut updates = serde_json::Map::new();
    updates.insert(
        "install_path".to_string(),
        serde_json::json!(new_install.to_string_lossy()),
    );
    let messages = update(&mut env, record.id, updates).await;

    let reply = data_of(&messages, "update_server");
    assert!(reply.get("error").is_none(), "{reply}");
    assert_eq!(reply["relocation_pending"], false);
    assert_eq!(reply["apply"]["mid_apply"], false);
    assert!(reply["apply"].get("error").is_none(), "{reply}");
    let stored = stored(&env, record.id).await;
    assert_eq!(stored.pending_relocation, None);
    assert_eq!(Path::new(&stored.install_path), new_install.as_path());
    let moved_columns = [
        &stored.mods_path,
        &stored.logicmods_path,
        &stored.nativemods_path,
        &stored.paks_path,
    ];
    for (column, rel) in moved_columns.into_iter().zip(columns) {
        assert_eq!(Path::new(column), new_install.join(rel).as_path());
    }
    let new_file = new_install
        .join(columns[0])
        .join("CoolMod")
        .join("config.lua");
    assert_eq!(std::fs::read(&new_file).unwrap(), b"the user's settings");
    assert!(!old_file.exists(), "{old_file:?}");
    let rows = ps_db::mod_deployments::files_of(&*db, &target_id)
        .await
        .unwrap();
    assert!(
        rows.iter()
            .any(|row| Path::new(&row.path) == new_file.as_path()),
        "{rows:?}"
    );
    for row in &rows {
        assert!(Path::new(&row.path).starts_with(&new_install), "{row:?}");
    }
    let moved_target = ps_db::mod_targets::get(&*db, &target_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(Path::new(&moved_target.root_path), new_install.as_path());
}
