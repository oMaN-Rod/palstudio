---
name: palstudio-release-install
description: Cut a PalStudio release and work on how users install it — release.yml assets and naming, Ed25519-signed checksum manifests, the desktop and server installers in install/, the palstudio.app/install User-Agent router, the old-URL forwarding stubs, and the end-to-end installer test.
---

# Releases and installers

## Release checklist (maintainers; full text in `docs/install.md`)

1. `scripts/bump.sh <version>` / `bump.ps1` (sets `[workspace.package]`;
   for a pre-release use the tag's string, e.g. `1.6.0-beta.1`) →
   commit → tag `v<version>`.
2. Run **Build and Release** (`release.yml`, manual, `version` input) from the
   tag. It makes a draft release.
3. Publishing the draft fires `docker-publish.yml` (GHCR), `nexus-upload.yml`
   and `discord.yml`. `deploy-web.yml` ships palstudio.app, **including the
   current `install/desktop.sh`/`.ps1`**. Re-run it by hand after an
   installer-only change.

## Asset names are load-bearing

Installers, Nexus upload and the `palstudio` crate's first-run provisioning
pattern-match these names (from the header of `release.yml`):

- `PalStudio-<tag>-windows.msi`, `-windows-standalone.zip`,
  `-windows-no-amity.msi`, `-windows-no-amity-standalone.zip`,
  `-macos.dmg` (universal), `-linux.AppImage`, `-linux.deb`,
  `PSAmity-UE4SS-<amity version>.zip`
- `PalStudio-<tag>-checksums.txt` + `.sig` (desktop artifacts)
- `palstudio-<tag>-server-<platform>.tar.gz` + `palstudio-<tag>-server-checksums.txt` + `.sig`

Renaming any of them means updating `install/*`, `nexus-upload.yml` and
`modules/palstudio/src/bootstrap.rs` together.

## Signing (fail closed)

- Every installer refuses a release whose checksum manifest is missing or
  fails Ed25519 verification. Releases ≤ v1.4.x (unsigned) are rejected on
  purpose.
- Private key: only in the `PALSTUDIO_RELEASE_PRIVATE_KEY` repo secret; CI
  signs with `openssl pkeyutl -sign -rawin`. Never commit or print it.
- Public key: pinned in **all four** installers (`install/desktop.sh`,
  `install/desktop.ps1`, `install/server.sh`, `install/server.ps1`); they must
  match. Rotation steps: `docs/install.md` → "Release signing key".

## The installers (`install/`)

| File | Served as | Installs |
|---|---|---|
| `desktop.sh` | `https://palstudio.app/install` → `/install.sh` (`curl … \| bash`) | Linux: AppImage to `~/.local/bin` (`/usr/local/bin` as root). macOS: `.app` to `/Applications` |
| `desktop.ps1` | `/install` → `/install.ps1` (`irm … \| iex`) | Windows standalone zip to `%LOCALAPPDATA%\PalStudio` (PATH, shortcuts; `PALSTUDIO_MSI=1` for the MSI). Re-running preserves `ps-rs.db` |
| `server.sh` / `server.ps1` | raw GitHub: `…/oMaN-Rod/palstudio/main/install/server.sh` | Server bundle to `~/.local/share/palstudio` (`/opt/palstudio` as root), standalone or background service (systemd/launchd/Scheduled Task) |

- Desktop overrides: `PALSTUDIO_VERSION`, `PALSTUDIO_REPO`,
  `PALSTUDIO_API_BASE`, `PALSTUDIO_DOWNLOAD_BASE`, `PALSTUDIO_BIN_DIR`,
  `PALSTUDIO_APP_DIR`, `PALSTUDIO_INSTALL_DIR`, `PALSTUDIO_SKIP_SHORTCUTS`,
  `PALSTUDIO_MSI`; `PALSTUDIO_SIGNING_PUBLIC_KEY_FILE` (tests; accepted only
  for loopback mirrors).
- Server overrides: `REPO`, `VERSION`, `MODE=standalone|service|ask`, `HOST`,
  `PORT`, `PREFIX`, `LISTEN`, `PIN` (the last two seed the network policy).
- `server.sh` needs **bash**: document it as `| bash`, never `| sh`.
- `scripts/install-server.sh` / `.ps1` are **forwarding stubs** for the old
  raw-GitHub URLs. They download and run `install/server.*`. Keep them until
  old links have aged out.
- Raw-GitHub URLs point at `main`, so installer changes reach users only once
  they land on `main`.

## The `/install` router (`cloudflare/src/install.ts`)

`installTarget(userAgent)`: a `powershell` UA gets `ps1`; `curl`/`wget` get
`sh`; any other `mozilla` UA (a browser) is redirected to `RELEASES_URL`
(`https://github.com/oMaN-Rod/palstudio/releases`); other `windows` clients
get `ps1`; everything else gets `sh`. `deploy-web.yml` copies
`install/desktop.sh` / `.ps1` into the site as `/install.sh` / `/install.ps1`.
Tests: `(cd cloudflare && bun install --frozen-lockfile && bun run test)`.

## Testing installer changes

```bash
bash scripts/test-install-flow.sh
```

It fakes a release (throwaway Ed25519 key), serves it from
`scripts/install-mock-server.py` on 127.0.0.1:8917, and runs the real
one-liners into a `mktemp` dir. It checks UA routing, checksum verification,
tampered artifacts, tampered manifests and unsigned releases. It needs
`openssl`, `python3` and `curl`. The PowerShell path runs only if `pwsh` is
installed; otherwise it prints `skip`, so report that.

## Repo name

The GitHub repo is `oMaN-Rod/palstudio` (the old `palworld-save-pal` name
redirects). Use the new name in links and defaults. **Exception:** the GHCR
image stays `ghcr.io/oman-rod/palworld-save-pal` (image names don't
redirect).
