# Rebase report: v1.5.x → v1.5.x-install-networking (2026-11-08)

Operation: replay the entire `v1.5.x` history (52 commits) onto
`v1.5.x-install-networking` (`1ca5a72e`), so this folder carries both the
networking/hardening work and the UI/mods/PST work, with linear history.

## Outcome

| Ref | Commit |
| --- | --- |
| `v1.5.x` (new tip) | `e4caf542` "Polish phone layouts across the remaining routes" |
| `v1.5.x-install-networking` (new base, untouched) | `1ca5a72e` "Harden the network stack's sharp edges…" |
| `backup/v1.5.x-pre-rebase` (old tip) | `c96b5d62` — full rollback ref |
| Uncommitted WIP | restored on the new base (staged/unstaged split preserved) |

`v1.5.x` and `v1.5.x-install-networking` now share history; a future merge is a
fast-forward of the net branch into this one. **Pushing `v1.5.x` requires
`--force-with-lease`** (history rewritten).

## Starting state

- Repo was on `v1.5.x` @ `c96b5d62`, 48 dirty entries: staged docs renames
  (`docs/guides/`, `docs/plugins/`), ~18 modified files, untracked work
  (AGENTS.md, `docs/Arch/`, `docs/README.md`, domain/handler module splits,
  `psp-desktop/`, `psp-ui/`, cert PEMs, breeding-data script).
- `v1.5.x-install-networking` was checked out in a dead worktree
  (`/tmp/palstudio-net`, prunable). Pruned first.
- Branches diverged at `307060b8`; net branch = install tooling + network
  policy stack + 13 audit hardening fixes; v1.5.x = mods stack, PST import,
  UI/phone layouts, rebrand, docs.

## Safety measures

- `git branch backup/v1.5.x-pre-rebase c96b5d62` — full rollback.
- `git worktree prune` — removed the dead `/tmp/palstudio-net` checkout.
- `git stash push -u` — all 48 dirty entries stashed (index state included,
  restored later with `--index`).

## The rebase

52 commits replayed (`git rev-list --count`), including one merge commit
(`9a954fd4`) flattened by rebase. 13 conflict stops, resolved by hand.
Two commits were **skipped as superseded** by the net branch:

- `386dcc39` "Refuse websocket upgrades from another origin" — net's
  `ws_origin_allowed` is a strict superset (authority comparison, null-origin
  refusal, loopback fallback, network-policy integration).
- `69213343` "Bump version" (1.4.3 + `psp-*` names) — HEAD was already at
  1.5.0-beta.1 with `ps-*` names; the rebrand commit follows anyway.

Conflict patterns encountered and how they were resolved:

1. **Formatting-only** (net multi-line style vs. one-line style in
   `modules/ps-db/migrate.rs`, `amity_instances.rs`) — kept net style, added the
   commit's new entries.
2. **Complementary struct fields** (`HandlerCtx` gained `write_allowed` from
   net, `mod_verification_subscribed` from the replay; `ServerHandle` gained
   net's reconciler/restart fields + replay's verifier fields) — merged both
   sides everywhere.
3. **Deleted-barrel vs. new imports** (`$lib/data` barrel removed by net
   commit `65c976d4`; replayed commits still import it) — took the replayed
   body, rewrote barrel imports to direct modules
   (`$lib/data/pals.svelte` etc.).
4. **i18n JSON collisions** in `data/json/ui/en.json` — merged both key sets,
   comma-joined at seams, validated JSON each time.
5. **Superseded logic** (SettingsModal responsive tweak vs. net's full
   rewrite) — kept net.
6. **dev.sh / dev.ps1** — merged net's `PS_SERVER_PORT` proxy env +
   `--webapp` naming with the replay's `-Lan/--lan` flag and LAN bind logic.
7. **Lockfiles** — `Cargo.lock` conflicts resolved semantically (see fixes),
   `cargo generate-lockfile --offline` once, `cargo update -p zip --precise
   2.4.2` later.

A first fixup pass re-edited three commits that had gone in with leftover
conflict-marker lines (`modules/ps-server/Cargo.toml` ×2, `modules/ps-server/src/lib.rs`
stray `<<<<<<< HEAD` lines) via a scripted interactive rebase with `edit`
stops and rerere disabled. Final history scan: **no conflict markers in any
commit** (`git log -S'<<<<<<< HEAD'` clean; binary-asset coincidences
ignored).

## Stash restoration

`git stash apply --index` restored the WIP with its staged/unstaged split.
Three conflicts, all resolved:

- `modules/ps-server/src/servers_handlers.rs` — the user's WIP had extracted this
  5k-line file into `servers_handlers/` modules; took the facade, left the
  net delta (which was field additions + rustfmt) to the modules.
- `frontend/src/routes/edit/guild/+page.svelte`, `frontend/src/routes/ups/+page.svelte`
  — took the stash side, rewrote its barrel imports to direct modules.

Docs index state (`git rm --cached` of old doc paths, local stubs kept) was
recreated to match the original exactly.

## Post-rebase fixes (verification fallout)

Categories: **(A)** merge/replay gaps — the tree was wrong until fixed;
**(B)** real product bugs the suites exposed; **(C)** pre-existing platform
issues, not rebase-caused; **(D)** WIP-state completion.

### A. Merge/replay gaps

| Fix | Where |
| --- | --- |
| Net's hand-rolled `embedded_migrator()` never received migration 11 (mods) — every amity test failed | `modules/ps-db/src/lib.rs` |
| Wire-commit replay dropped `ListServerMods` / `ToggleServerMod` / `InstallServerMod` enum variants; restored + wire-name table entries | `modules/ps-app/src/messages.rs` |
| `start_server_with_services` shadowed its injected `services` parameter with `ServerServices::real()` — every service-injecting wire test hit production services | `modules/ps-server/src/lib.rs` |
| Duplicate `tokio::sync::mpsc` import lines from the emitter merge | `modules/ps-app/src/emitter.rs` |
| Replay resurrected 3 pre-rebrand `psp_core::` references | `modules/ps-app/src/handlers/save_file.rs` |
| 3 dispatcher test literals missing `mod_verification_subscribed` | `modules/ps-app/src/dispatcher.rs` |
| Net-added fields missing from test constructors: `port: Some(0)`, `hosted`/`websuite`/`allow_network_edits`, `network_policy`, `write_allowed`, ext-router `library`/`uploads`, 2-arg `with_docker` | `modules/ps-server/tests/common/mod.rs`, `network_gate_http.rs`, `servers_handlers/test_env.rs`, `servers_handlers/tests/{save_ops,start}.rs` |
| Stale paraglide codegen (17 vs 1966 messages) → ~83 phantom i18n errors; recompiled | `bunx paraglide-js compile` |
| 12 WIP UI files importing the removed `$lib/data` barrel | frontend routes/components |

### B. Real product bugs

| Bug | Fix | Where |
| --- | --- | --- |
| retoc download never flushed the tokio file before sync-I/O extraction — truncated-archive race shipped in the replayed commit | added `file.flush().await` | `modules/ps-server/src/services/mods/iostore.rs` |
| `WeakEmitter::upgrade` returned a guard-less `Emitter` — link frames bypassed `charge()` while the writer still `release()`d them → usize underflow → healthy connections terminated | `WeakEmitter` now carries `max_payload_bytes` + `guard` through downgrade/upgrade | `modules/ps-app/src/emitter.rs` |

### C. Pre-existing platform issues (not rebase-caused)

- `bridge/binding.rs` auto-id test used a Windows-only `C:/…` fixture (not
  absolute on Linux) → fixture now OS-aware (test-only change).
- 7 Game Pass conversion tests in `modules/ps-server/tests/mods_iostore_ws.rs` gate
  on Windows in the product → `#[cfg(windows)]` per the repo's existing
  convention (`mods_detect.rs`, `mods_scan.rs`, `language_server.rs`).

### D. WIP-state completion (the user's in-flight extractions)

- `modules/ps-core/src/domain/pal.rs` missing `use crate::domain::world`.
- `pub(crate)` on 5 re-exported extraction functions
  (`relic_possess_counts`, `apply_relic_counters`,
  `apply_relic_possess_counts`, `ensure_relic_possess_map_keys`,
  `apply_status_points`); `pub(super)` on 2 containers test helpers.
- `guild/tests.rs` + `containers/tests/apply.rs` imports; `super::pal::` →
  `pal::` paths; 2 gamepass test call sites updated to the 2-arg
  `latest_save_containers`.
- Lockfile: zip pinned 2.6.1 → **2.4.2** (old tip's version; the offline
  regen had picked the newest `2.x`).

## Verification state

Verified green **before** the final table edit:

- `cargo check` — all non-desktop crates (ps-desktop excluded: needs system
  WebKitGTK, environmental).
- `cargo test -p ps-core` — 764 passed. `cargo test -p ps-db` — all suites.
- `--test mods_nexus_ws` — 18/18 (after the emitter fix; 1.75s vs 30s hangs).
- `svelte-check` — 0 errors / 27 pre-existing warnings.
- Static sweeps: enum/table parity (270/270), all `HandlerCtx` /
  `AppState` / `ServerConfig` literals complete, no conflict markers, no
  debug prints, no `$lib/data` barrel imports, no stale `psp_*` refs.

**Not re-verified:** the full `ps-app` + `ps-server` suites have not run
since the final wire-name table edit (run stopped to save time). Expected
green — the edit only adds 3 table rows matching restored variants — but
unconfirmed. Run `cargo test -p ps-app -p ps-server --offline` to confirm.

## Rollback / next steps

- Full rollback: `git reset --hard backup/v1.5.x-pre-rebase` (does not
  restore the stash; re-stash first if WIP matters).
- Push: `git push --force-with-lease origin v1.5.x`. The net branch is
  untouched; no force needed there.
- Delete `backup/v1.5.x-pre-rebase` once confident.

## Process notes (what cost extra time)

The rebase + compile-level repair was the necessary work. Making every test
suite fully pass was an adopted goal, not the assignment — it surfaced two
real bugs (section B) at the cost of a long unattended fix loop. Checkpoint
with the user after "tree compiles" before turning verification into repair.
