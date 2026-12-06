use crate::services::mods::deploy;

use super::support::{hazard_remove_data, install_data, InstallFixture};

#[tokio::test]
async fn the_workshop_proxy_dll_hazard_is_moved_to_a_backup_set() {
    let mut fixture = InstallFixture::new().await;
    let target_id = fixture.client("none").await;
    let root = fixture.root();
    std::fs::create_dir_all(root.join("Mods/NativeMods/UE4SS")).unwrap();
    std::fs::write(root.join("Mods/NativeMods/UE4SS/x.txt"), b"x").unwrap();
    std::fs::write(
        root.join("Mods/PalModSettings.ini"),
        b"[PalModSettings]\nbGlobalEnableMod=True\nActiveModList=UE4SS\n",
    )
    .unwrap();
    std::fs::write(root.join("Pal/Binaries/Win64/dwmapi.dll"), b"x").unwrap();

    let reply = fixture
        .hazard_remove(hazard_remove_data(&target_id, "workshop_proxy_dll"))
        .await;

    assert!(reply["error"].is_null(), "{reply:?}");
    let moved = reply["moved"].as_array().unwrap();
    assert_eq!(moved.len(), 1, "{reply:?}");
    assert!(
        moved[0].as_str().unwrap().ends_with("dwmapi.dll"),
        "{reply:?}"
    );
    assert!(!root.join("Pal/Binaries/Win64/dwmapi.dll").exists());
    let backup_dir = reply["backup_dir"].as_str().unwrap();
    assert!(
        std::path::Path::new(backup_dir)
            .join("index.json")
            .is_file(),
        "{reply:?}"
    );

    let repeat = fixture
        .hazard_remove(hazard_remove_data(&target_id, "workshop_proxy_dll"))
        .await;
    assert_eq!(repeat["error"]["code"], "hazard_not_found", "{repeat:?}");
}

#[tokio::test]
async fn a_managed_ue4ss_dwmapi_is_excluded_from_the_workshop_proxy_hazard() {
    let mut fixture = InstallFixture::new().await;
    let target_id = fixture.client("none").await;
    let (ue4ss_reply, _) = fixture.install(install_data(&target_id, "ue4ss")).await;
    assert!(ue4ss_reply["apply"]["error"].is_null(), "{ue4ss_reply:?}");

    let root = fixture.root();
    std::fs::create_dir_all(root.join("Mods/NativeMods/UE4SS")).unwrap();
    std::fs::write(root.join("Mods/NativeMods/UE4SS/x.txt"), b"x").unwrap();
    std::fs::write(
        root.join("Mods/PalModSettings.ini"),
        b"[PalModSettings]\nbGlobalEnableMod=True\nActiveModList=UE4SS\n",
    )
    .unwrap();

    let reply = fixture
        .hazard_remove(hazard_remove_data(&target_id, "workshop_proxy_dll"))
        .await;

    assert_eq!(reply["error"]["code"], "hazard_not_found", "{reply:?}");
    assert!(
        root.join("Pal/Binaries/Win64/dwmapi.dll").is_file(),
        "the managed dll must stay in place"
    );
}

#[tokio::test]
async fn the_legacy_amity_folder_hazard_moves_every_file_and_removes_itself() {
    let mut fixture = InstallFixture::new().await;
    let target_id = fixture.client("none").await;
    let root = fixture.root();
    std::fs::write(root.join("Pal/Binaries/Win64/dwmapi.dll"), b"x").unwrap();
    let legacy = root.join("Pal/Binaries/Win64/ue4ss/Mods/PSPAmity");
    std::fs::create_dir_all(legacy.join("dlls")).unwrap();
    std::fs::write(legacy.join("dlls/main.dll"), b"x").unwrap();
    std::fs::write(legacy.join("PSPAmity.ini"), b"x").unwrap();

    let reply = fixture
        .hazard_remove(hazard_remove_data(&target_id, "amity_legacy_folder"))
        .await;

    assert!(reply["error"].is_null(), "{reply:?}");
    let moved = reply["moved"].as_array().unwrap();
    assert_eq!(moved.len(), 2, "{reply:?}");
    assert!(!legacy.exists(), "the legacy folder must be gone");
}

#[tokio::test]
async fn a_symlinked_legacy_amity_folder_is_not_removed_as_a_hazard() {
    let mut fixture = InstallFixture::new().await;
    let target_id = fixture.client("none").await;
    let root = fixture.root();
    std::fs::write(root.join("Pal/Binaries/Win64/dwmapi.dll"), b"x").unwrap();
    let mods_dir = root.join("Pal/Binaries/Win64/ue4ss/Mods");
    std::fs::create_dir_all(&mods_dir).unwrap();
    let outside = fixture.env._scratch.path().join("outside-amity");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("main.dll"), b"x").unwrap();
    let link = mods_dir.join("PSPAmity");
    #[cfg(windows)]
    let created = std::os::windows::fs::symlink_dir(&outside, &link).is_ok();
    #[cfg(unix)]
    let created = std::os::unix::fs::symlink(&outside, &link).is_ok();
    if !created {
        eprintln!("skipping: could not create a symlink in this environment");
        return;
    }

    let reply = fixture
        .hazard_remove(hazard_remove_data(&target_id, "amity_legacy_folder"))
        .await;

    assert_eq!(reply["error"]["code"], "hazard_not_found", "{reply:?}");
    assert!(outside.join("main.dll").exists(), "{reply:?}");
    assert!(link.exists(), "the symlink itself must be untouched");
}

#[tokio::test]
async fn legacy_folder_cleanup_removes_only_empty_directories() {
    let mut fixture = InstallFixture::new().await;
    let target_id = fixture.client("none").await;
    let root = fixture.root();
    std::fs::write(root.join("Pal/Binaries/Win64/dwmapi.dll"), b"x").unwrap();
    let legacy = root.join("Pal/Binaries/Win64/ue4ss/Mods/PSPAmity");
    std::fs::create_dir_all(legacy.join("dlls")).unwrap();
    std::fs::write(legacy.join("dlls/main.dll"), b"x").unwrap();
    std::fs::create_dir_all(legacy.join("leftover")).unwrap();
    let survivor_target = fixture.env._scratch.path().join("outside-file.txt");
    std::fs::write(&survivor_target, b"kept").unwrap();
    let survivor_link = legacy.join("leftover/kept.txt");
    #[cfg(windows)]
    let linked = std::os::windows::fs::symlink_file(&survivor_target, &survivor_link).is_ok();
    #[cfg(unix)]
    let linked = std::os::unix::fs::symlink(&survivor_target, &survivor_link).is_ok();
    if !linked {
        eprintln!("skipping: could not create a symlink in this environment");
        return;
    }

    let reply = fixture
        .hazard_remove(hazard_remove_data(&target_id, "amity_legacy_folder"))
        .await;

    assert!(reply["error"].is_null(), "{reply:?}");
    assert!(
        legacy.exists(),
        "the legacy root must survive a non-empty child"
    );
    assert!(
        legacy.join("leftover").exists(),
        "a directory holding a symlink must survive"
    );
    assert!(
        survivor_link.exists(),
        "the symlink itself must never be moved or deleted"
    );
    assert!(
        !legacy.join("dlls").exists(),
        "an emptied directory must be removed"
    );
}

#[tokio::test]
async fn a_locked_target_refuses_hazard_removal() {
    let mut fixture = InstallFixture::new().await;
    let target_id = fixture.client("none").await;
    let root = fixture.root();
    std::fs::write(root.join("Pal/Binaries/Win64/dwmapi.dll"), b"x").unwrap();
    let legacy = root.join("Pal/Binaries/Win64/ue4ss/Mods/PSPAmity");
    std::fs::create_dir_all(&legacy).unwrap();
    std::fs::write(legacy.join("main.dll"), b"x").unwrap();
    let target = ps_db::mod_targets::get(&*fixture.env.app.driver, &target_id)
        .await
        .unwrap()
        .unwrap();
    let _guard = deploy::try_lock_target(&fixture.library, &target).unwrap();

    let reply = fixture
        .hazard_remove(hazard_remove_data(&target_id, "amity_legacy_folder"))
        .await;

    assert_eq!(reply["error"]["code"], "apply_in_progress", "{reply:?}");
}

#[tokio::test]
async fn an_unknown_hazard_is_invalid() {
    let mut fixture = InstallFixture::new().await;
    let target_id = fixture.client("none").await;

    let reply = fixture
        .hazard_remove(hazard_remove_data(&target_id, "ue4ss_dual_instance"))
        .await;

    assert_eq!(reply["error"]["code"], "invalid_hazard", "{reply:?}");
}
