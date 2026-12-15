---
name: palstudio-git-workflow
description: Commit, push and integrate work in the PalStudio repo safely — remotes and branches (v1.6.x working line, main, upstream v1.5.x, backup/*), merging main vs cherry-picking upstream into the restructured layout, directoryRenames, what must never be committed, pre-commit checks, and commit-message conventions.
---

# Git workflow

## Ground rules for agents

- **Commit or push only when the user asks.** Approval for one push doesn't
  carry over to the next.
- Check before you assume: `git status`, `git branch -vv`,
  `git log --oneline <a>..<b>`. The working tree may not match the branch
  being discussed.
- Never commit: `https-*.pem`, `.env` (incl. `frontend/.env`), `*.db`,
  `*.db-wal`, `*.db-shm`, `.dev/`, `ui_build/`, `node_modules/`, `target/`,
  signing or API keys. Scan `git status --short` for them before every commit.
- Never delete `backup/*` branches, stashes, or
  `modules/ps-server/backups/` without proving the content is kept elsewhere.
- Nothing already committed gets dropped silently during merges or
  cherry-picks. After a conflict, confirm both sides' intent survived.

## Remotes and branches

| Name | What |
|---|---|
| `origin` | `oMaN-Rod/palstudio` (renamed from `palworld-save-pal`; the old URL redirects, so a clone may still show it) |
| `apple` | A contributor fork. **Read-only**: fetch from it, never push |
| `v1.6.x` | The working line (renamed from `v1.5.x-opt` 2026-12-08): the restructured layout (`modules/`, `frontend/`, `cloudflare/`, `docker/`, `install/`) + networking + optimisation work. Tracks `origin/v1.6.x` |
| `main` | Upstream default branch. `v1.6.x` (then `v1.5.x-opt`) branched from it at `2d244ae9` |
| `v1.5.x` / `origin/v1.5.x` | Older line. Local `v1.5.x` was rebased and has diverged from `origin/v1.5.x` |
| `backup/*`, `research/*` | Safety snapshots and investigation branches |

## Bringing work in

- **From `origin/main` → merge.** `git fetch origin && git merge --no-ff
  origin/main`. This is the only thing that clears GitHub's "N commits
  behind"; cherry-picks get new hashes and leave the count unchanged. Keep
  this branch's own version (`[workspace.package]`) when main bumps it.
- **From upstream `origin/v1.5.x` → cherry-pick** only the new commits. A
  plain merge drags back pre-rebase duplicates.
- **Layout translation:** upstream still uses the old root layout (`ps-core/`,
  `ps-ui/`/`psp-ui/`, root `Dockerfile`, `install.sh`, `contract/`). With
  `git config merge.directoryRenames true` (set in the maintainer's clone; set
  it in yours), files upstream adds under old folders land in the new ones.
  Afterwards, check that nothing was recreated at an old path (`git status`,
  `ls`), and map stragglers by hand using
  `docs/Arch/restructure-2026-12-06.md`.
- After integrating: `cargo check --workspace --all-targets`, the wasm32
  check, `cargo test` for the touched crates, `bun run check`, and the
  frontend tests near the change. A change that already exists on this branch
  (a duplicate port) should be reverted, not kept twice.

## Before every commit

1. `git status --short`: nothing secret, generated or unrelated.
2. Rust: `rustfmt` on the files you changed,
   `cargo clippy --workspace --all-targets -- -D warnings`, tests
   (`palstudio-testing`).
3. UI: `bun run check` (0 errors).
4. Moved a path? `git grep` the old path across code, docs, workflows,
   `AGENTS.md` and `.skills/`.
5. Architecture change? A dated `docs/Arch/` note + an index line.

## Commit messages

- Imperative subject under ~72 chars ("Tidy the repo root: docker/,
  install/…"), blank line, then a body that explains *why* and lists the
  notable moves and caveats (what couldn't be verified).
- One logical change per commit where practical. A big mechanical move goes
  in its own commit, kept apart from behaviour changes, so review and
  `git log --follow` stay usable.
- Use `git mv` for moves so history follows.

## Pushing

`git push origin v1.6.x` (tracking is set). Never force-push a shared
branch unless the user explicitly asks. If a push is rejected, fetch and
integrate; never overwrite.
