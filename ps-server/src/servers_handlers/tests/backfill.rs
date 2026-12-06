use super::*;

use crate::servers_handlers::lifecycle::backfill_docker_paks_path;
use crate::servers_handlers::shared::docker_server_dir;
use crate::services::docker;

async fn paks_mods_override(env: &TestEnv, target_id: &str) -> Option<String> {
    let target = ps_db::mod_targets::get(&*env.app.driver, target_id)
        .await
        .unwrap()
        .unwrap();
    let overrides: serde_json::Value = serde_json::from_str(&target.layout_overrides).unwrap();
    overrides["paks_mods_dir"].as_str().map(str::to_string)
}

#[tokio::test]
async fn backfill_fills_an_empty_paks_path_and_the_target_override() {
    let env = TestEnv::new().await;
    let mut new_server = docker_new_server("alpha");
    new_server.paks_path = String::new();
    let mut record = ps_db::servers::create_server(&*env.app.driver, new_server)
        .await
        .unwrap();
    let target_id =
        crate::mod_target_service::ensure_for(&*env.app.driver, &record, &env.services.app_root)
            .await
            .unwrap()
            .expect("a new server has no target yet");
    assert_eq!(paks_mods_override(&env, &target_id).await, None);

    backfill_docker_paks_path(&env.services.app_root, &*env.app.driver, &mut record)
        .await
        .unwrap();

    let expected = docker_server_dir(&env.services.app_root, "alpha").join("paks");
    assert_eq!(Path::new(&record.paks_path), expected);
    let stored = ps_db::servers::get_server(&*env.app.driver, record.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(Path::new(&stored.paks_path), expected);
    let paks_mods_dir = paks_mods_override(&env, &target_id).await.unwrap();
    assert_eq!(Path::new(&paks_mods_dir), expected);
}

#[tokio::test]
async fn start_rewrites_target_overrides_that_lack_paks_mods_dir() {
    let mut env = TestEnv::new().await;
    let new_server = scratch_docker_server(&env, "alpha");
    let record = ps_db::servers::create_server(&*env.app.driver, new_server)
        .await
        .unwrap();
    let target_id =
        crate::mod_target_service::ensure_for(&*env.app.driver, &record, &env.services.app_root)
            .await
            .unwrap()
            .expect("a new server has no target yet");
    ps_db::mod_targets::set_layout_overrides(
        &*env.app.driver,
        &target_id,
        r#"{"ue4ss_mods_dir":""}"#,
    )
    .await
    .unwrap();
    env.docker.statuses.lock().unwrap().insert(
        "alpha".to_string(),
        serde_json::json!({
            "State": {"Status": "exited", "Running": false, "StartedAt": null},
            "HostConfig": {"Binds": docker::build_binds(&record)}
        }),
    );

    start(&mut env, record.id).await;

    let paks_mods_dir = paks_mods_override(&env, &target_id).await.unwrap();
    assert_eq!(Path::new(&paks_mods_dir), Path::new(&record.paks_path));
    let calls = env.docker.calls.lock().unwrap().clone();
    assert_eq!(calls, vec!["start:alpha"]);
}

#[tokio::test]
async fn listing_flags_only_containers_that_start_would_recreate() {
    let mut env = TestEnv::new().await;
    let db = env.app.driver.clone();
    let exited = serde_json::json!({"Status": "exited", "Running": false, "StartedAt": null});
    let mut bound_binds = pre_feature_binds();
    bound_binds
        .as_array_mut()
        .unwrap()
        .push("/srv/bound/paks:/palworld/Pal/Content/Paks/~mods/:rw".into());
    for (name, binds) in [
        ("stale", Some(pre_feature_binds())),
        ("bound", Some(bound_binds)),
        ("missing", None),
        ("broken", None),
        ("moving", Some(pre_feature_binds())),
        ("legacy", Some(pre_feature_binds())),
        ("native", None),
    ] {
        let mut new_server = docker_new_server(name);
        if name == "legacy" {
            new_server.paks_path = String::new();
        }
        if name == "native" {
            new_server.server_type = "native".to_string();
        }
        let record = ps_db::servers::create_server(&*db, new_server)
            .await
            .unwrap();
        if name == "moving" {
            crate::mod_target_service::ensure_for(&*db, &record, &env.services.app_root)
                .await
                .unwrap();
            set_pending_relocation(&env, record.id).await;
        }
        if let Some(binds) = binds {
            env.docker.statuses.lock().unwrap().insert(
                name.to_string(),
                serde_json::json!({"State": exited.clone(), "HostConfig": {"Binds": binds}}),
            );
        }
    }
    env.docker
        .fail_inspect
        .lock()
        .unwrap()
        .insert("broken".to_string());
    env.docker
        .fail_inspect
        .lock()
        .unwrap()
        .insert("moving".to_string());

    let services = env.services.clone();
    let library = LibraryPaths::new(env._scratch.path());
    let mut ctx = env.ctx();
    handle_list_servers(&services, &library, serde_json::Value::Null, &mut ctx)
        .await
        .unwrap();

    let messages = env.drain();
    let flags: std::collections::BTreeMap<String, serde_json::Value> = messages[0]["data"]
        ["servers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            (
                entry["container_name"].as_str().unwrap().to_string(),
                entry["container_needs_recreate"].clone(),
            )
        })
        .collect();
    let expected: std::collections::BTreeMap<String, serde_json::Value> = [
        ("stale", true),
        ("bound", false),
        ("missing", false),
        ("broken", false),
        ("moving", false),
        ("legacy", true),
        ("native", false),
    ]
    .into_iter()
    .map(|(name, flag)| (name.to_string(), serde_json::json!(flag)))
    .collect();
    assert_eq!(flags, expected);
    let legacy = ps_db::servers::list_servers(&*db)
        .await
        .unwrap()
        .into_iter()
        .find(|record| record.container_name == "legacy")
        .unwrap();
    assert!(legacy.paks_path.is_empty());
    assert!(env.docker.calls.lock().unwrap().is_empty());

    let stale_id = ps_db::servers::list_servers(&*db)
        .await
        .unwrap()
        .into_iter()
        .find(|record| record.container_name == "stale")
        .unwrap()
        .id;
    let mut ctx = env.ctx();
    handle_get_server(
        &services,
        ServerIdData {
            server_id: stale_id,
        },
        &mut ctx,
    )
    .await
    .unwrap();
    let messages = env.drain();
    assert_eq!(messages[0]["type"], "get_server");
    assert_eq!(messages[0]["data"]["container_needs_recreate"], true);
}
