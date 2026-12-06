use serde_json::json;

use super::support::{install_data, remove_data, InstallFixture};

#[tokio::test]
async fn ue4ss_dependents_block_removal_then_force_removes_it() {
    let mut fixture = InstallFixture::new().await;
    let target_id = fixture.client("none").await;
    let (ue4ss_reply, _) = fixture.install(install_data(&target_id, "ue4ss")).await;
    assert!(ue4ss_reply["apply"]["error"].is_null(), "{ue4ss_reply:?}");
    let (palschema_reply, _) = fixture.install(install_data(&target_id, "palschema")).await;
    assert!(
        palschema_reply["apply"]["error"].is_null(),
        "{palschema_reply:?}"
    );

    let blocked = fixture
        .remove(remove_data(&target_id, "ue4ss", false))
        .await;
    assert_eq!(
        blocked["error"]["code"], "framework_required",
        "{blocked:?}"
    );
    assert_eq!(
        blocked["error"]["dependents"],
        json!(["palschema"]),
        "{blocked:?}"
    );
    let slot = ps_db::mod_profiles::framework_of(&*fixture.env.app.driver, &target_id, "ue4ss")
        .await
        .unwrap();
    assert!(slot.is_some(), "the slot must survive a blocked removal");

    let removed = fixture.remove(remove_data(&target_id, "ue4ss", true)).await;
    assert_eq!(removed["removed"], true, "{removed:?}");
    assert_eq!(removed["also_removed"], json!(["palschema"]), "{removed:?}");
    assert!(removed["apply"]["error"].is_null(), "{removed:?}");

    let root = fixture.root();
    assert!(!root.join("Pal/Binaries/Win64/dwmapi.dll").exists());
    assert!(!root.join("Pal/Binaries/Win64/ue4ss/UE4SS.dll").exists());
    let palschema_slot =
        ps_db::mod_profiles::framework_of(&*fixture.env.app.driver, &target_id, "palschema")
            .await
            .unwrap();
    assert!(palschema_slot.is_none(), "{palschema_slot:?}");
    let target = ps_db::mod_targets::get(&*fixture.env.app.driver, &target_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(target.ue4ss_mode, "none");

    let db = &*fixture.env.app.driver;
    let reapplied = crate::mods_handlers::run_apply(
        &fixture.services,
        &fixture.library,
        db,
        &fixture.env.emitter,
        &target,
        &[],
        false,
    )
    .await;
    assert!(reapplied["error"].is_null(), "{reapplied:?}");
}

#[tokio::test]
async fn ue4ss_removal_dependents_include_enabled_logicmods() {
    let mut fixture = InstallFixture::new().await;
    let target_id = fixture.client("none").await;
    let (ue4ss_reply, _) = fixture.install(install_data(&target_id, "ue4ss")).await;
    assert!(ue4ss_reply["apply"]["error"].is_null(), "{ue4ss_reply:?}");

    let scratch = tempfile::tempdir().unwrap();
    std::fs::write(scratch.path().join("mod_P.pak"), b"x").unwrap();
    let manifest = ps_core::mods::InstallManifest {
        folder_name: "LogicPack".to_string(),
        display_name: "LogicPack".to_string(),
        mod_type: ps_core::mods::ModType::LogicMods,
        version: "1.0".to_string(),
        routes: vec![ps_core::mods::FileRoute {
            archive_path: "mod_P.pak".to_string(),
            rel_path: "mod_P.pak".to_string(),
            kind: ps_core::mods::RouteKind::LogicMods,
        }],
        decisions: Vec::new(),
        platform_filtered: None,
        source: ps_core::mods::SourceHint::default(),
    };
    let db = &*fixture.env.app.driver;
    crate::services::mods::library::store(
        db,
        &fixture.library,
        &crate::services::mods::library::StoreRequest {
            mod_id: "cool-logicmod",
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
            mod_id: "cool-logicmod".to_string(),
            mod_version_id: None,
            enabled: true,
            load_order: 5,
        },
    )
    .await
    .unwrap();

    let blocked = fixture
        .remove(remove_data(&target_id, "ue4ss", false))
        .await;

    assert_eq!(
        blocked["error"]["code"], "framework_required",
        "{blocked:?}"
    );
    let dependents = blocked["error"]["dependents"].as_array().unwrap();
    assert!(
        dependents
            .iter()
            .any(|dependent| dependent == "cool-logicmod"),
        "{blocked:?}"
    );
}

#[tokio::test]
async fn palschema_dependents_block_removal() {
    let mut fixture = InstallFixture::new().await;
    let target_id = fixture.client("none").await;
    let (ue4ss_reply, _) = fixture.install(install_data(&target_id, "ue4ss")).await;
    assert!(ue4ss_reply["apply"]["error"].is_null(), "{ue4ss_reply:?}");
    let (palschema_reply, _) = fixture.install(install_data(&target_id, "palschema")).await;
    assert!(
        palschema_reply["apply"]["error"].is_null(),
        "{palschema_reply:?}"
    );
    fixture
        .add_palschema_mod(&target_id, "cool-palschema-mod")
        .await;

    let blocked = fixture
        .remove(remove_data(&target_id, "palschema", false))
        .await;

    assert_eq!(
        blocked["error"]["code"], "framework_required",
        "{blocked:?}"
    );
    let dependents = blocked["error"]["dependents"].as_array().unwrap();
    assert!(
        dependents
            .iter()
            .any(|dependent| dependent == "cool-palschema-mod"),
        "{blocked:?}"
    );
}

#[tokio::test]
async fn removing_an_uninstalled_framework_is_refused() {
    let mut fixture = InstallFixture::new().await;
    let target_id = fixture.client("none").await;

    let reply = fixture
        .remove(remove_data(&target_id, "amity", false))
        .await;

    assert_eq!(
        reply["error"]["code"], "framework_not_installed",
        "{reply:?}"
    );
}
