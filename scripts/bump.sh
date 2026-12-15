#!/usr/bin/env bash
# Usage: ./scripts/bump.sh <version>   e.g. ./scripts/bump.sh 1.6.0-beta.1
#
# Linux/macOS twin of bump.ps1. Single source of truth: the [workspace.package]
# version in Cargo.toml (every crate, get_version, the Tauri bundle). The MSI
# version in tauri.conf.json gets only the numeric core: WiX rejects pre-release
# tags. Build numbers are NOT set here: modules/ps-app/build.rs stamps them from git.
#
# For a pre-release tag, bump to the same string (v1.6.0-beta.1 -> 1.6.0-beta.1):
# the palstudio launcher downloads its server bundle from the tag v<version>.
set -euo pipefail

version="${1:-}"
if [ -z "$version" ] || [ "$version" = "-h" ] || [ "$version" = "--help" ]; then
  sed -n '2,10p' "$0" | sed 's/^# \{0,1\}//'
  [ -n "$version" ] && exit 0 || exit 1
fi
if ! [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[A-Za-z0-9.-]+)?$ ]]; then
  echo "Invalid version '$version'. Use semantic versioning, e.g. 1.6.0 or 1.6.0-beta.1" >&2
  exit 1
fi

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cargo_toml="$root/Cargo.toml"
tauri_conf="$root/modules/ps-desktop/tauri.conf.json"

grep -q '^version = "' "$cargo_toml" || { echo "No [workspace.package] version line in $cargo_toml" >&2; exit 1; }
sed -i.bak -E "s/^version = \"[^\"]*\"/version = \"$version\"/" "$cargo_toml" && rm -f "$cargo_toml.bak"
echo "Bumped project version to $version (Cargo.toml [workspace.package])"

numeric="${version%%-*}"
python3 - "$tauri_conf" "$numeric" <<'PY'
import json, re, sys
path, numeric = sys.argv[1], sys.argv[2]
text = open(path).read()
new, n = re.subn(r'("wix"\s*:\s*\{\s*"version"\s*:\s*")[^"]*(")', r'\g<1>' + numeric + r'\g<2>', text)
if n != 1:
    sys.exit(f"Could not find bundle.windows.wix.version in {path}")
json.loads(new)
open(path, "w").write(new)
PY
echo "Set the MSI installer version to $numeric (tauri.conf.json bundle.windows.wix.version)"
