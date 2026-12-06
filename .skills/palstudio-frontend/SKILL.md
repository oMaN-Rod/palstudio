---
name: palstudio-frontend
description: Work in PalStudio's SvelteKit UI (frontend/) — stack (Svelte 5 runes, SvelteKit static adapter, Skeleton 3, Tailwind 4, MapLibre, three.js, Monaco), folder layout, path aliases, state singletons, the three transports, calling the backend, URL state, build-target flags, i18n with Paraglide, and UI conventions.
---

# Frontend (`frontend/`)

## Stack

Svelte 5 (runes: `$state`, `$derived`, `$effect`, `$props`), SvelteKit 2 with
`adapter-static` (output `../ui_build`, fallback `404.html`), Skeleton UI 3 +
Tailwind 4, MapLibre GL 5 + three.js (map), Monaco (plugin/raw editors),
Paraglide 2 (i18n), Vite 7, vitest 3, Playwright. The package manager is
**bun**; run commands from `frontend/`.

## Layout

```
frontend/src/
├── routes/            One folder per page: edit, map, breeding, gps, overview, presets,
│                      ups, servers, mods, plugins, network, signal, live, blueprints,
│                      registry, upload, tools, editor, wiki, docs, settings-ish pages…
├── lib/
│   ├── components/    UI by feature (map/, breeding/, pal/, player/, mods/, servers/,
│   │                  signal/, layout/, modals/, ui/ shared primitives, …)
│   ├── states/        App-wide reactive singletons (*State.svelte.ts) + the transports
│   ├── data/          Game-data caches (pals, items, skills, …) as reactive modules
│   ├── ws/            dispatcher.ts + handlers/ for frames pushed by the backend
│   ├── types/         Shared types; ws.ts holds the MessageType enum
│   ├── utils/         Helpers (websocketUtils.sendAndWait, urlState, platform, …)
│   ├── worker/        Web Worker host for the wasm engine + ooz + SQLite OPFS bridge
│   ├── wasm/ps/       Generated wasm-pack output (never edit)
│   ├── signal/        WebRTC remote-access client
│   ├── breeding/      Breeding API + dendrogram
│   ├── i18n/          Locale runtime/routing helpers
│   └── theme/, docs/, plugins/, fs/, actions/, partners/
├── paraglide/         Generated i18n runtime (alias $i18n) — never edit
static/                maps/ tiles + DEM + scenery bins, models/ (.glb), data/json/ (generated)
scripts/               UI build helpers (.env writers, sitemap, pruning, output checks)
tests/                 Playwright: e2e/, mods/, responsive/
```

## Path aliases (`svelte.config.js`)

`$lib`, `$components` → `src/lib/components`, `$states`, `$ws`, `$types`,
`$utils`, `$theme`, `$docs`, `$i18n` → `src/paraglide`.

## State

- Singletons live in `src/lib/states/` and are reached through getters such as
  `getAppState()`, `getModalState()` and `getToastState()` (from `$states`).
  `appState` holds the loaded save, players, guilds and settings.
- Game-data modules in `src/lib/data/` (e.g. `$lib/data/pals.svelte`). Import
  the module you need directly; there's no barrel.
- Files that use runes outside components end in `.svelte.ts`.

## Talking to the backend

- `sendAndWait<T>(MessageType.X, data)` from `$lib/utils/websocketUtils`.
  Request and response are paired per message type. Feature APIs wrap it (e.g.
  `src/lib/breeding/api.ts`).
- Frames the server pushes on its own (progress, live updates) go to handlers
  in `src/lib/ws/handlers/`, registered in `ws/dispatcher.ts`.
- Add a new message on both sides: see `palstudio-rust-backend` → "Adding a
  message type".

### Three transports, one interface (`states/websocketState.svelte.ts`)

1. **WebSocket** `/ws/{client_id}`: desktop, server, Docker. Same-origin
   unless `PUBLIC_WS_URL` is set.
2. **Worker** (`VITE_TRANSPORT=worker`): the webapp. The Rust engine runs as
   wasm in a Web Worker (`workerTransport.svelte.ts`, `lib/worker/`), with
   SQLite in OPFS. Server-only features (mods, servers, signal hosting, the
   live bridge) don't exist here.
3. **Signal**: WebRTC to a remote PalStudio (`lib/signal/`).

### Build-target flags (`src/lib/utils/platform.ts`)

`isWebBuild` (worker webapp), `isTauri()`, `desktopChrome()`, `osFamily()`.
Gate features that need a native backend with these; never assume a server
exists.

## URL state

`queryParam(name, allowed, fallback)` (`$lib/utils/urlState.svelte`) keeps
UI state such as tabs and modes in the query string (e.g. breeding `?mode=`),
so it survives reloads and links work. The picked value shows immediately and
yields to Back/links afterwards. Prefer it over ad-hoc `$state` for anything
worth linking.

## i18n (Paraglide)

- `import * as m from '$i18n/messages';` → `m.breeding_tabs_direct()`.
- Source strings: `data/json/ui/{locale}.json` (maintained by hand, unlike the
  rest of `data/json/`). Config: `frontend/project.inlang/settings.json`. Base
  locale `en`; 16 locales.
- Add a key to `en.json` (other locales fall back) and use it via `m.key()`.
  Never hardcode user-facing English. `bun run machine-translate` drafts the
  other locales.
- The game's own names (pals, items, skills) come from `data/json/l10n/<lang>/`
  through the data modules, not from Paraglide.

## Conventions

- Keep files under ~700–900 lines. Pages split into `+page.svelte` plus
  `<page>Helpers.ts` and a `components/` folder (see `routes/breeding/`).
- Tests sit next to the code (`*.test.ts`; components use `*.render.test.ts`).
- The phone layout matters: check narrow widths (Playwright `responsive/`).
- Run `bun run check` before finishing (0 errors).
- `frontend/.env` is written by `dev.sh`/`dev.ps1` and the build scripts.
  Don't commit it.

## Loading indicators

- `<Spinner />` (`$components/ui`) is the default loader everywhere: the
  spinning lamball.
- `<ChilletLoader />` (`$components/ui`, `ui/spinner/`) is an opt-in,
  self-contained loader: Chillet's head cut live from the game model
  (`chilletModel.ts`) and drawn as a themed hologram in a Web Worker
  (`chilletWorker.ts`, falls back to the main thread via `chilletRenderer.ts`).
  Props: `class` (size, default `size-10`), `tone`
  (`primary | secondary | tertiary | current`), `label`. Before the head is
  ready, and without WebGL, it shows a CSS silhouette
  (`chillet-silhouette.webp`). Drop it in where you want it; nothing else
  needs wiring.
