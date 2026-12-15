//! Which build of PalStudio this is: the release version plus the build number and
//! commit `build.rs` stamps in. Several builds share one version while it is in
//! development; the build number tells them apart.
//!
//! [`FULL`] is what goes on the wire (`get_version`): semver build metadata
//! (`1.6.0+412.a1b2c3d`), which version comparison ignores, so update checks still
//! compare release versions only. Release tags and asset names never carry the build.

/// The release version (`Cargo.toml` workspace version), e.g. `1.6.0`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Commits reachable from the built commit; empty when unknown (no git, shallow clone).
pub const BUILD_NUMBER: &str = env!("PS_BUILD_NUMBER");
/// Short commit hash; empty when unknown.
pub const COMMIT: &str = env!("PS_BUILD_COMMIT");

/// `1.6.0+412.a1b2c3d`, or as much of it as is known (`1.6.0` with no git at all).
pub const FULL: &str = env!("PS_BUILD_FULL");

/// `v1.6.0 (build 412 · a1b2c3d)` for titles, logs and `--version`.
pub const DISPLAY: &str = env!("PS_BUILD_DISPLAY");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wire_version_is_the_release_version_plus_build_metadata() {
        assert!(FULL.starts_with(VERSION));
        let rest = &FULL[VERSION.len()..];
        assert!(rest.is_empty() || rest.starts_with('+'), "only semver build metadata follows");
    }

    #[test]
    fn the_display_names_the_version_and_any_known_build() {
        assert!(DISPLAY.starts_with(&format!("v{VERSION}")));
        if !BUILD_NUMBER.is_empty() {
            assert!(DISPLAY.contains(&format!("build {BUILD_NUMBER}")));
        }
        if !COMMIT.is_empty() {
            assert!(DISPLAY.contains(COMMIT));
        }
    }
}
