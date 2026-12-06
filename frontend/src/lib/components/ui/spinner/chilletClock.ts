// A tiny, three.js-free handle on the Chillet loader's animation clock, so the
// /loadingpreview test page can freeze and scrub every loader without importing
// the renderer. `frozenAt` is milliseconds into the cycle, or null to run live.
export const chilletClock: { frozenAt: number | null } = { frozenAt: null };

/** One fill-and-drain sweep of the loader, in ms. */
export const CHILLET_CYCLE_MS = 2800;
