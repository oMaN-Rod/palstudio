use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;

use crate::servers_handlers::test_env::TestEnv;
use crate::services::mods::frameworks::source::Channel;
use crate::services::mods::frameworks::source::{
    FrameworkSource, Progress, Release, ReleaseAsset, SourceError,
};
use crate::services::mods::LibraryPaths;
use crate::services::ServerServices;

use ps_core::mods::FrameworkKey;

use super::super::{
    handle_framework_hazard_remove, handle_framework_install, handle_framework_remove,
    FrameworkHazardRemoveData, FrameworkInstallData, FrameworkRemoveData,
};

pub(super) fn zip_bytes(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut cursor);
        for (name, body) in files {
            writer
                .start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            std::io::Write::write_all(&mut writer, body).unwrap();
        }
        writer.finish().unwrap();
    }
    cursor.into_inner()
}

#[derive(Default)]
pub(super) struct FakeInstallSource {
    pub(super) repeat_progress: bool,
}

#[async_trait::async_trait]
impl FrameworkSource for FakeInstallSource {
    async fn latest(
        &self,
        key: FrameworkKey,
        _channel: Channel,
        _dev: bool,
    ) -> Result<Release, SourceError> {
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
            FrameworkKey::PalSchema => Ok(Release {
                key,
                tag: "0.6.71".to_string(),
                version: "0.6.71".to_string(),
                display: "0.6.71".to_string(),
                asset: ReleaseAsset {
                    name: "PalSchema.zip".to_string(),
                    url: "https://example.invalid/PalSchema.zip".to_string(),
                    size: Some(10),
                },
                origin: "github",
                repo: Some("PalSchema/PalSchema"),
            }),
            FrameworkKey::Amity => Err(SourceError::Unavailable),
        }
    }

    async fn fetch(
        &self,
        release: &Release,
        dest: &Path,
        progress: Progress<'_>,
    ) -> Result<(), SourceError> {
        if self.repeat_progress && release.key == FrameworkKey::Ue4ss {
            progress(1, Some(10));
            progress(1, Some(10));
            progress(5, Some(10));
            progress(5, Some(10));
            progress(9, Some(10));
        }
        let bytes = match release.key {
            FrameworkKey::Ue4ss => zip_bytes(&[
                ("dwmapi.dll", b"proxy".as_slice()),
                ("ue4ss/UE4SS.dll", b"runtime".as_slice()),
                ("ue4ss/Mods/mods.txt", b"ignored".as_slice()),
                (
                    "ue4ss/Mods/Keybinds/Scripts/main.lua",
                    b"keybinds".as_slice(),
                ),
            ]),
            FrameworkKey::PalSchema => zip_bytes(&[
                ("PalSchema/dlls/main.dll", b"main".as_slice()),
                ("PalSchema/enabled.txt", b"".as_slice()),
            ]),
            FrameworkKey::Amity => unreachable!("Amity has no bundled fixture"),
        };
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(dest, bytes)?;
        Ok(())
    }
}

pub(super) struct InstallFixture {
    pub(super) env: TestEnv,
    pub(super) services: ServerServices,
    pub(super) library: LibraryPaths,
}

impl InstallFixture {
    pub(super) async fn new() -> Self {
        Self::with_source(Arc::new(FakeInstallSource::default())).await
    }

    pub(super) async fn with_source(source: Arc<dyn FrameworkSource>) -> Self {
        let env = TestEnv::new().await;
        let mut services = ServerServices::with_docker(env.docker.clone(), env._scratch.path());
        services.running_override = Some(false);
        services.frameworks = source;
        let library = LibraryPaths::new(env._scratch.path());
        Self {
            env,
            services,
            library,
        }
    }

    pub(super) fn root(&self) -> PathBuf {
        self.env._scratch.path().join("Palworld")
    }

    pub(super) async fn client(&mut self, ue4ss_mode: &str) -> String {
        let root = self.root();
        std::fs::create_dir_all(root.join("Pal/Binaries/Win64")).unwrap();
        std::fs::write(
            root.join("Pal/Binaries/Win64/Palworld-Win64-Shipping.exe"),
            b"stub",
        )
        .unwrap();
        std::fs::create_dir_all(root.join("Pal/Content/Paks/~mods")).unwrap();
        let db = &*self.env.app.driver;
        let target = ps_db::mod_targets::upsert(
            db,
            &ps_db::mod_targets::NewModTarget {
                id: "client-steam".to_string(),
                kind: "client".to_string(),
                name: "Steam".to_string(),
                root_path: root.to_string_lossy().into_owned(),
                platform: "win64".to_string(),
                ue4ss_mode: ue4ss_mode.to_string(),
                layout_overrides: "{}".to_string(),
                detected: "{}".to_string(),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        ps_db::mod_profiles::create(
            db,
            &ps_db::mod_profiles::NewProfile {
                id: format!("{}/default", target.id),
                target_id: target.id.clone(),
                name: "Default".to_string(),
                is_default: true,
            },
        )
        .await
        .unwrap();
        target.id
    }

    pub(super) async fn install(&mut self, data: FrameworkInstallData) -> (Value, Vec<Value>) {
        handle_framework_install(&self.services, &self.library, data, &mut self.env.ctx())
            .await
            .unwrap();
        let frames = self.env.drain();
        let reply = frames
            .iter()
            .rev()
            .find(|frame| frame["type"] == "framework_install")
            .expect("a framework_install reply")["data"]
            .clone();
        (reply, frames)
    }

    pub(super) async fn remove(&mut self, data: FrameworkRemoveData) -> Value {
        handle_framework_remove(&self.services, &self.library, data, &mut self.env.ctx())
            .await
            .unwrap();
        self.env
            .drain()
            .into_iter()
            .rev()
            .find(|frame| frame["type"] == "framework_remove")
            .expect("a framework_remove reply")["data"]
            .clone()
    }

    pub(super) async fn hazard_remove(&mut self, data: FrameworkHazardRemoveData) -> Value {
        handle_framework_hazard_remove(&self.services, &self.library, data, &mut self.env.ctx())
            .await
            .unwrap();
        self.env
            .drain()
            .into_iter()
            .rev()
            .find(|frame| frame["type"] == "framework_hazard_remove")
            .expect("a framework_hazard_remove reply")["data"]
            .clone()
    }

    /// Stores `mod_id` as a `palschema`-typed library mod and enables it in
    /// the target's default profile, the way a user's own PalSchema mod
    /// (not the framework itself) would sit alongside it.
    pub(super) async fn add_palschema_mod(&mut self, target_id: &str, mod_id: &str) {
        let scratch = tempfile::tempdir().unwrap();
        std::fs::write(scratch.path().join("main.lua"), b"x").unwrap();
        let manifest = ps_core::mods::InstallManifest {
            folder_name: mod_id.to_string(),
            display_name: mod_id.to_string(),
            mod_type: ps_core::mods::ModType::PalSchema,
            version: "1.0".to_string(),
            routes: vec![ps_core::mods::FileRoute {
                archive_path: "main.lua".to_string(),
                rel_path: "main.lua".to_string(),
                kind: ps_core::mods::RouteKind::PalSchema,
            }],
            decisions: Vec::new(),
            platform_filtered: None,
            source: ps_core::mods::SourceHint::default(),
        };
        let db = &*self.env.app.driver;
        crate::services::mods::library::store(
            db,
            &self.library,
            &crate::services::mods::library::StoreRequest {
                mod_id,
                manifest: &manifest,
                extracted_root: scratch.path(),
                archive: None,
                source_kind: "local",
                source_ref: "{}",
                custom_name: None,
            },
        )
        .await
        .unwrap();
        ps_db::mod_profiles::set_mod(
            db,
            &ps_db::mod_profiles::ProfileModRow {
                profile_id: format!("{target_id}/default"),
                mod_id: mod_id.to_string(),
                mod_version_id: None,
                enabled: true,
                load_order: 5,
            },
        )
        .await
        .unwrap();
    }
}

pub(super) fn remove_data(target_id: &str, key: &str, force: bool) -> FrameworkRemoveData {
    FrameworkRemoveData {
        target_id: target_id.to_string(),
        key: key.to_string(),
        force,
    }
}

pub(super) fn hazard_remove_data(target_id: &str, hazard: &str) -> FrameworkHazardRemoveData {
    FrameworkHazardRemoveData {
        target_id: target_id.to_string(),
        hazard: hazard.to_string(),
    }
}

pub(super) fn install_data(target_id: &str, key: &str) -> FrameworkInstallData {
    FrameworkInstallData {
        target_id: target_id.to_string(),
        key: key.to_string(),
        mod_version_id: None,
        channel: None,
        dev: false,
        replace: false,
    }
}
