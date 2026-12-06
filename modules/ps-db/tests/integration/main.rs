//! Every integration test of this crate, built as ONE test binary.
//!
//! Each `tests/*.rs` file used to be its own test crate, and each one linked a
//! full copy of `ps-db` and its dependency graph: that link step, repeated
//! per file, dominated `cargo test` build time and target/ size. The files are
//! unchanged and pulled in below with `#[path]`, so `mod common;` (and similar)
//! inside them still resolves next to the file.
//!
//! Adding a test file: add a `#[path]` line here (CI fails on a forgotten one:
//! see `every_test_file_is_wired_in` at the bottom). Run one file's tests with
//! `cargo test -p ps-db --test integration <file_stem>::`.

#[path = "../import_legacy.rs"]
mod import_legacy;
#[path = "../migrations.rs"]
mod migrations;
#[path = "../mod_deployments.rs"]
mod mod_deployments;
#[path = "../mod_library.rs"]
mod mod_library;
#[path = "../mod_profiles.rs"]
mod mod_profiles;
#[path = "../mod_targets.rs"]
mod mod_targets;
#[path = "../plugins.rs"]
mod plugins;
#[path = "../presets.rs"]
mod presets;
#[path = "../servers.rs"]
mod servers;
#[path = "../settings.rs"]
mod settings;
#[path = "../ups_crud.rs"]
mod ups_crud;
#[path = "../ups_mutations.rs"]
mod ups_mutations;
#[path = "../ups_queries.rs"]
mod ups_queries;

/// Fails when a `tests/*.rs` file exists that is neither wired in above nor
/// listed as its own `[[test]]` in Cargo.toml, so no test silently stops running.
#[test]
fn every_test_file_is_wired_in() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let wired: &[&str] = &["import_legacy", "migrations", "mod_deployments", "mod_library", "mod_profiles", "mod_targets", "plugins", "presets", "servers", "settings", "ups_crud", "ups_mutations", "ups_queries"];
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
