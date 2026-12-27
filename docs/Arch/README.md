# docs/Arch — architecture knowledge base

Everything structural about PalStudio that an agent or contributor needs:
how the system is built, where data flows, what has been audited, and what
is known to be broken or slow. Part of [docs/](../README.md) — that index
points to the guides and plugin reference; this directory is the deep
architecture material.

**House rule:** every architectural decision, audit, postmortem, or
branch-specific deep dive gets a dated markdown file in this directory and an
index line below. Agents update the relevant file in the same change that
alters architecture. Keep files small — under ~900 lines each (repo rule,
see root `AGENTS.md`).

## Index

| File | Contents |
|---|---|
| [overview.md](overview.md) | System map: crates, request flow, UI transports, plugins, signal/amity, build & CI. |
| [map-rendering-2026-12-15.md](map-rendering-2026-12-15.md) | Sunreach icon projection, scenery detail selection, lighting and verification. |
| [save-files.md](save-files.md) | The `.sav` pipeline: PlM/Oodle, uesave, sessions & caches, write path, wasm path, pitfalls. |
| [networking.md](networking.md) | Network policy stack: listen modes, allowlists, HTTPS, Funnel, tiers, install tooling. |
| [networking-audit-2026-11-05.md](networking-audit-2026-11-05.md) | Dated audit of the networking work (then on `v1.5.x-install-networking`): findings, severity, fix status. |
| [rebase-report-2026-11-08.md](rebase-report-2026-11-08.md) | Dated report of rebasing `v1.5.x` onto the networking line. |
| [restructure-2026-12-06.md](restructure-2026-12-06.md) | The folder restructure: old → new path map, layout rules, what changed for the move, ignored files, build-speed work, rejected options, upstream cherry-picks, verification. |
| [breeding-engine-2026-12-06.md](breeding-engine-2026-12-06.md) | The breeding calculator: palcalc-parity child-species rules, the effort-ranked solver, wire-format additions, what is deliberately not modeled. |
| [amity-layout-2026-12-07.md](amity-layout-2026-12-07.md) | PS Amity's `mod/` regrouped into entry/runtime/unreal/checks/ops: old → new path map, header splits, verification. |
| [tech-debt.md](tech-debt.md) | File-size budget + outlier table, clutter inventory, optimization roadmap. |

## Conventions

- Topic docs state **which branch they describe** when behavior differs
  between branches. The `v1.5.x` / `v1.5.x-install-networking` split ended on
  2026-12-05: both lines are on `v1.5.x-opt`, so current docs describe that.
- Audit docs are append-mostly: fix statuses get updated, findings never get
  silently deleted.
- Diagrams live next to their doc; the legacy ecosystem write-up is one level
  up in the workspace root (`../../palworld-save-pal-ecosystem.md`) and
  predates the Rust migration — treat as historical.
