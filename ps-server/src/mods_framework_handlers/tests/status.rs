use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use serde_json::Value;

use crate::servers_handlers::test_env::TestEnv;
use crate::services::mods::frameworks::source::Channel;
use crate::services::mods::frameworks::source::{
    FrameworkSource, Progress, Release, ReleaseAsset, SourceError,
};
use crate::services::ServerServices;

use ps_core::mods::FrameworkKey;

use super::super::{handle_framework_status, FrameworkStatusData};

#[derive(Default)]
struct FakeSource {
    calls: AtomicUsize,
}

#[async_trait::async_trait]
impl FrameworkSource for FakeSource {
    async fn latest(
        &self,
        key: FrameworkKey,
        _channel: Channel,
        _dev: bool,
    ) -> Result<Release, SourceError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        match key {
            FrameworkKey::Ue4ss => Ok(Release {
                key,
                tag: "2281fa31".to_string(),
                version: "2281fa31".to_string(),
                display: "2281fa31 (01.01.2026)".to_string(),
                asset: ReleaseAsset {
                    name: "UE4SS.zip".to_string(),
                    url: "https://example.invalid/UE4SS.zip".to_string(),
                    size: Some(10),
                },
                origin: "github",
                repo: Some("UE4SS-RE/RE-UE4SS"),
            }),
            FrameworkKey::PalSchema => Err(SourceError::RateLimited),
            FrameworkKey::Amity => Err(SourceError::Unavailable),
        }
    }

    async fn fetch(
        &self,
        _release: &Release,
        _dest: &Path,
        _progress: Progress<'_>,
    ) -> Result<(), SourceError> {
        unreachable!()
    }
}

struct Fixture {
    env: TestEnv,
    services: ServerServices,
    fake: Arc<FakeSource>,
}

impl Fixture {
    async fn new() -> Self {
        let env = TestEnv::new().await;
        let fake = Arc::new(FakeSource::default());
        let mut services = ServerServices::with_docker(env.docker.clone(), env._scratch.path());
        services.frameworks = fake.clone();
        Self {
            env,
            services,
            fake,
        }
    }

    async fn client(&mut self) -> String {
        let root = self.env._scratch.path().join("Palworld");
        std::fs::create_dir_all(root.join("Pal/Binaries/Win64/ue4ss")).unwrap();
        std::fs::write(
            root.join("Pal/Binaries/Win64/Palworld-Win64-Shipping.exe"),
            b"stub",
        )
        .unwrap();
        std::fs::write(root.join("Pal/Binaries/Win64/dwmapi.dll"), b"stub").unwrap();
        std::fs::write(root.join("Pal/Binaries/Win64/ue4ss/ue4ss.version"), b"old").unwrap();
        std::fs::create_dir_all(root.join("Pal/Content/Paks")).unwrap();
        let detected = crate::services::mods::detect::describe(&root, "manual").unwrap();
        crate::services::mods::detect::register(&*self.env.app.driver, &detected, "Steam")
            .await
            .unwrap()
            .id
    }

    async fn status(&mut self, data: FrameworkStatusData) -> Value {
        handle_framework_status(&self.services, data, &mut self.env.ctx())
            .await
            .unwrap();
        self.env
            .drain()
            .into_iter()
            .rev()
            .find(|frame| frame["type"] == "framework_status")
            .expect("a framework_status reply")["data"]
            .clone()
    }
}

fn data(target_id: &str, check_latest: bool) -> FrameworkStatusData {
    FrameworkStatusData {
        target_id: target_id.to_string(),
        check_latest,
        channel: None,
        dev: false,
    }
}

fn framework<'a>(reply: &'a Value, key: &str) -> &'a Value {
    reply["frameworks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["key"] == key)
        .unwrap_or_else(|| panic!("no {key} entry in {reply:?}"))
}

#[tokio::test]
async fn without_check_latest_only_the_local_amity_package_is_looked_up() {
    let mut fixture = Fixture::new().await;
    let target_id = fixture.client().await;

    let reply = fixture.status(data(&target_id, false)).await;

    assert!(reply["error"].is_null(), "{reply:?}");
    for key in ["ue4ss", "palschema"] {
        let entry = framework(&reply, key);
        assert!(entry["latest"].is_null(), "{key}: {entry:?}");
        assert!(entry["latest_error"].is_null(), "{key}: {entry:?}");
    }
    let amity = framework(&reply, "amity");
    assert_eq!(amity["latest_error"]["code"], "framework_unavailable");
    assert_eq!(fixture.fake.calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn check_latest_reports_the_source_release_and_its_errors() {
    let mut fixture = Fixture::new().await;
    let target_id = fixture.client().await;

    let reply = fixture.status(data(&target_id, true)).await;

    assert!(reply["error"].is_null(), "{reply:?}");
    let ue4ss = framework(&reply, "ue4ss");
    assert_eq!(ue4ss["latest"]["version"], "2281fa31");
    assert_eq!(ue4ss["update_available"], true, "{ue4ss:?}");

    let palschema = framework(&reply, "palschema");
    assert_eq!(palschema["latest_error"]["code"], "rate_limited");
    assert!(palschema["latest"].is_null());
}

#[tokio::test]
async fn an_unknown_target_is_refused() {
    let mut fixture = Fixture::new().await;

    let reply = fixture.status(data("nope", false)).await;

    assert_eq!(reply["error"]["code"], "target_not_found", "{reply:?}");
}
