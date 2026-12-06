use super::*;

#[tokio::test]
async fn ensure_gamedata_launch_arg_appends_to_native_server() {
    let mut env = TestEnv::new().await;
    let mut new_server = docker_new_server("alpha");
    new_server.server_type = "native".to_string();
    new_server.install_path = env
        ._scratch
        .path()
        .join("alpha")
        .to_string_lossy()
        .into_owned();
    let record = ps_db::servers::create_server(&*env.app.driver, new_server)
        .await
        .unwrap();
    let services = env.services.clone();
    let library = LibraryPaths::new(env._scratch.path());
    let mut ctx = env.ctx();
    handle_ensure_gamedata_launch_arg(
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
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0]["type"], "ensure_gamedata_launch_arg");
    assert_eq!(messages[0]["data"]["launch_args"], "-enable-gamedata-api");
}

#[tokio::test]
async fn ensure_gamedata_launch_arg_is_idempotent() {
    let mut env = TestEnv::new().await;
    let mut new_server = docker_new_server("beta");
    new_server.server_type = "native".to_string();
    new_server.launch_args = "-someflag".to_string();
    new_server.install_path = env
        ._scratch
        .path()
        .join("beta")
        .to_string_lossy()
        .into_owned();
    let record = ps_db::servers::create_server(&*env.app.driver, new_server)
        .await
        .unwrap();
    let services = env.services.clone();
    let library = LibraryPaths::new(env._scratch.path());

    let mut ctx = env.ctx();
    handle_ensure_gamedata_launch_arg(
        &services,
        &library,
        ServerIdData {
            server_id: record.id,
        },
        &mut ctx,
    )
    .await
    .unwrap();
    env.drain();

    let mut ctx = env.ctx();
    handle_ensure_gamedata_launch_arg(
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
    assert_eq!(messages.len(), 1);
    let launch_args = messages[0]["data"]["launch_args"].as_str().unwrap();
    assert_eq!(launch_args.matches("-enable-gamedata-api").count(), 1);
    assert_eq!(launch_args, "-someflag -enable-gamedata-api");
}

#[tokio::test]
async fn ensure_gamedata_launch_arg_refuses_docker_server() {
    let mut env = TestEnv::new().await;
    let record = ps_db::servers::create_server(&*env.app.driver, docker_new_server("gamma"))
        .await
        .unwrap();
    let services = env.services.clone();
    let library = LibraryPaths::new(env._scratch.path());
    let mut ctx = env.ctx();
    handle_ensure_gamedata_launch_arg(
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
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0]["type"], "ensure_gamedata_launch_arg");
    assert_eq!(
        messages[0]["data"]["error"],
        "Launch arguments are not supported for container servers yet"
    );
}

#[tokio::test]
async fn ensure_gamedata_launch_arg_unknown_server_replies_under_its_own_type() {
    let mut env = TestEnv::new().await;
    let services = env.services.clone();
    let library = LibraryPaths::new(env._scratch.path());
    let mut ctx = env.ctx();
    handle_ensure_gamedata_launch_arg(
        &services,
        &library,
        ServerIdData { server_id: 42 },
        &mut ctx,
    )
    .await
    .unwrap();
    let messages = env.drain();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0]["type"], "ensure_gamedata_launch_arg");
    assert_eq!(messages[0]["data"]["error"], "Server not found");
}
