use std::sync::Arc;

use crate::services::docker::mock::MockDocker;
use crate::services::ServerServices;
use crate::AppState;
use ps_app::AppConfig;

pub(crate) struct TestEnv {
    pub app: Arc<AppState>,
    pub services: Arc<ServerServices>,
    pub docker: Arc<MockDocker>,
    pub session: ps_core::session::Session,
    pub emitter: crate::emitter::Emitter,
    pub blueprints: crate::blueprint_registry::BlueprintRegistry,
    pub receiver: tokio::sync::mpsc::UnboundedReceiver<String>,
    pub _scratch: tempfile::TempDir,
    clock_seconds: Arc<std::sync::atomic::AtomicU64>,
}

impl TestEnv {
    pub(crate) async fn new() -> Self {
        Self::build(false).await
    }

    pub(crate) async fn new_desktop() -> Self {
        Self::build(true).await
    }

    async fn build(desktop_mode: bool) -> Self {
        let scratch = tempfile::tempdir().unwrap();
        let db = ps_db::open(&scratch.path().join("test.db")).await.unwrap();
        let data_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let game_data =
            Arc::new(ps_core::gamedata::GameData::load(&data_dir).expect("repo data dir"));
        let docker = Arc::new(MockDocker::default());
        let (live_connections, _live_connections_rx) = tokio::sync::watch::channel(0usize);
        let (live_bus, _live_bus_rx) = tokio::sync::watch::channel(None);
        let app = Arc::new(AppState {
            config: AppConfig { desktop_mode },
            game_data,
            driver: Arc::new(ps_db::SqlxSqliteDriver::new(db)),
            dialogs: Arc::new(crate::desktop_dialogs::NullDialogProvider),
            live_connections,
            live_bus,
            ext: Arc::new(crate::dispatcher::NullExtRouter),
            lsp: Arc::new(ps_app::lsp::NullLspService),
            sessions: std::sync::Mutex::new(crate::SessionStore::default()),
            breeding_db: Default::default(),
            plugins: Default::default(),
            network_policy: None,
        });
        let (emitter, receiver) = crate::emitter::Emitter::test_channel();
        let clock_seconds = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let mut services = ServerServices::with_docker(docker.clone(), scratch.path());
        let started = std::time::Instant::now();
        let elapsed = clock_seconds.clone();
        services.relocation_retries =
            crate::services::RelocationRetries::with_clock(Box::new(move || {
                started
                    + std::time::Duration::from_secs(
                        elapsed.load(std::sync::atomic::Ordering::SeqCst),
                    )
            }));
        Self {
            app,
            services: Arc::new(services),
            docker,
            session: ps_core::session::Session::new(),
            emitter,
            blueprints: Default::default(),
            receiver,
            _scratch: scratch,
            clock_seconds,
        }
    }

    pub(crate) fn advance_clock(&self, by: std::time::Duration) {
        self.clock_seconds
            .fetch_add(by.as_secs(), std::sync::atomic::Ordering::SeqCst);
    }

    /// Like `new()`, but with `desktop_mode: true` and a `QueuedDialogProvider`
    /// that returns `folders` in order for folder-picker calls.
    pub(crate) async fn new_desktop_with_folders(folders: Vec<Option<std::path::PathBuf>>) -> Self {
        let mut env = Self::new().await;
        let mut config = env.app.config.clone();
        config.desktop_mode = true;
        let (live_connections, _live_connections_rx) = tokio::sync::watch::channel(0usize);
        let (live_bus, _live_bus_rx) = tokio::sync::watch::channel(None);
        let app = std::sync::Arc::new(AppState {
            config,
            game_data: env.app.game_data.clone(),
            driver: env.app.driver.clone(),
            dialogs: Arc::new(
                crate::desktop_dialogs::QueuedDialogProvider::new_with_folders(folders),
            ),
            live_connections,
            live_bus,
            ext: Arc::new(crate::dispatcher::NullExtRouter),
            lsp: Arc::new(ps_app::lsp::NullLspService),
            sessions: std::sync::Mutex::new(crate::SessionStore::default()),
            breeding_db: Default::default(),
            plugins: Default::default(),
            network_policy: None,
        });
        env.app = app;
        env
    }

    pub(crate) fn ctx(&mut self) -> crate::dispatcher::HandlerCtx<'_> {
        crate::dispatcher::HandlerCtx {
            session: &mut self.session,
            app: &self.app,
            emitter: &self.emitter,
            blueprints: &mut self.blueprints,
            is_loopback: false,
            write_allowed: true,
            mod_verification_subscribed: None,
            attachment: None,
        }
    }

    pub(crate) fn drain(&mut self) -> Vec<serde_json::Value> {
        let mut envelopes = Vec::new();
        while let Ok(frame) = self.receiver.try_recv() {
            envelopes.push(serde_json::from_str(&frame).unwrap());
        }
        envelopes
    }
}

pub(crate) fn docker_new_server(container_name: &str) -> ps_db::servers::NewServer {
    ps_db::servers::NewServer {
        name: format!("Server {container_name}"),
        container_name: container_name.to_string(),
        image_name: "omanrod/psp-palworld-server".to_string(),
        server_type: "docker".to_string(),
        game_port: 8211,
        query_port: 27015,
        rest_api_port: 8212,
        data_volume_name: format!("ps-{container_name}-data"),
        saves_path: String::new(),
        mods_path: String::new(),
        logicmods_path: String::new(),
        nativemods_path: String::new(),
        paks_path: format!("/srv/{container_name}/paks"),
        install_path: String::new(),
        steamcmd_path: String::new(),
        launch_args: String::new(),
        workshop_dir: String::new(),
        server_name: "PalStudio Palworld Server".to_string(),
        server_description: String::new(),
        server_password: String::new(),
        admin_password: "admin".to_string(),
        max_players: 16,
        env_vars: serde_json::Map::new(),
    }
}
