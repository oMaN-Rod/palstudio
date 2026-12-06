# Moved: the server installer now lives at install/server.ps1. This stub keeps
# the old one-line command (README, release notes) working:
#
#   irm https://raw.githubusercontent.com/oMaN-Rod/palstudio/main/scripts/install-server.ps1 | iex
#
# It fetches the real installer and runs it in this session, so environment
# settings (VERSION, HOST, PORT, ...) pass through unchanged. The installer
# itself verifies the signed release before touching anything.
$ErrorActionPreference = 'Stop'
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
Invoke-Expression (Invoke-RestMethod 'https://raw.githubusercontent.com/oMaN-Rod/palstudio/main/install/server.ps1')
