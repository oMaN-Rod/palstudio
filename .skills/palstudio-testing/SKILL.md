---
name: palstudio-testing
description: Run and add PalStudio tests — Rust unit/integration (one test binary per crate, wired in with path attributes), separate ps-server test targets, the wire-contract golden fixtures, frontend vitest (node + jsdom projects), Playwright suites, svelte-check, Cloudflare Worker tests, mod-routing fixtures, installer flow — plus fixture rules and known baselines.
---

# Testing

**Fixture rule:** tests read only from `tests/fixtures/` (and crate-local
`tests/fixtures/` such as `modules/ps-core/tests/fixtures/mods/`). Never point
a test at a real save, at `../.SaveData/` or at `modules/ps-server/backups/`.
Tests that write must write into a temp copy.

## Rust

```bash
cargo test --workspace                                   # everything
cargo test -p ps-core --test integration <file_stem>::   # one test file
cargo test -p ps-core <name_substring>                   # filter by test name
cargo test -p ps-server --test wire_contract -- --nocapture
```

- **One integration binary per crate.** `<crate>/tests/integration/main.rs`
  pulls every `tests/*.rs` in with `#[path = "../x.rs"] mod x;`. Shared helpers
  (`tests/common/`, `tests/support/`) compile once and are reached with
  `use crate::common;`. **When you add a test file, add its `#[path]` line**;
  the guard test `every_test_file_is_wired_in` fails otherwise.
- **Separate ps-server targets** (`[[test]]` in `modules/ps-server/Cargo.toml`)
  exist for tests that change process-wide env vars or need their own process:
  `bridge_client`, `bridge_handlers_ws`, `bridge_instances_ws`,
  `desktop_convert_extract`, `mods_upload_ws`, `mods_verification`,
  `mods_verification_ws`, `mods_worlds_ws`, `phase4_ws`, `signal_armed`,
  `signal_manager_ws`, `wire_contract`. A new env-mutating test goes here,
  not into `integration`.
- Big inline `#[cfg(test)]` modules live in a sibling `tests.rs`.

## Wire contract (protocol guard)

`modules/ps-server/tests/wire_contract.rs` replays
`tests/fixtures/contract/<corpus>/<nnn>_<message_type>.json` over one
WebSocket per corpus (`phase2`, `steam-1p`, `steam-world1`, `static-data`) and
compares every response frame in order, floats and `progress_message` text
included.

- A failure means the protocol drifted. Fix the code, **or** if the change is
  intentional, edit only the affected `responses` in the fixture and say why
  in the commit.
- Nondeterministic values are masked only through `IGNORED_PATHS` or the
  dedicated comparators, each with a justifying comment. Any other difference
  is a real bug.
- The fixtures can't be re-captured (the reference implementation is
  retired). Treat them as golden; never regenerate them wholesale.
- Format and rules: `tests/fixtures/contract/README.md`.

## Mod-routing fixtures

`modules/ps-core/tests/fixtures/mods/` pins how mod archives get routed
(`build_manifest`, `resolve_layout`). Add a case by following that folder's
README.

## Frontend (from `frontend/`)

```bash
bun run check                         # svelte-kit sync + svelte-check (must stay 0 errors)
bunx vitest run                       # all unit tests (node + component projects)
bunx vitest run src/lib/components/map # a folder or file
bun run test:integration              # Playwright: playwright.config.ts (tests/, incl. responsive/)
bun run test:e2e:web                  # playwright.web.config.ts (tests/e2e, preview on 4173)
bun run test:e2e:mods                 # playwright.mods.config.ts (tests/mods)
bun run lint                          # prettier --check + eslint
```

- vitest has two projects (`vite.config.ts`): **node** for
  `src/**/*.{test,spec}.ts` and the `scripts/**/*.test.mjs` files, and
  **component** (jsdom + `@testing-library/svelte`) for `*.render.test.ts`.
  Name a component test `*.render.test.ts` or it runs in node and fails.
- Tests are colocated (`foo.ts` + `foo.test.ts`). Some map tests run against
  the real generated assets (`*.real.test.ts`).
- Mocking SvelteKit modules: mock `$app/state` / `$app/navigation` with
  `vi.mock`. Point `vi.mock` at the **actual module path** the code imports;
  barrel paths won't intercept.
- **Known baseline (2026-12-06, v1.5.x-opt):** about 50 vitest failures already
  exist in the `/edit` and `/gps` route tests, and `bun run check` reports 0
  errors / 28 warnings. Compare against this; don't let it grow, and don't
  claim it's your regression or your fix without checking.
- CI runs a fixed subset (see the `frontend` job in `.github/workflows/ci.yml`),
  so a full local run catches more than CI does.

## Other suites

| Suite | Command |
|---|---|
| Cloudflare Worker (install router, rooms, TURN, policy) | `cd cloudflare && bun install --frozen-lockfile && bun run test` |
| Installer end-to-end | `bash scripts/test-install-flow.sh` (needs openssl, python3, curl; the pwsh path is skipped without `pwsh`) |
| Plugin API docs | `cargo test -p ps-plugin` (runs every Lua sample in `docs/plugins/api/`) |
| PS Amity C++ | `modules/ps-amity/core/tests/` (Windows CMake build, `AmityCoreTests`) |
| Shell syntax | `bash -n dev.sh install/*.sh scripts/*.sh` |

## Reporting

Say exactly what ran and what didn't. Docker, pwsh, macOS and Windows builds
often can't run on the current machine, so name them as unverified. Include
pass counts, and the failure output when something fails.
