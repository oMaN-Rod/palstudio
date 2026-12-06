//! Wire handler that launches the game with a world's linked profile:
//! activating it, applying it and starting the process.

use serde_json::{json, Value};

use crate::dispatcher::HandlerCtx;
use crate::emitter::Emitter;
use crate::handler_error::HandlerError;
use crate::messages::MessageType;
use crate::mods_handlers::{emit_refusal, run_apply, target_or_refusal};
use crate::services::mods::launch::{self, LaunchError};
use crate::services::mods::{layout, running, LibraryPaths};
use crate::services::ServerServices;

#[derive(Debug, serde::Deserialize)]
pub struct GameLaunchData {
    pub target_id: String,
    #[serde(default)]
    pub world_key: Option<String>,
}

type Refusal = (&'static str, String, Value);

fn db_refusal(error: ps_db::DbError) -> Refusal {
    ("db", error.to_string(), json!({}))
}

async fn linked_profile(
    db: &dyn ps_db::DbDriver,
    world_key: Option<&str>,
) -> Result<Option<ps_db::mod_profiles::ProfileRow>, ps_db::DbError> {
    let Some(world_key) = world_key else {
        return Ok(None);
    };
    match ps_db::mod_profiles::world_link(db, world_key).await? {
        Some(link) => ps_db::mod_profiles::get(db, &link.profile_id).await,
        None => Ok(None),
    }
}

pub async fn handle_game_launch(
    services: &ServerServices,
    library: &LibraryPaths,
    data: GameLaunchData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let message_type = MessageType::GameLaunch;
    let world_key = data.world_key.as_deref().map(str::trim);
    let context = json!({ "target_id": data.target_id, "world_key": world_key });
    let Some(target) =
        target_or_refusal(ctx, message_type, &data.target_id, context.clone()).await?
    else {
        return Ok(());
    };
    let launched = launch_game(
        services,
        library,
        &*ctx.app.driver,
        ctx.app.config.desktop_mode,
        ctx.emitter,
        &target,
        world_key,
    )
    .await;
    match launched {
        Ok(reply) => ctx.emitter.emit(message_type, &reply),
        Err((code, message, detail)) => {
            emit_refusal(ctx, message_type, context, code, message, detail)
        }
    }
    Ok(())
}

async fn launch_game(
    services: &ServerServices,
    library: &LibraryPaths,
    db: &dyn ps_db::DbDriver,
    desktop_mode: bool,
    emitter: &Emitter,
    target: &ps_db::mod_targets::ModTarget,
    world_key: Option<&str>,
) -> Result<Value, Refusal> {
    let not_a_client = || {
        (
            "not_supported_on_target",
            format!("{} is not a game install", target.id),
            json!({ "kind": target.kind }),
        )
    };
    if target.kind != "client" {
        return Err(not_a_client());
    }
    if !desktop_mode {
        return Err((
            "desktop_only",
            "the game can only be launched from the desktop app".to_string(),
            json!({}),
        ));
    }
    let linked = linked_profile(db, world_key).await.map_err(db_refusal)?;
    if let Some(profile) = linked.as_ref().filter(|p| p.target_id != target.id) {
        return Err((
            "world_profile_other_target",
            format!(
                "the world is linked to {}, a profile of {}",
                profile.id, profile.target_id
            ),
            json!({ "profile_id": profile.id, "profile_target_id": profile.target_id }),
        ));
    }
    if running::target_is_running(services, db, target)
        .await
        .map_err(db_refusal)?
    {
        return Err((
            "target_locked",
            "the game is already running".to_string(),
            json!({}),
        ));
    }

    let (profile_id, activated) = match linked {
        Some(profile) if !profile.is_active => {
            ps_db::mod_profiles::activate(db, &target.id, &profile.id)
                .await
                .map_err(db_refusal)?;
            (Some(profile.id), true)
        }
        Some(profile) => (Some(profile.id), false),
        None => (
            ps_db::mod_profiles::active_for_target(db, &target.id)
                .await
                .map_err(db_refusal)?
                .map(|profile| profile.id),
            false,
        ),
    };

    let apply = run_apply(services, library, db, emitter, target, &[], true).await;
    if let Some(error) = apply.get("error") {
        let message = error["message"]
            .as_str()
            .unwrap_or("the profile could not be applied")
            .to_string();
        return Err(("apply_failed", message, json!({ "apply": apply })));
    }

    let layout = layout::layout_for(target)
        .map_err(|error| ("layout_error", error.to_string(), json!({})))?;
    let command = launch::launch_command(target, &layout).map_err(|error| match &error {
        LaunchError::NotAClient => not_a_client(),
        LaunchError::UnsupportedPlatform(platform) => (
            "unsupported_platform",
            error.to_string(),
            json!({ "platform": platform }),
        ),
        LaunchError::Unavailable => ("launch_unavailable", error.to_string(), json!({})),
    })?;
    services.launcher.launch(&command).map_err(|error| {
        (
            "launch_failed",
            format!("the game could not be started: {error}"),
            json!({ "reason": error.to_string() }),
        )
    })?;

    Ok(json!({
        "target_id": target.id,
        "world_key": world_key,
        "profile_id": profile_id,
        "activated": activated,
        "apply": apply,
        "launched": true,
    }))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde_json::Value;

    use super::*;
    use crate::servers_handlers::test_env::TestEnv;
    use crate::services::mods::launch::{LaunchCommand, RecordingLauncher, STEAM_RUN_URL};

    struct Fixture {
        env: TestEnv,
        services: Arc<ServerServices>,
        recorder: Arc<RecordingLauncher>,
        library: LibraryPaths,
    }

    impl Fixture {
        fn new(env: TestEnv, running: bool) -> Self {
            let recorder = Arc::new(RecordingLauncher::default());
            let mut services = ServerServices::with_docker(env.docker.clone(), env._scratch.path());
            services.launcher = recorder.clone();
            services.running_override = Some(running);
            let library = LibraryPaths::new(env._scratch.path());
            Self {
                env,
                services: Arc::new(services),
                recorder,
                library,
            }
        }

        async fn client(&self, name: &str) -> String {
            let root = self.root(name);
            std::fs::create_dir_all(root.join("Pal/Binaries/Win64")).unwrap();
            std::fs::write(
                root.join("Pal/Binaries/Win64/Palworld-Win64-Shipping.exe"),
                b"stub",
            )
            .unwrap();
            std::fs::create_dir_all(root.join("Pal/Content/Paks")).unwrap();
            let detected = crate::services::mods::detect::describe(&root, "manual").unwrap();
            crate::services::mods::detect::register(&*self.env.app.driver, &detected, name)
                .await
                .unwrap()
                .id
        }

        fn root(&self, name: &str) -> std::path::PathBuf {
            self.env._scratch.path().join(name).join("Palworld")
        }

        async fn profile(&self, target_id: &str, name: &str) -> String {
            ps_db::mod_profiles::create(
                &*self.env.app.driver,
                &ps_db::mod_profiles::NewProfile {
                    id: format!("{target_id}/{}", name.to_lowercase()),
                    target_id: target_id.to_string(),
                    name: name.to_string(),
                    is_default: false,
                },
            )
            .await
            .unwrap()
            .id
        }

        async fn active(&self, target_id: &str) -> String {
            ps_db::mod_profiles::active_for_target(&*self.env.app.driver, target_id)
                .await
                .unwrap()
                .unwrap()
                .id
        }

        async fn launch(&mut self, target_id: &str, world_key: Option<&str>) -> Value {
            let data = GameLaunchData {
                target_id: target_id.to_string(),
                world_key: world_key.map(str::to_string),
            };
            handle_game_launch(&self.services, &self.library, data, &mut self.env.ctx())
                .await
                .unwrap();
            self.env
                .drain()
                .into_iter()
                .rev()
                .find(|frame| frame["type"] == "game_launch")
                .expect("a game_launch reply")["data"]
                .clone()
        }

        fn launched(&self) -> Vec<LaunchCommand> {
            self.recorder.launched.lock().unwrap().clone()
        }
    }

    #[tokio::test]
    async fn launching_applies_the_active_profile_then_opens_steam() {
        let mut fixture = Fixture::new(TestEnv::new_desktop().await, false);
        let target_id = fixture.client("Steam").await;

        let reply = fixture.launch(&target_id, None).await;

        assert!(reply["error"].is_null(), "{reply:?}");
        assert_eq!(reply["target_id"], target_id);
        assert!(reply["world_key"].is_null(), "{reply:?}");
        assert_eq!(reply["profile_id"], format!("{target_id}/default"));
        assert_eq!(reply["activated"], false);
        assert_eq!(reply["launched"], true);
        assert_eq!(reply["apply"]["target_id"], target_id);
        assert!(reply["apply"]["error"].is_null(), "{reply:?}");
        assert_eq!(
            fixture.launched(),
            [LaunchCommand::Open(STEAM_RUN_URL.to_string())]
        );
    }

    #[tokio::test]
    async fn a_linked_world_activates_its_profile_first() {
        let mut fixture = Fixture::new(TestEnv::new_desktop().await, false);
        let target_id = fixture.client("Steam").await;
        let hard = fixture.profile(&target_id, "Hard").await;
        let key = "C:/saves/w";
        ps_db::mod_profiles::link_world(&*fixture.env.app.driver, key, "W", &hard)
            .await
            .unwrap();

        let reply = fixture.launch(&target_id, Some(key)).await;

        assert!(reply["error"].is_null(), "{reply:?}");
        assert_eq!(reply["world_key"], key);
        assert_eq!(reply["activated"], true);
        assert_eq!(reply["profile_id"], hard);
        assert_eq!(fixture.active(&target_id).await, hard);
        assert_eq!(fixture.launched().len(), 1);
    }

    #[tokio::test]
    async fn a_world_key_with_surrounding_whitespace_finds_its_link() {
        let mut fixture = Fixture::new(TestEnv::new_desktop().await, false);
        let target_id = fixture.client("Steam").await;
        let hard = fixture.profile(&target_id, "Hard").await;
        let key = "C:/saves/w";
        ps_db::mod_profiles::link_world(&*fixture.env.app.driver, key, "W", &hard)
            .await
            .unwrap();

        let reply = fixture.launch(&target_id, Some(" C:/saves/w \t")).await;

        assert!(reply["error"].is_null(), "{reply:?}");
        assert_eq!(reply["world_key"], key);
        assert_eq!(reply["activated"], true);
        assert_eq!(reply["profile_id"], hard);
        assert_eq!(fixture.active(&target_id).await, hard);
    }

    #[tokio::test]
    async fn a_world_linked_to_another_target_is_refused() {
        let mut fixture = Fixture::new(TestEnv::new_desktop().await, false);
        let target_id = fixture.client("Steam").await;
        let other_id = fixture.client("Other").await;
        let other_profile = format!("{other_id}/default");
        ps_db::mod_profiles::link_world(&*fixture.env.app.driver, "W", "W", &other_profile)
            .await
            .unwrap();

        let reply = fixture.launch(&target_id, Some("W")).await;

        assert_eq!(
            reply["error"]["code"], "world_profile_other_target",
            "{reply:?}"
        );
        assert_eq!(reply["error"]["profile_id"], other_profile);
        assert_eq!(reply["error"]["profile_target_id"], other_id);
        assert_eq!(reply["target_id"], target_id);
        assert_eq!(reply["world_key"], "W");
        assert!(fixture.launched().is_empty());
        assert_eq!(
            fixture.active(&target_id).await,
            format!("{target_id}/default")
        );
    }

    #[tokio::test]
    async fn a_running_game_refuses_before_activating() {
        let mut fixture = Fixture::new(TestEnv::new_desktop().await, true);
        let target_id = fixture.client("Steam").await;
        let hard = fixture.profile(&target_id, "Hard").await;
        ps_db::mod_profiles::link_world(&*fixture.env.app.driver, "W", "W", &hard)
            .await
            .unwrap();

        let reply = fixture.launch(&target_id, Some("W")).await;

        assert_eq!(reply["error"]["code"], "target_locked", "{reply:?}");
        assert_eq!(
            fixture.active(&target_id).await,
            format!("{target_id}/default")
        );
        assert!(fixture.launched().is_empty());
    }

    #[tokio::test]
    async fn without_desktop_mode_launch_is_refused() {
        let mut fixture = Fixture::new(TestEnv::new().await, false);
        let target_id = fixture.client("Steam").await;

        let reply = fixture.launch(&target_id, None).await;

        assert_eq!(reply["error"]["code"], "desktop_only", "{reply:?}");
        assert_eq!(reply["target_id"], target_id);
        assert!(fixture.launched().is_empty());
    }

    #[tokio::test]
    async fn a_launcher_failure_is_reported() {
        let mut fixture = Fixture::new(TestEnv::new_desktop().await, false);
        let target_id = fixture.client("Steam").await;
        fixture
            .recorder
            .fail
            .store(true, std::sync::atomic::Ordering::SeqCst);

        let reply = fixture.launch(&target_id, None).await;

        assert_eq!(reply["error"]["code"], "launch_failed", "{reply:?}");
        assert_eq!(reply["error"]["reason"], "refused by test");
    }
}
