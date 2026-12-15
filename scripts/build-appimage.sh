#!/usr/bin/env bash
# Usage: ./scripts/build-appimage.sh
#
# The release CI's AppImage steps, runnable locally: a Tauri appimage bundle,
# then appimage-strip-graphics.sh, so a local AppImage behaves like a shipped one.
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_root"

if [ "$(uname -s)" != "Linux" ]; then
  echo "AppImages can only be built on Linux (got $(uname -s))." >&2
  exit 1
fi

if ! cargo tauri --version >/dev/null 2>&1; then
  echo "cargo-tauri not found. Install it: cargo install tauri-cli --version '^2' --locked" >&2
  exit 1
fi

version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
# Build number = commits reachable from HEAD (same as the stamp in the binary,
# modules/ps-app/build.rs), so builds of one version never overwrite each other in dist/.
build=""
if [ "$(git rev-parse --is-shallow-repository 2>/dev/null)" = "false" ]; then
  build="$(git rev-list --count HEAD 2>/dev/null || true)"
fi
label="$version${build:+-b$build}"
echo "Building PalStudio AppImage v$version${build:+ (build $build)}"

(cd frontend && bun install)

# linuxdeploy's bundled strip predates SHT_RELR and aborts on the libraries of
# current distros ("unknown type [0x13]"). Those libraries ship stripped.
export NO_STRIP=1
# Tauri's beforeBuildCommand builds the desktop UI, as in CI.
(cd modules/ps-desktop && cargo tauri build --bundles appimage)

shopt -s nullglob
appimages=(target/release/bundle/appimage/*_"$version"_*.AppImage)
if [ "${#appimages[@]}" -ne 1 ]; then
  echo "Expected one AppImage for v$version in target/release/bundle/appimage, found ${#appimages[@]}." >&2
  exit 1
fi
appimage="${appimages[0]}"

bash scripts/appimage-strip-graphics.sh "$appimage"

mkdir -p dist
cp "$appimage" "dist/PalStudio-$label-linux.AppImage"
echo "Done: dist/PalStudio-$label-linux.AppImage"
