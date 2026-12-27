# PalStudio documentation

Entry point for everything under `docs/`. Agents should start at the repo
root's [AGENTS.md](../AGENTS.md); this tree carries the longer-form material
it links to.

| Path | Audience | Contents |
|---|---|---|
| [Arch/](Arch/README.md) | Agents + contributors | Architecture knowledge base: system overview, save-file pipeline, network policy stack, dated audits, tech-debt & optimization roadmap. House rule: architectural decisions and audits get a dated file here. |
| [guides/rust-dev-guide.md](guides/rust-dev-guide.md) | Backend contributors | Cargo workspace, everyday commands, test layout, server CLI, wire-contract harness, Docker, CI. |
| [../scripts/README.md](../scripts/README.md) | Contributors, maintainers | Every build, install and data-generator script: what it does and who calls it. |
| [plugins/README.md](plugins/README.md) | Plugin authors | Authoring guide: install, manifest, commands, capabilities, the built-in editor. |
| [plugins/api/](plugins/api/README.md) | Plugin authors | The complete runtime reference, one file per topic (manifest, capabilities, host API, runtime/sandbox, examples, editor). **Pinned by `modules/ps-plugin/tests/docs_plugin_api_md.rs`** — the test executes every Lua sample and verifies counts against the host, so editing these files is test-covered. |
| [mod/](mod/README.md) | Mod authors, Amity contributors | Palworld modding research (2026-12-07): mod kinds and the 1.0 Workshop loader, UE4SS + C++ toolchain, C++ DLL mod anatomy, finding variables/enums/IDs via reflection, a PS Amity deep-dive, and a getting-started plan. Research only, so unverified claims are marked. |
| [install.md](install.md) | Operators | Deployment & service installation (one-line installers, server bundles, network policy). The installers and README link here. |
| [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) | Everyone | What the GPL covers and what it doesn't (Palworld game data and assets), and the third-party software PalStudio uses. Linked from the README's License section. |

## House rules

1. **File size budget:** keep every file under ~700–900 lines (repo rule in
   root `AGENTS.md`) — humans and agents read whole files without blowing
   context windows. Split by topic when a file grows.
2. **Architecture goes to `Arch/`:** decisions, audits, postmortems — dated
   files, indexed in [Arch/README.md](Arch/README.md), updated in the same
   change that alters architecture.
3. **Docs with executable claims are tested:** `docs/plugins/api/` is pinned
   by a test that runs its samples against the real host. If you move or
   rename those files, update `API_DOC_FILES` in
   `modules/ps-plugin/tests/docs_plugin_api_md.rs`.
4. **Relative links only** inside this tree, so the docs work on GitHub, in
   editors, and in agents' file views alike.
