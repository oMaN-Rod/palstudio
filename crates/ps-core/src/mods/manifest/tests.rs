use super::*;
use crate::mods::{Decision, ModType, Platform, RouteKind, TargetKind};

fn entries(items: &[&str]) -> Vec<ArchiveEntry> {
    items
        .iter()
        .map(|p| ArchiveEntry {
            path: p.to_string(),
            size: 1,
        })
        .collect()
}

fn input<'a>(entries: &'a [ArchiveEntry], name: &'a str) -> AnalyzeInput<'a> {
    AnalyzeInput {
        entries,
        archive_name: name,
        target_platform: Platform::Win64,
        target_kind: TargetKind::Client,
        modinfo: None,
        workshop_info: None,
        custom_name: None,
    }
}

fn route<'a>(m: &'a InstallManifest, archive_path: &str) -> &'a FileRoute {
    m.routes
        .iter()
        .find(|r| r.archive_path == archive_path)
        .unwrap_or_else(|| panic!("no route for {archive_path}: {:?}", m.routes))
}

#[test]
fn plain_ue4ss_mod_keeps_folder() {
    let e = entries(&[
        "CoolMod/Scripts/main.lua",
        "CoolMod/enabled.txt",
        "CoolMod/readme.md",
    ]);
    let m = build_manifest(&input(&e, "CoolMod.zip"));
    assert_eq!(m.mod_type, ModType::Ue4ss);
    assert_eq!(m.folder_name, "CoolMod");
    assert_eq!(
        route(&m, "CoolMod/Scripts/main.lua").rel_path,
        "CoolMod/Scripts/main.lua"
    );
    assert_eq!(route(&m, "CoolMod/Scripts/main.lua").kind, RouteKind::Ue4ss);
    assert_eq!(
        route(&m, "CoolMod/enabled.txt").rel_path,
        "CoolMod/enabled.txt"
    );
    assert_eq!(route(&m, "CoolMod/readme.md").rel_path, "CoolMod/readme.md");
    assert!(m.decisions.is_empty());
}

#[test]
fn nested_same_name_folder_is_not_flattened() {
    let e = entries(&[
        "CoolMod/Scripts/CoolMod/util.lua",
        "CoolMod/Scripts/main.lua",
    ]);
    let m = build_manifest(&input(&e, "x.zip"));
    assert_eq!(
        route(&m, "CoolMod/Scripts/CoolMod/util.lua").rel_path,
        "CoolMod/Scripts/CoolMod/util.lua"
    );
}

#[test]
fn wrapper_dirs_and_ue4ss_mods_prefix_are_stripped() {
    let e = entries(&["(Steam)/UE4SS Mods Folder/ue4ss/Mods/CoolMod/Scripts/main.lua"]);
    let m = build_manifest(&input(&e, "x.zip"));
    assert_eq!(m.folder_name, "CoolMod");
    assert_eq!(
        route(
            &m,
            "(Steam)/UE4SS Mods Folder/ue4ss/Mods/CoolMod/Scripts/main.lua"
        )
        .rel_path,
        "CoolMod/Scripts/main.lua"
    );
}

#[test]
fn full_game_tree_routes_by_game_relative_subpath() {
    let e = entries(&["Palworld/Pal/Binaries/Win64/ue4ss/Mods/CoolMod/Scripts/main.lua"]);
    let mut i = input(&e, "x.zip");
    i.target_platform = Platform::WinGdk;
    let m = build_manifest(&i);
    let r = route(
        &m,
        "Palworld/Pal/Binaries/Win64/ue4ss/Mods/CoolMod/Scripts/main.lua",
    );
    assert_eq!(r.kind, RouteKind::Passthrough);
    assert_eq!(
        r.rel_path,
        "Pal/Binaries/WinGDK/ue4ss/Mods/CoolMod/Scripts/main.lua"
    );
}

#[test]
fn dual_platform_archive_keeps_only_target_side() {
    let e = entries(&[
        "(Steam)/Cool_P.pak",
        "(Xbox)/Cool_P.pak",
        "(Xbox)/Cool_P.utoc",
        "(Xbox)/Cool_P.ucas",
    ]);
    let m = build_manifest(&input(&e, "Cool 100 2 2026-01-01T00-00Z abc.zip"));
    assert_eq!(m.platform_filtered, Some(Platform::Win64));
    assert_eq!(m.routes.len(), 1);
    assert_eq!(m.routes[0].archive_path, "(Steam)/Cool_P.pak");
    assert_eq!(m.source.nexus_mod_id, Some(100));
    assert_eq!(m.source.nexus_file_id.as_deref(), Some("2"));
}

#[test]
fn a_custom_name_changes_only_the_display_name() {
    use crate::mods::ids::{mod_id, ModIdInput};

    for (items, archive) in [
        (
            &["QualityOfLife/Scripts/main.lua"][..],
            "Quality Of Life.zip",
        ),
        (&["main.lua", "config.lua"][..], "Cool Mod.zip"),
    ] {
        let e = entries(items);
        let plain = build_manifest(&input(&e, archive));
        let mut named_input = input(&e, archive);
        named_input.custom_name = Some("My Renamed Mod");
        let named = build_manifest(&named_input);

        assert_eq!(named.display_name, "My Renamed Mod");
        assert_eq!(named.folder_name, plain.folder_name);
        assert_eq!(named.routes, plain.routes);
        let id = |m: &InstallManifest| {
            mod_id(&ModIdInput::Local {
                folder: &m.folder_name,
                mod_type: m.mod_type,
            })
        };
        assert_eq!(id(&named), id(&plain));
    }
}

#[test]
fn bare_root_lua_is_wrapped_into_scripts_unless_config_like() {
    let e = entries(&["main.lua", "config.lua"]);
    let m = build_manifest(&input(&e, "Cool Mod.zip"));
    assert_eq!(m.folder_name, "Cool Mod");
    assert_eq!(route(&m, "main.lua").rel_path, "Cool Mod/Scripts/main.lua");
    assert_eq!(route(&m, "config.lua").rel_path, "Cool Mod/config.lua");
}

#[test]
fn palschema_numeric_prefix_is_kept_and_schema_dirs_get_folder() {
    let e = entries(&["000_Foo/pals/a.json"]);
    let m = build_manifest(&input(&e, "x.zip"));
    assert_eq!(m.mod_type, ModType::PalSchema);
    assert_eq!(
        route(&m, "000_Foo/pals/a.json").rel_path,
        "000_Foo/pals/a.json"
    );
    let e = entries(&["pals/a.json", "translations/en.json"]);
    let m = build_manifest(&input(&e, "Schema Thing.zip"));
    assert_eq!(
        route(&m, "pals/a.json").rel_path,
        "Schema Thing/pals/a.json"
    );
}

#[test]
fn dlls_only_is_ue4ss() {
    let e = entries(&["CppMod/dlls/main.dll"]);
    let m = build_manifest(&input(&e, "x.zip"));
    assert_eq!(m.mod_type, ModType::Ue4ss);
    assert_eq!(
        route(&m, "CppMod/dlls/main.dll").rel_path,
        "CppMod/dlls/main.dll"
    );
}

#[test]
fn the_amity_package_installs_as_a_ue4ss_mod_in_its_own_folder() {
    let e = entries(&[
        "PSAmity/dlls/main.dll",
        "PSAmity/enabled.txt",
        "PSAmity/PSAmity.ini",
        "PSAmity/THIRD_PARTY_NOTICES.md",
    ]);
    let m = build_manifest(&input(&e, "PSAmity-UE4SS-0.3.1.zip"));
    assert_eq!(m.mod_type, ModType::Ue4ss);
    assert_eq!(
        route(&m, "PSAmity/dlls/main.dll").rel_path,
        "PSAmity/dlls/main.dll"
    );
}

#[test]
fn paks_get_destination_decision_and_companions_follow() {
    let e = entries(&[
        "Cool_P.pak",
        "Cool_P.utoc",
        "Cool_P.ucas",
        "screenshot.png",
        "readme.txt",
    ]);
    let m = build_manifest(&input(&e, "x.zip"));
    assert_eq!(m.mod_type, ModType::Pak);
    assert_eq!(m.routes.len(), 3);
    assert_eq!(route(&m, "Cool_P.utoc").kind, RouteKind::Pak);
    assert_eq!(route(&m, "Cool_P.utoc").rel_path, "Cool_P.utoc");
    assert!(
        matches!(m.decisions[0], Decision::PakDestination { ref file, default: RouteKind::Pak } if file == "Cool_P.pak")
    );
}

#[test]
fn a_paks_folder_alone_does_not_make_a_pak_schema_owned() {
    let e = entries(&["MyMod/Paks/Cool_P.pak"]);
    let m = build_manifest(&input(&e, "x.zip"));
    assert_eq!(m.mod_type, ModType::Pak);
    assert_eq!(route(&m, "MyMod/Paks/Cool_P.pak").kind, RouteKind::Pak);
    assert_eq!(route(&m, "MyMod/Paks/Cool_P.pak").rel_path, "Cool_P.pak");
    assert!(matches!(m.decisions[0], Decision::PakDestination { .. }));
}

#[test]
fn a_resources_folder_alone_stays_with_its_ue4ss_mod() {
    let e = entries(&["CoolMod/Scripts/main.lua", "CoolMod/resources/icon.png"]);
    let m = build_manifest(&input(&e, "x.zip"));
    assert_eq!(
        route(&m, "CoolMod/resources/icon.png").kind,
        RouteKind::Ue4ss
    );
    assert_eq!(
        route(&m, "CoolMod/resources/icon.png").rel_path,
        "CoolMod/resources/icon.png"
    );
}

#[test]
fn logicmods_folder_routes_pak_without_decision() {
    let e = entries(&["LogicMods/Cool_P.pak"]);
    let m = build_manifest(&input(&e, "x.zip"));
    assert_eq!(route(&m, "LogicMods/Cool_P.pak").kind, RouteKind::LogicMods);
    assert!(m.decisions.is_empty());
}

#[test]
fn multiple_ue4ss_roots_are_kept_and_flagged() {
    let e = entries(&[
        "Bundle/ModA/Scripts/main.lua",
        "Bundle/ModB/Scripts/main.lua",
    ]);
    let m = build_manifest(&input(&e, "x.zip"));
    assert_eq!(
        route(&m, "Bundle/ModA/Scripts/main.lua").rel_path,
        "ModA/Scripts/main.lua"
    );
    assert_eq!(
        route(&m, "Bundle/ModB/Scripts/main.lua").rel_path,
        "ModB/Scripts/main.lua"
    );
    assert!(m
        .decisions
        .iter()
        .any(|d| matches!(d, Decision::MultipleUe4ssRoots { roots } if roots.len() == 2)));
}

#[test]
fn hybrid_routes_each_component_and_names_by_ue4ss_root() {
    let e = entries(&[
        "Pack/CoolMod/Scripts/main.lua",
        "Pack/SchemaPart/pals/a.json",
        "Pack/Cool_P.pak",
    ]);
    let m = build_manifest(&input(&e, "x.zip"));
    assert_eq!(m.mod_type, ModType::Hybrid);
    assert_eq!(m.folder_name, "CoolMod");
    assert_eq!(
        route(&m, "Pack/SchemaPart/pals/a.json").kind,
        RouteKind::PalSchema
    );
    assert_eq!(
        route(&m, "Pack/SchemaPart/pals/a.json").rel_path,
        "SchemaPart/pals/a.json"
    );
    assert_eq!(route(&m, "Pack/Cool_P.pak").kind, RouteKind::Pak);
}

#[test]
fn modinfo_routes_override_heuristics() {
    let mi = crate::mods::parse_modinfo(
        r#"{"name":"Declared","routes":[{"path":"stuff/thing.bin","kind":"ue4ss"}]}"#,
    )
    .unwrap();
    let e = entries(&["stuff/thing.bin", "modinfo.json"]);
    let mut i = input(&e, "x.zip");
    i.modinfo = Some(&mi);
    let m = build_manifest(&i);
    assert_eq!(m.folder_name, "Declared");
    assert_eq!(route(&m, "stuff/thing.bin").kind, RouteKind::Ue4ss);
    assert_eq!(
        route(&m, "stuff/thing.bin").rel_path,
        "Declared/stuff/thing.bin"
    );
}

#[test]
fn modinfo_cannot_declare_framework_only_kinds() {
    let mi = crate::mods::parse_modinfo(
        r#"{"name":"Sneaky","routes":[{"path":"dwmapi.dll","kind":"binaries"},{"path":"UE4SS.dll","kind":"ue4sscore"}]}"#,
    )
    .unwrap();
    let e = entries(&["dwmapi.dll", "UE4SS.dll", "modinfo.json"]);
    let mut i = input(&e, "x.zip");
    i.modinfo = Some(&mi);
    let m = build_manifest(&i);
    assert!(
        m.routes
            .iter()
            .all(|r| !matches!(r.kind, RouteKind::Binaries | RouteKind::Ue4ssCore)),
        "{:?}",
        m.routes
    );
}

#[test]
fn workshop_package_routes_whole_package_under_package_name() {
    let wi = crate::mods::parse_workshop_info(
        r#"{"PackageName":"CoolPkg","ModName":"Cool","Version":"3"}"#,
    )
    .unwrap();
    let e = entries(&["CoolPkg/Info.json", "CoolPkg/Mods/Cool/Scripts/main.lua"]);
    let mut i = input(&e, "x.zip");
    i.workshop_info = Some(&wi);
    let m = build_manifest(&i);
    assert_eq!(m.mod_type, ModType::Workshop);
    assert_eq!(m.folder_name, "CoolPkg");
    assert_eq!(m.version, "3");
    assert_eq!(route(&m, "CoolPkg/Info.json").kind, RouteKind::Workshop);
    assert_eq!(route(&m, "CoolPkg/Info.json").rel_path, "CoolPkg/Info.json");
    assert_eq!(
        route(&m, "CoolPkg/Mods/Cool/Scripts/main.lua").rel_path,
        "CoolPkg/Mods/Cool/Scripts/main.lua"
    );
}

#[test]
fn a_workshop_package_records_whether_any_install_rule_is_for_a_server() {
    let e = entries(&["CoolPkg/Info.json", "CoolPkg/Mods/Cool/Scripts/main.lua"]);
    let server_capable = |json: &str| {
        let wi = crate::mods::parse_workshop_info(json).unwrap();
        let mut i = input(&e, "x.zip");
        i.workshop_info = Some(&wi);
        build_manifest(&i).source.server_capable
    };
    assert_eq!(
        server_capable(r#"{"PackageName":"CoolPkg","InstallRule":[{"Type":"Lua"}]}"#),
        Some(false)
    );
    assert_eq!(
        server_capable(
            r#"{"PackageName":"CoolPkg","InstallRule":[{"Type":"UE4SS"},{"Type":"UE4SS","IsServer":true}]}"#
        ),
        Some(true)
    );
    assert_eq!(server_capable(r#"{"PackageName":"CoolPkg"}"#), Some(false));

    let plain = entries(&["CoolMod/Scripts/main.lua"]);
    assert_eq!(
        build_manifest(&input(&plain, "x.zip"))
            .source
            .server_capable,
        None
    );
}

#[test]
fn a_declared_pak_route_survives_a_documentation_extension() {
    let mi = crate::mods::parse_modinfo(
        r#"{"name":"Declared","routes":[{"path":"Art/Map_P.png","kind":"pak"}]}"#,
    )
    .unwrap();
    let e = entries(&["Art/Map_P.png"]);
    let mut i = input(&e, "x.zip");
    i.modinfo = Some(&mi);
    let m = build_manifest(&i);
    assert_eq!(route(&m, "Art/Map_P.png").kind, RouteKind::Pak);
    assert_eq!(route(&m, "Art/Map_P.png").rel_path, "Map_P.png");
}

#[test]
fn an_undecided_archive_takes_the_type_of_its_declared_routes() {
    let mi = crate::mods::parse_modinfo(
        r#"{"name":"Declared","routes":[{"path":"stuff/thing.bin","kind":"ue4ss"}]}"#,
    )
    .unwrap();
    let e = entries(&["stuff/thing.bin", "modinfo.json"]);
    let mut i = input(&e, "x.zip");
    i.modinfo = Some(&mi);
    let m = build_manifest(&i);
    assert_eq!(m.mod_type, ModType::Ue4ss);
}

#[test]
fn an_undecided_archive_of_declared_paks_is_a_pak_mod() {
    let mi = crate::mods::parse_modinfo(
        r#"{"name":"Declared","routes":[{"path":"stuff/thing.bin","kind":"pak"}]}"#,
    )
    .unwrap();
    let e = entries(&["stuff/thing.bin", "modinfo.json"]);
    let mut i = input(&e, "x.zip");
    i.modinfo = Some(&mi);
    let m = build_manifest(&i);
    assert_eq!(m.mod_type, ModType::Pak);
}

#[test]
fn an_archive_with_nothing_to_install_always_says_so() {
    let e = entries(&["readme.md", "shot.png"]);
    let m = build_manifest(&input(&e, "x.zip"));
    assert!(m.routes.is_empty());
    assert!(!m.decisions.is_empty());
}

#[test]
fn a_game_tree_archive_cannot_reach_the_games_own_pak_containers() {
    let e = entries(&[
        "Palworld/Pal/Content/Paks/Pal-WindowsNoEditor.pak",
        "Palworld/Pal/Content/Paks/~mods/Cool_P.pak",
    ]);
    let m = build_manifest(&input(&e, "x.zip"));
    assert_eq!(m.routes.len(), 1);
    assert_eq!(
        m.routes[0].archive_path,
        "Palworld/Pal/Content/Paks/~mods/Cool_P.pak"
    );
    assert!(m.decisions.iter().any(|d| matches!(
        d,
        Decision::UnplacedFiles { files }
            if files == &vec!["Palworld/Pal/Content/Paks/Pal-WindowsNoEditor.pak".to_string()]
    )));
}

#[test]
fn a_game_tree_archive_cannot_target_the_executable() {
    let e = entries(&[
        "Palworld/Pal/Binaries/Win64/Palworld-Win64-Shipping.exe",
        "Palworld/Pal/Binaries/Win64/ue4ss/Mods/CoolMod/Scripts/main.lua",
    ]);
    let m = build_manifest(&input(&e, "x.zip"));
    assert_eq!(m.routes.len(), 1);
    assert_eq!(
        m.routes[0].archive_path,
        "Palworld/Pal/Binaries/Win64/ue4ss/Mods/CoolMod/Scripts/main.lua"
    );
    assert!(m
        .decisions
        .iter()
        .any(|d| matches!(d, Decision::UnplacedFiles { .. })));
}

#[test]
fn traversal_entries_are_never_routed() {
    for entry in [
        "../../../../Windows/Temp/x.lua",
        "a/../../x.lua",
        "..\\..\\x.lua",
        "/abs/x.lua",
        "CoolMod/Scripts/.. ",
        "CoolMod/Scripts/....",
        "CoolMod/Scripts/x.lua.",
    ] {
        let e = entries(&[entry]);
        let m = build_manifest(&input(&e, "x.zip"));
        assert!(
            m.routes.iter().all(|r| is_contained(&r.rel_path)),
            "{entry}: {:?}",
            m.routes
        );
    }
}

#[test]
fn a_workshop_package_cannot_name_a_parent_directory() {
    let wi =
        crate::mods::parse_workshop_info(r#"{"PackageName":"..","ModName":"Evil"}"#).unwrap();
    let e = entries(&["../Info.json", "../evil.lua"]);
    let mut i = input(&e, "x.zip");
    i.workshop_info = Some(&wi);
    let m = build_manifest(&i);
    assert!(
        m.routes.iter().all(|r| is_contained(&r.rel_path)),
        "{:?}",
        m.routes
    );
}

#[test]
fn unrecognised_archive_is_unplaced() {
    // `notes.txt` at the archive root is documentation and is dropped silently;
    // `data.bin` has nowhere to go.
    let e = entries(&["data.bin", "notes.txt"]);
    let m = build_manifest(&input(&e, "x.zip"));
    assert!(m.routes.is_empty());
    assert!(
        matches!(&m.decisions[0], Decision::UnplacedFiles { files } if files == &vec!["data.bin".to_string()])
    );
}
