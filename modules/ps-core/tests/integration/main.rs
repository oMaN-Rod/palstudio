//! Every integration test of this crate, built as ONE test binary.
//!
//! Each `tests/*.rs` file used to be its own test crate, and each one linked a
//! full copy of `ps-core` and its dependency graph: that link step, repeated
//! per file, dominated `cargo test` build time and target/ size. The files are
//! pulled in below with `#[path]`; the shared `common` helpers are compiled once
//! here and each file reaches them with `use crate::common;`.
//!
//! Adding a test file: add a `#[path]` line here (CI fails on a forgotten one:
//! see `every_test_file_is_wired_in` at the bottom). Run one file's tests with
//! `cargo test -p ps-core --test integration <file_stem>::`.

// Shared helpers, compiled ONCE for the whole binary: the files below
// reach them with `use crate::common;`.
#[path = "../common/mod.rs"]
mod common;

#[path = "../blueprint_capture.rs"]
mod blueprint_capture;
#[path = "../blueprint_format.rs"]
mod blueprint_format;
#[path = "../blueprint_identity.rs"]
mod blueprint_identity;
#[path = "../blueprint_place.rs"]
mod blueprint_place;
#[path = "../blueprint_transform.rs"]
mod blueprint_transform;
#[path = "../boss_defeat.rs"]
mod boss_defeat;
#[path = "../delete_ops.rs"]
mod delete_ops;
#[path = "../effigies.rs"]
mod effigies;
#[path = "../fixtures_v1.rs"]
mod fixtures_v1;
#[path = "../gamedata_keys.rs"]
mod gamedata_keys;
#[path = "../gps.rs"]
mod gps;
#[path = "../guild_details.rs"]
mod guild_details;
#[path = "../guild_move_base.rs"]
mod guild_move_base;
#[path = "../guild_tail.rs"]
mod guild_tail;
#[path = "../gvas_boundary.rs"]
mod gvas_boundary;
#[path = "../mods_manifest.rs"]
mod mods_manifest;
#[path = "../pal_crud.rs"]
mod pal_crud;
#[path = "../pal_images.rs"]
mod pal_images;
#[path = "../pal_read.rs"]
mod pal_read;
#[path = "../pal_write.rs"]
mod pal_write;
#[path = "../player_details.rs"]
mod player_details;
#[path = "../pst_import.rs"]
mod pst_import;
#[path = "../raw_path.rs"]
mod raw_path;
#[path = "../relic.rs"]
mod relic;
#[path = "../resave_bytes.rs"]
mod resave_bytes;
#[path = "../save_writeback.rs"]
mod save_writeback;
#[path = "../schema_priming.rs"]
mod schema_priming;
#[path = "../schema_tags.rs"]
mod schema_tags;
#[path = "../status_names.rs"]
mod status_names;
#[path = "../steam_id.rs"]
mod steam_id;
#[path = "../transfer.rs"]
mod transfer;
#[path = "../uid_swap.rs"]
mod uid_swap;
#[path = "../world_index.rs"]
mod world_index;
#[path = "../world_version_roundtrip.rs"]
mod world_version_roundtrip;

/// Fails when a `tests/*.rs` file exists that is neither wired in above nor
/// listed as its own `[[test]]` in Cargo.toml, so no test silently stops running.
#[test]
fn every_test_file_is_wired_in() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let wired: &[&str] = &["blueprint_capture", "blueprint_format", "blueprint_identity", "blueprint_place", "blueprint_transform", "boss_defeat", "delete_ops", "effigies", "fixtures_v1", "gamedata_keys", "gps", "guild_details", "guild_move_base", "guild_tail", "gvas_boundary", "mods_manifest", "pal_crud", "pal_images", "pal_read", "pal_write", "player_details", "pst_import", "raw_path", "relic", "resave_bytes", "save_writeback", "schema_priming", "schema_tags", "status_names", "steam_id", "transfer", "uid_swap", "world_index", "world_version_roundtrip"];
    let separate: &[&str] = &[];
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
