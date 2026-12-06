# PalStudio agent skills

Task-focused guides for AI agents (and humans) working in this repository.
Each skill is a folder holding one `SKILL.md`, with YAML front matter
(`name`, `description`) followed by the guide. Any agent can read them:
`AGENTS.md` at the repo root points here, and these files never live under
`.claude/` or any other tool-specific folder.

**How to use them:** read `AGENTS.md` first (the non-negotiable rules), then
open the skill(s) whose description matches the task. Start with
`palstudio-orientation` if you don't know the repo yet. Skills summarise and
point; when a skill and the code disagree, the code wins, so fix the skill in
the same change.

| Skill | Read it when you… |
|---|---|
| [palstudio-orientation](palstudio-orientation/SKILL.md) | are new to the repo, need to find where something lives, or want the safety rules in one place |
| [palstudio-dev-scripts](palstudio-dev-scripts/SKILL.md) | run the app from source with `dev.sh` / `dev.ps1` (modes, flags, ports, `.dev/`) |
| [palstudio-building](palstudio-building/SKILL.md) | build desktop, AppImage, web or SPA artifacts, or touch CI workflows |
| [palstudio-release-install](palstudio-release-install/SKILL.md) | cut a release, change the installers, the signing key, or palstudio.app/install |
| [palstudio-docker](palstudio-docker/SKILL.md) | build, run, publish or change the Docker image and compose files |
| [palstudio-rust-backend](palstudio-rust-backend/SKILL.md) | work in the Cargo workspace: crates, the dispatcher, adding a message type, DB migrations |
| [palstudio-testing](palstudio-testing/SKILL.md) | run or add tests (Rust, wire contract, vitest, Playwright, Worker, installers) |
| [palstudio-frontend](palstudio-frontend/SKILL.md) | work in the SvelteKit UI: routes, states, transports, aliases, i18n |
| [palstudio-save-files](palstudio-save-files/SKILL.md) | read, edit or write Palworld saves, backups, sav↔json |
| [palstudio-map](palstudio-map/SKILL.md) | work on the interactive 2D/3D map: layers, scene, quality, performance |
| [palstudio-breeding](palstudio-breeding/SKILL.md) | work on the breeding calculator, solver or breeding data |
| [palstudio-game-data](palstudio-game-data/SKILL.md) | need game data (`data/json/`), generators, l10n, models or map tiles |
| [palstudio-networking](palstudio-networking/SKILL.md) | touch listen modes, allowlists, PIN, HTTPS, Tailscale/Funnel, `PS_*` env vars |
| [palstudio-remote-signal](palstudio-remote-signal/SKILL.md) | work on remote access (WebRTC Signal), the Cloudflare Worker, TURN |
| [palstudio-plugins](palstudio-plugins/SKILL.md) | write or change Lua plugins, the plugin host, capabilities, the editor |
| [palstudio-mods-amity](palstudio-mods-amity/SKILL.md) | work on the mod manager, Nexus, game-server management or the PS Amity live bridge |
| [palstudio-git-workflow](palstudio-git-workflow/SKILL.md) | commit, push, merge `main`, cherry-pick upstream, or review what is where |

## Keeping skills healthy

- One topic per skill; keep each file well under the repo's ~700–900 line
  budget, which here means a few hundred lines at most. Split a skill rather
  than grow it.
- Add a new skill as `.skills/<name>/SKILL.md` with `name:` equal to the
  folder name, then add a row to the table above.
- When you move or rename something a skill names (a path, flag, command,
  message type), update the skill in the same commit. `git grep` across
  `.skills/` for the old name.
- Record facts, not history: dated decisions belong in `docs/Arch/`.
