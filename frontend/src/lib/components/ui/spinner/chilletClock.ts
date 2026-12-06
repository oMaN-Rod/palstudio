// A tiny, renderer-free handle on the Chillet loader's animation clock, so the
// /loadingpreview test page can freeze and scrub every loader without importing
// the renderer. `frozenAt` is milliseconds into the cycle, or null to run live.
// Setting it notifies listeners, which is how the value reaches the renderer
// when that runs in a worker.

/** One fill-and-drain sweep of the loader, in ms. */
export const CHILLET_CYCLE_MS = 2800;

let frozen: number | null = null;
const listeners = new Set<(frozenAt: number | null) => void>();

export const chilletClock = {
	get frozenAt(): number | null {
		return frozen;
	},
	set frozenAt(value: number | null) {
		frozen = value;
		for (const listener of listeners) listener(value);
	}
};

export function onChilletClock(listener: (frozenAt: number | null) => void): () => void {
	listeners.add(listener);
	return () => listeners.delete(listener);
}
