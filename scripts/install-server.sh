#!/bin/sh
# Moved: the server installer now lives at install/server.sh. This stub keeps
# the old one-line command (README, release notes) working:
#
#   curl -fsSL https://raw.githubusercontent.com/oMaN-Rod/palstudio/main/scripts/install-server.sh | sh
#
# It fetches the real installer and runs it with bash, passing arguments and
# the environment (VERSION, PREFIX, HOST, PORT, ...) through unchanged. The
# installer itself verifies the signed release before touching anything.
set -eu
url="https://raw.githubusercontent.com/oMaN-Rod/palstudio/main/install/server.sh"
tmp="$(mktemp)"
trap 'rm -f "$tmp"' EXIT INT TERM
curl --fail --silent --show-error --location --proto '=https' --tlsv1.2 "$url" -o "$tmp"
bash "$tmp" "$@"
