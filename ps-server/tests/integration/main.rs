//! Every integration test of this crate, built as ONE test binary.
//!
//! Each `tests/*.rs` file used to be its own test crate, and each one linked a
//! full copy of `ps-server` and its dependency graph: that link step, repeated
//! per file, dominated `cargo test` build time and target/ size. The files are
//! pulled in below with `#[path]`; the shared `common` helpers are compiled once
//! here and each file reaches them with `use crate::common;`.
//!
//! Adding a test file: add a `#[path]` line here (CI fails on a forgotten one:
//! see `every_test_file_is_wired_in` at the bottom). Run one file's tests with
//! `cargo test -p ps-server --test integration <file_stem>::`.
//!
//! Kept as separate binaries (own process) in Cargo.toml:
//! - `bridge_client`: mutates PS_BRIDGE_* env vars
//! - `bridge_handlers_ws`: BridgeEnvGuard (env vars)
//! - `bridge_instances_ws`: BridgeEnvGuard (env vars)
//! - `desktop_convert_extract`: GamepassEnvGuard (env vars)
//! - `mods_upload_ws`: mutates the upload-sweep env var
//! - `mods_verification`: BridgeEnvGuard (env vars)
//! - `mods_verification_ws`: BridgeEnvGuard (env vars)
//! - `mods_worlds_ws`: GamepassEnvGuard (env vars)
//! - `phase4_ws`: GamepassEnvGuard (env vars)
//! - `signal_armed`: mutates signal broker env vars
//! - `signal_manager_ws`: mutates signal env vars
//! - `wire_contract`: the documented WS protocol guard, run by name

// Shared helpers, compiled ONCE for the whole binary: the files below
// reach them with `use crate::common;` (the separate [[test]] binaries in
// Cargo.toml still declare their own `mod common;`).
#[path = "../common/mod.rs"]
mod common;

#[path = "../api_convert.rs"]
mod api_convert;
#[path = "../blueprint_ws.rs"]
mod blueprint_ws;
#[path = "../breeding_save_mode.rs"]
mod breeding_save_mode;
#[path = "../bridge_protocol.rs"]
mod bridge_protocol;
#[path = "../desktop_config.rs"]
mod desktop_config;
#[path = "../desktop_convert_select.rs"]
mod desktop_convert_select;
#[path = "../desktop_editor_save.rs"]
mod desktop_editor_save;
#[path = "../desktop_open_folder.rs"]
mod desktop_open_folder;
#[path = "../desktop_overview_export.rs"]
mod desktop_overview_export;
#[path = "../desktop_presets.rs"]
mod desktop_presets;
#[path = "../desktop_select_save.rs"]
mod desktop_select_save;
#[path = "../desktop_transfer_select.rs"]
mod desktop_transfer_select;
#[path = "../desktop_unlock_map.rs"]
mod desktop_unlock_map;
#[path = "../gps_ws.rs"]
mod gps_ws;
#[path = "../http_static.rs"]
mod http_static;
#[path = "../language_server.rs"]
mod language_server;
#[path = "../legacy_import_startup.rs"]
mod legacy_import_startup;
#[path = "../live_push_ws.rs"]
mod live_push_ws;
#[path = "../load_path.rs"]
mod load_path;
#[path = "../lsp_framing.rs"]
mod lsp_framing;
#[path = "../lsp_workspace.rs"]
mod lsp_workspace;
#[path = "../mods_adopt.rs"]
mod mods_adopt;
#[path = "../mods_apply.rs"]
mod mods_apply;
#[path = "../mods_backup.rs"]
mod mods_backup;
#[path = "../mods_conflicts_ws.rs"]
mod mods_conflicts_ws;
#[path = "../mods_desired.rs"]
mod mods_desired;
#[path = "../mods_detect.rs"]
mod mods_detect;
#[path = "../mods_extract.rs"]
mod mods_extract;
#[path = "../mods_frameworks_ws.rs"]
mod mods_frameworks_ws;
#[path = "../mods_install.rs"]
mod mods_install;
#[path = "../mods_iostore_ws.rs"]
mod mods_iostore_ws;
#[path = "../mods_layout.rs"]
mod mods_layout;
#[path = "../mods_library.rs"]
mod mods_library;
#[path = "../mods_library_ws.rs"]
mod mods_library_ws;
#[path = "../mods_markers.rs"]
mod mods_markers;
#[path = "../mods_nexus_ws.rs"]
mod mods_nexus_ws;
#[path = "../mods_ordering_ws.rs"]
mod mods_ordering_ws;
#[path = "../mods_profile_entry_ws.rs"]
mod mods_profile_entry_ws;
#[path = "../mods_profile_manage_ws.rs"]
mod mods_profile_manage_ws;
#[path = "../mods_profiles_ws.rs"]
mod mods_profiles_ws;
#[path = "../mods_scan.rs"]
mod mods_scan;
#[path = "../mods_share_ws.rs"]
mod mods_share_ws;
#[path = "../mods_targets_ws.rs"]
mod mods_targets_ws;
#[path = "../mods_write.rs"]
mod mods_write;
#[path = "../network_config_load.rs"]
mod network_config_load;
#[path = "../network_gate_http.rs"]
mod network_gate_http;
#[path = "../phase2_ws.rs"]
mod phase2_ws;
#[path = "../plugin_seed_startup.rs"]
mod plugin_seed_startup;
#[path = "../presets_ws.rs"]
mod presets_ws;
#[path = "../save_reload_cycle.rs"]
mod save_reload_cycle;
#[path = "../server_lifecycle.rs"]
mod server_lifecycle;
#[path = "../session_persistence_ws.rs"]
mod session_persistence_ws;
#[path = "../session_store_ws.rs"]
mod session_store_ws;
#[path = "../signal_broker_client.rs"]
mod signal_broker_client;
#[path = "../signal_file_source.rs"]
mod signal_file_source;
#[path = "../signal_peer_loopback.rs"]
mod signal_peer_loopback;
#[path = "../signal_remote_ctl_ws.rs"]
mod signal_remote_ctl_ws;
#[path = "../signal_rest_source.rs"]
mod signal_rest_source;
#[path = "../tools_ws.rs"]
mod tools_ws;
#[path = "../transfer_ws.rs"]
mod transfer_ws;
#[path = "../ups_collections_tags_ws.rs"]
mod ups_collections_tags_ws;
#[path = "../ups_session_ws.rs"]
mod ups_session_ws;
#[path = "../ups_ws.rs"]
mod ups_ws;
#[path = "../ws_integration.rs"]
mod ws_integration;

/// Fails when a `tests/*.rs` file exists that is neither wired in above nor
/// listed as its own `[[test]]` in Cargo.toml, so no test silently stops running.
#[test]
fn every_test_file_is_wired_in() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let wired: &[&str] = &["api_convert", "blueprint_ws", "breeding_save_mode", "bridge_protocol", "desktop_config", "desktop_convert_select", "desktop_editor_save", "desktop_open_folder", "desktop_overview_export", "desktop_presets", "desktop_select_save", "desktop_transfer_select", "desktop_unlock_map", "gps_ws", "http_static", "language_server", "legacy_import_startup", "live_push_ws", "load_path", "lsp_framing", "lsp_workspace", "mods_adopt", "mods_apply", "mods_backup", "mods_conflicts_ws", "mods_desired", "mods_detect", "mods_extract", "mods_frameworks_ws", "mods_install", "mods_iostore_ws", "mods_layout", "mods_library", "mods_library_ws", "mods_markers", "mods_nexus_ws", "mods_ordering_ws", "mods_profile_entry_ws", "mods_profile_manage_ws", "mods_profiles_ws", "mods_scan", "mods_share_ws", "mods_targets_ws", "mods_write", "network_config_load", "network_gate_http", "phase2_ws", "plugin_seed_startup", "presets_ws", "save_reload_cycle", "server_lifecycle", "session_persistence_ws", "session_store_ws", "signal_broker_client", "signal_file_source", "signal_peer_loopback", "signal_remote_ctl_ws", "signal_rest_source", "tools_ws", "transfer_ws", "ups_collections_tags_ws", "ups_session_ws", "ups_ws", "ws_integration"];
    let separate: &[&str] = &["bridge_client", "bridge_handlers_ws", "bridge_instances_ws", "desktop_convert_extract", "mods_upload_ws", "mods_verification", "mods_verification_ws", "mods_worlds_ws", "phase4_ws", "signal_armed", "signal_manager_ws", "wire_contract"];
    let mut missing = Vec::new();
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let stem = path.file_stem().unwrap().to_str().unwrap().to_owned();
        if !wired.contains(&stem.as_str()) && !separate.contains(&stem.as_str()) {
            missing.push(stem);
        }
    }
    assert!(
        missing.is_empty(),
        "tests/*.rs not wired into tests/integration/main.rs or Cargo.toml [[test]]: {missing:?}"
    );
}
