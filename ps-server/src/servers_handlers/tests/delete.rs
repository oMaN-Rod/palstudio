use super::*;

use crate::services::mods::deploy;

#[tokio::test]
async fn delete_docker_server_stops_removes_with_volumes_and_deletes_row() {
    let mut env = TestEnv::new().await;
    let record = ps_db::servers::create_server(&*env.app.driver, docker_new_server("alpha"))
        .await
        .unwrap();
    let services = env.services.clone();
    let library = LibraryPaths::new(env._scratch.path());
    let mut ctx = env.ctx();
    handle_delete_server(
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
    assert_eq!(messages[0]["type"], "delete_server");
    assert_eq!(
        messages[0]["data"],
        serde_json::json!({"server_id": record.id})
    );
    let calls = env.docker.calls.lock().unwrap().clone();
    assert!(calls.contains(&"remove_volume:ps-alpha-data".to_string()));
    assert!(ps_db::servers::get_server(&*env.app.driver, record.id)
        .await
        .unwrap()
        .is_none());
}

#[tokio::test]
async fn deleting_a_server_removes_its_mod_target() {
    let mut env = TestEnv::new().await;
    let record = ps_db::servers::create_server(&*env.app.driver, docker_new_server("alpha"))
        .await
        .unwrap();
    let target_id =
        crate::mod_target_service::ensure_for(&*env.app.driver, &record, &env.services.app_root)
            .await
            .unwrap()
            .expect("a new server has no target yet");

    let services = env.services.clone();
    let library = LibraryPaths::new(env._scratch.path());
    let mut ctx = env.ctx();
    handle_delete_server(
        &services,
        &library,
        ServerIdData {
            server_id: record.id,
        },
        &mut ctx,
    )
    .await
    .unwrap();

    assert!(ps_db::mod_targets::for_server(&*env.app.driver, record.id)
        .await
        .unwrap()
        .is_none());
    assert!(
        ps_db::mod_profiles::get(&*env.app.driver, &format!("{target_id}/default"))
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn deleting_a_server_is_refused_while_an_apply_holds_its_target() {
    let mut env = TestEnv::new().await;
    let record = ps_db::servers::create_server(&*env.app.driver, docker_new_server("alpha"))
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
    let library = LibraryPaths::new(env._scratch.path());
    let _guard = deploy::try_lock_target(&library, &target).expect("no apply is running");

    let services = env.services.clone();
    let mut ctx = env.ctx();
    handle_delete_server(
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

    assert_eq!(messages.len(), 1, "{messages:?}");
    assert_eq!(messages[0]["type"], "delete_server");
    assert_eq!(messages[0]["data"]["server_id"], record.id);
    assert_eq!(messages[0]["data"]["error"]["code"], "apply_in_progress");
    assert_eq!(
        messages[0]["data"]["error"]["target_id"],
        target_id.as_str()
    );
    assert!(calls(&env).is_empty(), "{:?}", calls(&env));
    assert!(stored(&env, record.id).await.id == record.id);
    assert!(ps_db::mod_targets::get(&*env.app.driver, &target_id)
        .await
        .unwrap()
        .is_some());
}
