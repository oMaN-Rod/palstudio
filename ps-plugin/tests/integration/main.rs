//! Every integration test of this crate, built as ONE test binary.
//!
//! Each `tests/*.rs` file used to be its own test crate, and each one linked a
//! full copy of `ps-plugin` and its dependency graph: that link step, repeated
//! per file, dominated `cargo test` build time and target/ size. The files are
//! pulled in below with `#[path]`; the shared `support` helpers are compiled once
//! here and each file reaches them with `use crate::support;`.
//!
//! Adding a test file: add a `#[path]` line here (CI fails on a forgotten one:
//! see `every_test_file_is_wired_in` at the bottom). Run one file's tests with
//! `cargo test -p ps-plugin --test integration <file_stem>::`.

// Shared helpers, compiled ONCE for the whole binary: the files below
// reach them with `use crate::support;`.
#[path = "../support/mod.rs"]
mod support;

#[path = "../api_definition.rs"]
mod api_definition;
#[path = "../api_json.rs"]
mod api_json;
#[path = "../api_meta_golden.rs"]
mod api_meta_golden;
#[path = "../docs_plugin_api_md.rs"]
mod docs_plugin_api_md;
#[path = "../dry_run.rs"]
mod dry_run;
#[path = "../dto_cache.rs"]
mod dto_cache;
#[path = "../fields_base.rs"]
mod fields_base;
#[path = "../fields_container.rs"]
mod fields_container;
#[path = "../fields_guild.rs"]
mod fields_guild;
#[path = "../fields_map_object.rs"]
mod fields_map_object;
#[path = "../fields_pal.rs"]
mod fields_pal;
#[path = "../fields_player.rs"]
mod fields_player;
#[path = "../fields_slot.rs"]
mod fields_slot;
#[path = "../host_gamedata.rs"]
mod host_gamedata;
#[path = "../host_marshal.rs"]
mod host_marshal;
#[path = "../host_raw.rs"]
mod host_raw;
#[path = "../host_read.rs"]
mod host_read;
#[path = "../host_services.rs"]
mod host_services;
#[path = "../host_write.rs"]
mod host_write;
#[path = "../manifest.rs"]
mod manifest;
#[path = "../manifest_ui.rs"]
mod manifest_ui;
#[path = "../modules.rs"]
mod modules;
#[path = "../runtime.rs"]
mod runtime;
#[path = "../sandbox.rs"]
mod sandbox;
#[path = "../syntax.rs"]
mod syntax;
#[path = "../wasm.rs"]
mod wasm;

/// Fails when a `tests/*.rs` file exists that is neither wired in above nor
/// listed as its own `[[test]]` in Cargo.toml, so no test silently stops running.
#[test]
fn every_test_file_is_wired_in() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let wired: &[&str] = &["api_definition", "api_json", "api_meta_golden", "docs_plugin_api_md", "dry_run", "dto_cache", "fields_base", "fields_container", "fields_guild", "fields_map_object", "fields_pal", "fields_player", "fields_slot", "host_gamedata", "host_marshal", "host_raw", "host_read", "host_services", "host_write", "manifest", "manifest_ui", "modules", "runtime", "sandbox", "syntax", "wasm"];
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
