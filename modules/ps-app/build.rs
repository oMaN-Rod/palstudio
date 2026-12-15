//! Stamps the build number and commit into every PalStudio binary (`build_info.rs`).
//!
//! Build number = commits reachable from HEAD (`git rev-list --count HEAD`), so it only
//! grows along a branch and any build traces back to its commit. `PS_BUILD_NUMBER` /
//! `PS_BUILD_COMMIT` override both (Docker builds have no `.git`). Without git, or in a
//! shallow clone (whose count is meaningless), the build is marked unknown instead of
//! guessed: CI checks out with full history for that reason.

use std::path::PathBuf;
use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (!text.is_empty()).then_some(text)
}

fn env_override(name: &str) -> Option<String> {
    println!("cargo:rerun-if-env-changed={name}");
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

fn main() {
    // Rebuild when HEAD moves: a new commit or a branch switch changes the stamp.
    if let Some(git_dir) = git(&["rev-parse", "--absolute-git-dir"]).map(PathBuf::from) {
        println!("cargo:rerun-if-changed={}", git_dir.join("HEAD").display());
        println!("cargo:rerun-if-changed={}", git_dir.join("packed-refs").display());
        if let Some(head_ref) = git(&["symbolic-ref", "-q", "HEAD"]) {
            println!("cargo:rerun-if-changed={}", git_dir.join(head_ref).display());
        }
    }

    let shallow = git(&["rev-parse", "--is-shallow-repository"]).as_deref() == Some("true");
    let number = env_override("PS_BUILD_NUMBER")
        .or_else(|| (!shallow).then(|| git(&["rev-list", "--count", "HEAD"])).flatten())
        .filter(|n| n.chars().all(|c| c.is_ascii_digit()))
        .unwrap_or_default();
    let commit = env_override("PS_BUILD_COMMIT")
        .or_else(|| git(&["rev-parse", "--short=7", "HEAD"]))
        .filter(|c| c.chars().all(|ch| ch.is_ascii_alphanumeric()))
        .unwrap_or_default();

    let version = std::env::var("CARGO_PKG_VERSION").expect("cargo sets CARGO_PKG_VERSION");
    let (metadata, label) = match (number.is_empty(), commit.is_empty()) {
        (false, false) => (format!("+{number}.{commit}"), format!(" (build {number} · {commit})")),
        (false, true) => (format!("+{number}"), format!(" (build {number})")),
        // `g` (as in `git describe`) so an all-digit hash never reads as a build number.
        (true, false) => (format!("+g{commit}"), format!(" ({commit})")),
        (true, true) => (String::new(), String::new()),
    };

    println!("cargo:rustc-env=PS_BUILD_NUMBER={number}");
    println!("cargo:rustc-env=PS_BUILD_COMMIT={commit}");
    println!("cargo:rustc-env=PS_BUILD_FULL={version}{metadata}");
    println!("cargo:rustc-env=PS_BUILD_DISPLAY=v{version}{label}");
}
