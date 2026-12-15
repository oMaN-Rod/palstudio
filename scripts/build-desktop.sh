#!/usr/bin/env bash
# Usage: ./scripts/build-desktop.sh [--skip-ui]   (--skip-ui if ui_build is current)
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_root"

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

case "$(uname -s)" in
  Darwin) bundle="dmg"; os="macos"; ext="dmg" ;;
  Linux)  bundle="deb"; os="linux"; ext="deb" ;;
  *) echo "Unsupported OS $(uname -s); use scripts/build-desktop.ps1 on Windows." >&2; exit 1 ;;
esac

echo "Building PalStudio desktop v$version${build:+ build $build} ($os)"

if [ "${1:-}" != "--skip-ui" ]; then
  bash "$repo_root/scripts/build-ui-desktop.sh"
fi

( cd modules/ps-desktop && cargo tauri build --bundles "$bundle" )

mkdir -p dist
artifact="$(ls "target/release/bundle/$bundle/"*."$ext" | head -n 1)"
cp "$artifact" "dist/PalStudio-$label-$os.$ext"
echo "Done: dist/PalStudio-$label-$os.$ext"
