use std::sync::Arc;

use super::support::{install_data, FakeInstallSource, InstallFixture};
use crate::mods_framework_handlers::FrameworkInstallData;

#[tokio::test]
async fn a_fresh_ue4ss_install_deploys_and_switches_the_target_to_standard() {
    let mut fixture = InstallFixture::new().await;
    let target_id = fixture.client("none").await;

    let (reply, frames) = fixture.install(install_data(&target_id, "ue4ss")).await;

    assert_eq!(
        reply["mod_version_id"], "framework-ue4ss@2281fa31",
        "{reply:?}"
    );
    assert_eq!(reply["installed_new"], true, "{reply:?}");
    assert_eq!(reply["pending"], false, "{reply:?}");
    assert!(reply["apply"]["error"].is_null(), "{reply:?}");

    let root = fixture.root();
    assert!(root.join("Pal/Binaries/Win64/dwmapi.dll").is_file());
    assert!(root.join("Pal/Binaries/Win64/ue4ss/UE4SS.dll").is_file());
    let version =
        std::fs::read_to_string(root.join("Pal/Binaries/Win64/ue4ss/ue4ss.version")).unwrap();
    assert_eq!(version, "2281fa31");
    assert!(root
        .join("Pal/Binaries/Win64/ue4ss/Mods/Keybinds/Scripts/main.lua")
        .is_file());
    let mods_txt =
        std::fs::read_to_string(root.join("Pal/Binaries/Win64/ue4ss/Mods/mods.txt")).unwrap();
    assert!(
        mods_txt.starts_with("CheatManagerEnablerMod : 0"),
        "{mods_txt:?}"
    );

    let target = ps_db::mod_targets::get(&*fixture.env.app.driver, &target_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(target.ue4ss_mode, "standard");

    assert!(
        frames
            .iter()
            .any(|frame| frame["type"] == "mod_progress"
                && frame["data"]["stage"] == "downloading"),
        "{frames:?}"
    );
}

#[tokio::test]
async fn a_hand_installed_ue4ss_lets_palschema_install_and_promotes_the_stored_mode() {
    let mut fixture = InstallFixture::new().await;
    let target_id = fixture.client("none").await;
    let root = fixture.root();
    std::fs::write(
        root.join("Pal/Binaries/Win64/dwmapi.dll"),
        b"hand-installed",
    )
    .unwrap();

    let (reply, _) = fixture.install(install_data(&target_id, "palschema")).await;

    assert!(reply["apply"]["error"].is_null(), "{reply:?}");
    assert!(root
        .join("Pal/Binaries/Win64/ue4ss/Mods/PalSchema/dlls/main.dll")
        .is_file());
    let target = ps_db::mod_targets::get(&*fixture.env.app.driver, &target_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(target.ue4ss_mode, "standard");
}

#[tokio::test]
async fn downloading_progress_frames_only_fire_on_a_percentage_change() {
    let mut fixture = InstallFixture::with_source(Arc::new(FakeInstallSource {
        repeat_progress: true,
    }))
    .await;
    let target_id = fixture.client("none").await;

    let (reply, frames) = fixture.install(install_data(&target_id, "ue4ss")).await;

    assert!(reply["apply"]["error"].is_null(), "{reply:?}");
    let downloading_pcts: Vec<u64> = frames
        .iter()
        .filter(|frame| frame["type"] == "mod_progress" && frame["data"]["stage"] == "downloading")
        .map(|frame| frame["data"]["pct"].as_u64().unwrap())
        .collect();
    assert_eq!(
        downloading_pcts,
        vec![0, 10, 50, 90],
        "{downloading_pcts:?}"
    );
}

#[tokio::test]
async fn palschema_without_ue4ss_is_refused_and_writes_no_slot() {
    let mut fixture = InstallFixture::new().await;
    let target_id = fixture.client("none").await;

    let (reply, _) = fixture.install(install_data(&target_id, "palschema")).await;

    assert_eq!(reply["error"]["code"], "framework_required", "{reply:?}");
    let slot = ps_db::mod_profiles::framework_of(&*fixture.env.app.driver, &target_id, "palschema")
        .await
        .unwrap();
    assert!(slot.is_none(), "{slot:?}");
}

#[tokio::test]
async fn ue4ss_over_workshop_mode_is_a_framework_conflict() {
    let mut fixture = InstallFixture::new().await;
    let target_id = fixture.client("none").await;
    let root = fixture.root();
    std::fs::create_dir_all(root.join("Mods/NativeMods/UE4SS")).unwrap();
    std::fs::write(root.join("Mods/NativeMods/UE4SS/x.txt"), b"x").unwrap();

    let (reply, _) = fixture.install(install_data(&target_id, "ue4ss")).await;

    assert_eq!(reply["error"]["code"], "framework_conflict", "{reply:?}");
    assert_eq!(reply["error"]["detail"], "workshop", "{reply:?}");
}

#[tokio::test]
async fn an_occupied_destination_is_refused_then_replaced() {
    let mut fixture = InstallFixture::new().await;
    let target_id = fixture.client("none").await;
    let root = fixture.root();
    std::fs::write(root.join("Pal/Binaries/Win64/dwmapi.dll"), b"old").unwrap();

    let (first, _) = fixture.install(install_data(&target_id, "ue4ss")).await;
    assert_eq!(
        first["apply"]["error"]["code"], "unmanaged_occupant",
        "{first:?}"
    );
    let mod_version_id = first["mod_version_id"].as_str().unwrap().to_string();
    let slot = ps_db::mod_profiles::framework_of(&*fixture.env.app.driver, &target_id, "ue4ss")
        .await
        .unwrap();
    assert!(slot.is_some(), "the slot must survive a pending apply");

    let (second, _) = fixture
        .install(FrameworkInstallData {
            target_id: target_id.clone(),
            key: "ue4ss".to_string(),
            mod_version_id: Some(mod_version_id),
            channel: None,
            dev: false,
            replace: true,
        })
        .await;

    assert!(second["apply"]["error"].is_null(), "{second:?}");
    assert!(!second["apply"]["backup_dir"].is_null(), "{second:?}");
    let bytes = std::fs::read(root.join("Pal/Binaries/Win64/dwmapi.dll")).unwrap();
    assert_eq!(bytes, b"proxy");
}

#[tokio::test]
async fn a_version_of_another_mod_is_refused() {
    let mut fixture = InstallFixture::new().await;
    let target_id = fixture.client("none").await;
    let scratch = tempfile::tempdir().unwrap();
    std::fs::write(scratch.path().join("mod_P.pak"), b"pak").unwrap();
    let manifest = ps_core::mods::InstallManifest {
        folder_name: "CoolMod".to_string(),
        display_name: "CoolMod".to_string(),
        mod_type: ps_core::mods::ModType::Pak,
        version: "1.0".to_string(),
        routes: vec![ps_core::mods::FileRoute {
            archive_path: "mod_P.pak".to_string(),
            rel_path: "mod_P.pak".to_string(),
            kind: ps_core::mods::RouteKind::Pak,
        }],
        decisions: Vec::new(),
        platform_filtered: None,
        source: ps_core::mods::SourceHint::default(),
    };
    let stored = crate::services::mods::library::store(
        &*fixture.env.app.driver,
        &fixture.library,
        &crate::services::mods::library::StoreRequest {
            mod_id: "cool-mod",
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

    let (reply, _) = fixture
        .install(FrameworkInstallData {
            target_id: target_id.clone(),
            key: "ue4ss".to_string(),
            mod_version_id: Some(stored.version.id.clone()),
            channel: None,
            dev: false,
            replace: false,
        })
        .await;

    assert_eq!(reply["error"]["code"], "version_not_of_mod", "{reply:?}");
}

#[tokio::test]
async fn force_order_keeps_palschemas_enabled_marker() {
    let mut fixture = InstallFixture::new().await;
    let target_id = fixture.client("none").await;

    let (ue4ss_reply, _) = fixture.install(install_data(&target_id, "ue4ss")).await;
    assert!(ue4ss_reply["apply"]["error"].is_null(), "{ue4ss_reply:?}");

    let (palschema_reply, _) = fixture.install(install_data(&target_id, "palschema")).await;
    assert!(
        palschema_reply["apply"]["error"].is_null(),
        "{palschema_reply:?}"
    );

    let db = &*fixture.env.app.driver;
    ps_db::mod_profiles::set_options(db, &format!("{target_id}/default"), "mods_txt", true, false)
        .await
        .unwrap();

    let target = ps_db::mod_targets::get(db, &target_id)
        .await
        .unwrap()
        .unwrap();
    let _ = crate::mods_handlers::run_apply(
        &fixture.services,
        &fixture.library,
        db,
        &fixture.env.emitter,
        &target,
        &[],
        false,
    )
    .await;

    let root = fixture.root();
    assert!(root
        .join("Pal/Binaries/Win64/ue4ss/Mods/PalSchema/enabled.txt")
        .is_file());
}
