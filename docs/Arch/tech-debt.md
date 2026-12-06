# Tech debt, size budget, and optimization roadmap

## 1. File-size budget (project rule)

**Every source/script file must stay under ~700–900 lines.** Rationale:
readability, simplicity, and AI agents reading whole files without blowing
context windows. When you touch a big file, carve your change into a new
module instead of growing it.

Current outliers (non-test sources; check with
`find . -name '*.rs' -o -name '*.ts' -o -name '*.svelte' | xargs wc -l |
sort -rn`):

**Done (2026-12-05, `v1.5.x-opt`):** `servers_handlers`, `mods_handlers`,
`mods_framework_handlers`, `mods_profile_handlers`, `signal_handlers`
(ps-server) and `domain/{containers,pal,guild,player}` (ps-core) are module
folders now; the breeding, guild and UPS route pages are split into helpers
and components. Verified mechanically: every item and test survived the move.

Current outliers (2026-12-05; Rust counts include inline `#[cfg(test)]`
modules):

| Lines | File | Split suggestion |
|---|---|---|
| 2418 | `ps-ui/src/lib/components/map/Map.svelte` | extract layers, popups, geolocation into children |
| 2250 | `ps-server/src/signal/manager.rs` | peer lifecycle vs session vs relay |
| 2068 | `ps-app/src/handlers/save_file.rs` | select/load vs backup vs write-back vs discovery |
| 1837 | `ps-server/src/network.rs` | gate vs listeners vs config endpoints |
| 1569 / 1189 | `dev.ps1` / `dev.sh` | preflight vs launch modes vs build modes |
| 1561 | `ps-app/src/handlers/plugins.rs` | |
| 1500 | `ps-core/src/domain/raw_path.rs` | |
| 1444 | `ps-server/src/services/native_config.rs` | |
| 1395 | `ps-db/src/ups.rs` | |
| 1386 | `ps-app/src/handlers/game_data.rs` | |

About 25 more files sit between 900 and 1350 lines; list them with
`git ls-files '*.rs' '*.ts' '*.svelte' | xargs wc -l | sort -rn | head -40`.

(Test files over 2000 lines exist too; lower priority — tests may be split
by scenario when next touched.)

Docs are covered by the same budget: the worst offender, the 1,988-line
`docs/plugin-api.md`, was split (2026-11-05) into `docs/plugins/api/` — one
file per topic, all under 900 lines. That directory is pinned by
`ps-plugin/tests/docs_plugin_api_md.rs` (`API_DOC_FILES` lists the split
files in document order), so the split is test-verified and future edits to
those files keep the docs honest.

## 2. Clutter inventory

| Item | Status | Action |
|---|---|---|
| `psp-server/`, `psp-ui/`, `psp-desktop/` (repo root, gitignored) | Legacy naming-era runtime output. `psp-server/backups/` holds **real save backups** (Aug–Sep 2026 worlds) | Do not delete blindly. Archive when confirmed obsolete; keep backups. |
| `ps-rs.db` + `-wal`/`-shm` at repo root | Dev-run leftovers (gitignored) | Safe to remove when no server is running. |
| `https-cert.pem` / `https-key.pem` at repo root | Untracked dev artifacts — **private key next to a repo** | **Done:** ignored in `.gitignore`. Treat as dev-only, never commit. |
| `ps-ui/src/lib/data/index.ts` + `scripts/debarrel-data.mjs` | **Done:** both gone on `v1.5.x-opt`; every importer uses the module directly. | — |
| `scripts/install-server.sh` `printf '%s\n' "$db_path" >/dev/null` | **Done:** removed. | — |
| `docker-compose.yml` header comment | **Done:** describes same-origin dialing. | — |
| `.mimocode/`, `.zcode/plans/` | Tool scratch | Ignore. |

## 3. Optimization roadmap

### Save parse / convert ("the compiler path")

Parse is single-threaded (`spawn_blocking` only). Ranked wins:

1. **Parallel player parsing** — `Players/*.sav` are independent; parse them
   concurrently (rayon or `tokio` task set) instead of serially. Biggest wall-
   clock win for large saves.
2. **Parallel index building** — the `WorldCaches` HashMap passes can be
   split per map with a final merge.
3. **Avoid double decompression** on load paths that both validate and parse
   (audit before touching; verify with `--dev` request timing logs).
4. **Write path** — re-serialization of unchanged players on save is a
   candidate for dirty-tracking.

Measure every change against the `--dev` timing logs on a large save from
`../.SaveData/` (fixtures only in CI).

### Build speed

Done on `v1.5.x-opt` (2026-12-05), measured cold on this machine (12 cores):

| | Before | After |
|---|---|---|
| `cargo test --workspace --no-run` after a full build | 6 m 52 s, +71 GB | 3 m 46 s, +8.5 GB |
| Rebuild all tests after a `ps-core` edit | 101 s | 14 s |
| Relink `ps-server` tests after a `ps-server` edit | 63 s | 8 s |
| Cold `cargo build --workspace` | 8 m 10 s, 9.7 GB | 7 m 17 s, 5.5 GB |

- Integration tests: one binary per crate (`tests/integration/main.rs`)
  instead of one per file (156 binaries of 400-700 MB each).
- `[profile.dev] debug = "line-tables-only"` (file:line in panics kept);
  `--profile debugger` for full debug info.
- Release profile: `lto = "thin"` + `codegen-units = 1` (deliberate size/speed
  trade; symbols kept for crash backtraces, don't strip). Docker uses
  cargo-chef. Linking already uses rust-lld (toolchain default on Linux).

Remaining:

- **Feature variants.** `cargo build -p ps-server` (dev.sh web modes) resolves
  different features than a workspace build (`proc-macro2`, `serde_core`,
  `serde_json`... differ), so switching between `./dev.sh --desktop` and
  `--webapp` first rebuilds most of the tree (~3 min) and keeps two copies.
  Cargo's `resolver.feature-unification = "workspace"` would fix it but is
  still nightly-only (cargo 1.99). Stable fix: a workspace-hack crate (as
  `cargo-hakari` generates) for host-side crates only; keep runtime features
  untouched (e.g. `serde_json/unbounded_depth` must not reach the server).
- `ps-core`/`ps-db` are enabled as `default` by a workspace build but as
  `oodle`/`sqlx-driver` by `-p ps-desktop`: same code, different fingerprint,
  so `cargo tauri dev` after `cargo test` rebuilds every workspace crate.
  Requesting `default` explicitly in ps-server's dependency lines fixes it.
- `cargo fmt --all --check` reports ~1,900 diffs (the code was never
  rustfmt-clean); format in one dedicated commit when no branch is mid-flight.
- ~80 clippy lints remain (mostly missing `# Safety` docs on ps-plugin /
  ps-lua-sys unsafe fns); CI does not run clippy yet.

### Networking

- Same-origin WS dialing removed the baked-host class of bugs; keep dev
  launchers consistent (see audit P2: dev.sh webapp/webhost modes).
- Remaining audit items tracked in `networking-audit-2026-11-05.md`.

### UI

- Debarrel of `$lib/data` is done (barrel and codemod removed).
- 3D map scene (`Map.svelte`, 2420 l) is the hot spot for both size and
  render work — extraction is also the perf enabler (layer-level lazy load).
