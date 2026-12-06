---
name: palstudio-remote-signal
description: Work on PalStudio Signal (remote access over WebRTC) and the palstudio.app Cloudflare Worker — the broker (SignalRoom Durable Object), pairing codes and end-to-end crypto, TURN credential minting and the coturn relay, the desktop/server side in ps-server/src/signal, the browser client in frontend/src/lib/signal, what remote peers may do, env vars, the dev loop, and deploys.
---

# Remote access (Signal) and the Cloudflare Worker

**Signal** lets a browser (phone, another PC) drive a PalStudio desktop or
server that isn't reachable directly. The two sides meet through a signalling
broker on palstudio.app, pair with a short code, then talk WebRTC (direct
when possible, through a TURN relay otherwise). App frames on the data channel
are the same `{type, data}` frames as the WebSocket.

## Pieces

| Piece | Where |
|---|---|
| Worker entry: `/signal/ws` → room, `/signal/turn` → TURN creds, `/install` → UA router, everything else → static site (`ASSETS` = `ui_build/`) | `cloudflare/src/index.ts` |
| `SignalRoom` Durable Object: one room per pairing, one socket per role, admission, TTL, frame-size and rate limits | `cloudflare/src/room.ts`, `cloudflare/src/policy.ts` |
| TURN credential minting (HMAC, `<expiry>:ps` username; rate-limited by the `TURN_RATE` binding) | `cloudflare/src/turn.ts` |
| Worker config (route `palstudio.app`, `SIGNAL_ROOM` DO binding, assets, rate limit) | `cloudflare/wrangler.jsonc` |
| Host side (desktop/server): broker client, peer connection, framing, crypto, device manager, remote control | `modules/ps-server/src/signal/` (`broker_client.rs`, `peer.rs`, `framing.rs`, `crypto.rs`, `manager/`, `remote_ctl.rs`, `gamedata_source.rs`, `rest_source.rs`) + `signal_handlers/` |
| Paired devices | DB table from migration `0009_signal_devices.sql` |
| Browser client: session, transport, crypto, credential store, ctl framing, TURN fetch | `frontend/src/lib/signal/` (`session.svelte.ts`, `remoteTransport.svelte.ts`, `crypto.ts`, `credentialStore.ts`, `ctlFraming.ts`, `turnCredential.ts`, `remoteMode.svelte.ts`) |
| UI | `frontend/src/routes/signal/`, `states/signalState.svelte.ts` |
| TURN relay host (coturn, AlmaLinux/EL9) | `scripts/turn/provision.sh` + `turnserver.conf.tmpl` (run on the relay) |

## Rules that matter

- **Crypto:** keys come from the pairing code. Use `deriveKeys` /
  `deriveDeviceSealKey` so AES-GCM keys stay **non-extractable**; the raw
  helpers exist for test vectors (`lib/signal/vectors.json`). Rust and TS must
  agree byte-for-byte; the vectors test both.
- **Message size:** the host's SCTP stack caps outbound messages at 65,536
  bytes whatever the browser advertises. Larger frames vanish silently after
  `send_text` returns `Ok`. Anything big goes through the framing layer
  (`framing.rs` / `ctlFraming.ts`), never as one raw message.
- **Remote peers are restricted:** some message types are denied over a
  remote session (`ExtRouter::remote_allows`), e.g. uploads unless they name a
  finished upload. New server-side messages are reachable remotely only when
  you decide they should be.
- **Broker admission:** one socket per role per room; a second guest is
  accepted and then closed with a reason code (4010), because browsers can't
  read a failed upgrade's status.
- **Env:** `PS_SIGNAL_BROKER_URL` (default `wss://palstudio.app`; point it at
  a local wrangler for dev), `PS_SIGNAL_ALLOW_REMOTE_PAIRING` (allow pairing
  from non-local peers). Worker secrets/vars: `TURN_SECRET`, `TURN_URLS`,
  `TURN_TTL_SECONDS`. Never commit `TURN_SECRET`.

## Dev loop

- Windows: `.\dev.ps1 -Signal` runs the broker (`wrangler dev`, port 8787) +
  desktop + site (5175); `-LocalOnly` keeps it on localhost and `-LiveTurn`
  tests against the real relay.
- Anywhere: `(cd cloudflare && bun install --frozen-lockfile && bun run dev)`,
  then run the server with `PS_SIGNAL_BROKER_URL=ws://127.0.0.1:8787`.
- Tests: `(cd cloudflare && bun run test)` (install, policy, room, turn);
  `bunx vitest run src/lib/signal` in `frontend/`; Rust tests in the
  `signal_armed` and `signal_manager_ws` targets and in `signal/`
  (env-mutating tests take `SignalEnvGuard`).

## Deploys

`deploy-web.yml` (release, or manual) builds the site into `ui_build/`, copies
`install/desktop.*` in as `/install.sh`/`.ps1`, and runs `wrangler deploy`
(via `cloudflare/wrangler-action`). A Worker code change and a site change ship
together. Changing the DO class or bindings needs a wrangler migration, so
plan it; don't improvise in production.
