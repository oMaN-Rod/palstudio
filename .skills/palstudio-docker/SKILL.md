---
name: palstudio-docker
description: Everything Docker for PalStudio — the docker/ folder (Dockerfile, its dockerignore, compose.yml, compose.build.yml), running the published GHCR image, building locally, the hardened runtime, the palstudio-db volume, network env vars, and the multi-arch publish workflow.
---

# Docker

## Files (`docker/`)

| File | Role |
|---|---|
| `Dockerfile` | 3 stages: `oven/bun` UI build → `cargo-chef` cached Rust build (`ps-server` only) → `debian:bookworm-slim` runtime |
| `Dockerfile.dockerignore` | BuildKit picks up `<Dockerfile>.dockerignore` beside the Dockerfile. It excludes `docker/`, `install/`, `.dev/`, `docs/`, `tests/`, `modules/ps-amity`, `target/`, `ui_build/`, `node_modules`, every `*.db`… |
| `compose.yml` | Runs the **published** image (what users download) |
| `compose.build.yml` | Override that builds from source instead; pins `name: palstudio` |

**The build context is the repo root**, not `docker/`: the Dockerfile copies
`frontend/`, `modules/`, `data/`, `Cargo.*` from there. Relative paths inside
a compose file resolve from the compose file's folder, which is why
`compose.build.yml` says `context: ..` and `dockerfile: docker/Dockerfile`.

## Commands

```bash
# Users: run the published image (compose.yml downloaded on its own, or from the repo)
docker compose -f docker/compose.yml up -d

# Build from source (repo root)
docker compose -f docker/compose.yml -f docker/compose.build.yml up -d --build
./dev.sh --docker              # same, with preflight and port/host flags
scripts/build-docker.sh        # same steps as a script (.ps1 for Windows)

# Plain build, no compose
docker build -f docker/Dockerfile -t palstudio:dev .
```

The project name is pinned to `palstudio`. Without that, Compose names the
project after the first compose file's folder (`docker`), and the in-repo
build gets a new, empty volume. The volume users already have is
`palstudio_palstudio-db`; don't rename the service, the volume or the project.

## Runtime shape

- Image: `ghcr.io/oman-rod/palworld-save-pal:latest` (legacy name, kept
  deliberately).
- `CMD ps-server --hosted --host 0.0.0.0 --ui-dir /app/ui --data-dir /app/data --db /app/db/ps-rs.db`
- Runs as the non-root `palstudio` user; `WORKDIR /app/db`. `/app/ui` and
  `/app/data` are root-owned and read-only.
- Compose hardening: `read_only: true`, `tmpfs /tmp`, `cap_drop: ALL`,
  `no-new-privileges`, `init: true`. Anything that needs to write must write
  under `/app/db` (the DB, TLS cert/key and downloads all live beside the DB).
- Healthcheck: `curl` http, then `-k https`, on 127.0.0.1:5174, so it works
  whether or not HTTPS is on.
- Port: host side `${PALSTUDIO_BIND_ADDRESS:-127.0.0.1}:${PALSTUDIO_PORT:-5174}`.
  It's loopback by default; the in-app network policy decides who gets in.
- Data: named volume `palstudio-db` → `/app/db`.

## Network env (compose `environment:`)

`PS_NETWORK_ENV: always` re-applies these on every boot (vs `firstboot`):
`PS_LISTEN` (`localhost|lan|tailscale|wan`, from `PALSTUDIO_LISTEN`),
`PS_PIN` (from `PALSTUDIO_PIN`), `PS_PORT` (5174). Also honoured: `PS_HTTPS`.
To expose it on a LAN, set both `PALSTUDIO_BIND_ADDRESS=0.0.0.0` and
`PALSTUDIO_LISTEN=lan`, and set a PIN. Details: `palstudio-networking`,
`docs/install.md` → Docker.

`PUBLIC_WS_URL` is a build arg that defaults to empty. The SPA dials its
WebSocket on the same origin, so nothing is baked into the image.

## Publishing (`.github/workflows/docker-publish.yml`)

- Triggers: release published; push to `main` touching `docker/Dockerfile`,
  `docker/Dockerfile.dockerignore` or the workflow; manual.
- Builds amd64 and arm64 on native runners, pushes by digest, then a merge job
  writes the tags. Release `v1.4.2` gives `:1.4.2`, `:1.4`, `:1`, `:latest`;
  prereleases never move `:latest`. Pushes to `main` become `:main` and
  `:sha-<short>`.

## Changing Docker files

- After moving or renaming anything the Dockerfile copies, update the
  Dockerfile and `Dockerfile.dockerignore` (an ignored path silently
  disappears from the build).
- Paths that mention Docker files: `docker-publish.yml`, `dev.sh`/`dev.ps1`
  (`--docker`), `scripts/build-docker.*`, `README.md`, `docs/install.md`,
  `docs/guides/rust-dev-guide.md`, the getting-started docs page
  (`frontend/src/routes/docs/guides/getting-started/+page.md`, which curls
  `…/main/docker/compose.yml`).
- Verify with `docker compose -f docker/compose.yml -f docker/compose.build.yml config`
  and a real build. If Docker isn't installed, say it wasn't verified.
