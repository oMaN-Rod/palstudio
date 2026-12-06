//! Every integration test of this crate, built as ONE test binary.
//!
//! Each `tests/*.rs` file used to be its own test crate, and each one linked a
//! full copy of `ps-app` and its dependency graph: that link step, repeated
//! per file, dominated `cargo test` build time and target/ size. The files are
//! unchanged and pulled in below with `#[path]`, so `mod common;` (and similar)
//! inside them still resolves next to the file.
//!
//! Adding a test file: add a `#[path]` line here (CI fails on a forgotten one:
//! see `every_test_file_is_wired_in` at the bottom). Run one file's tests with
//! `cargo test -p ps-app --test integration <file_stem>::`.

#[path = "../bundled_plugins.rs"]
mod bundled_plugins;
#[path = "../bundled_repair.rs"]
mod bundled_repair;
#[path = "../bundled_reset.rs"]
mod bundled_reset;
#[path = "../bundled_tools.rs"]
mod bundled_tools;
#[path = "../live_normalize.rs"]
mod live_normalize;
#[path = "../lsp.rs"]
mod lsp;
#[path = "../plugins.rs"]
mod plugins;

/// Fails when a `tests/*.rs` file exists that is neither wired in above nor
/// listed as its own `[[test]]` in Cargo.toml, so no test silently stops running.
#[test]
fn every_test_file_is_wired_in() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let wired: &[&str] = &["bundled_plugins", "bundled_repair", "bundled_reset", "bundled_tools", "live_normalize", "lsp", "plugins"];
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
