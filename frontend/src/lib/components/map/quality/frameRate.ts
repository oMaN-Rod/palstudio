import { stepTier, tierRank, type QualityTier } from './mapQuality';

// MapLibre only draws while something changes, so frame times are measured
// between consecutive renders and a gap longer than this is the map going
// idle, not a slow frame. Without it a still map would read as ~0 fps.
export const IDLE_GAP_MS = 250;
export const FPS_WINDOW_MS = 1000;

/**
 * Frames per second over the last second of *active* rendering. Feed it the
 * timestamp of every map render; `fps` is null until a second's worth of
 * consecutive frames has been seen, and goes back to null when the map idles.
 */
export function createFrameRateMeter(windowMs = FPS_WINDOW_MS, idleGapMs = IDLE_GAP_MS) {
	let frames: number[] = [];
	return {
		frame(now: number): number | null {
			const last = frames[frames.length - 1];
			if (last !== undefined && now - last > idleGapMs) frames = [];
			frames.push(now);
			while (frames.length > 1 && now - frames[0] > windowMs) frames.shift();
			return this.fps;
		},
		get fps(): number | null {
			if (frames.length < 2) return null;
			const span = frames[frames.length - 1] - frames[0];
			if (span < windowMs * 0.5) return null;
			return ((frames.length - 1) * 1000) / span;
		},
		reset() {
			frames = [];
		}
	};
}

export const AUTO_DOWN_FPS = 28;
export const AUTO_UP_FPS = 55;
export const AUTO_DOWN_AFTER_MS = 1500;
export const AUTO_UP_AFTER_MS = 6000;
export const AUTO_COOLDOWN_MS = 3000;

/**
 * Picks the tier to render at from measured frame rates: drops a step after
 * 1.5 s below 28 fps, climbs back a step after 6 s above 55 fps, never above
 * the tier the user chose (`ceiling`), and waits 3 s after any change so the
 * new tier's own frames decide the next move. Slow frames are punished fast,
 * spare headroom is spent slowly, which keeps it from oscillating.
 */
export function createAutoQuality(ceiling: QualityTier) {
	let current: QualityTier = ceiling;
	let top: QualityTier = ceiling;
	let slowSince: number | null = null;
	let fastSince: number | null = null;
	let changedAt = -Infinity;

	return {
		get tier(): QualityTier {
			return current;
		},
		setCeiling(next: QualityTier) {
			top = next;
			current = next;
			slowSince = fastSince = null;
			changedAt = -Infinity;
		},
		/** Returns the new tier when it changes, else null. */
		sample(fps: number | null, now: number): QualityTier | null {
			if (fps === null) {
				slowSince = fastSince = null;
				return null;
			}
			if (now - changedAt < AUTO_COOLDOWN_MS) return null;

			if (fps < AUTO_DOWN_FPS) {
				fastSince = null;
				slowSince ??= now;
				if (now - slowSince >= AUTO_DOWN_AFTER_MS && tierRank(current) > 0) {
					return change(stepTier(current, -1), now);
				}
			} else if (fps > AUTO_UP_FPS) {
				slowSince = null;
				fastSince ??= now;
				if (now - fastSince >= AUTO_UP_AFTER_MS && tierRank(current) < tierRank(top)) {
					return change(stepTier(current, 1), now);
				}
			} else {
				slowSince = fastSince = null;
			}
			return null;
		}
	};

	function change(next: QualityTier, now: number): QualityTier {
		current = next;
		changedAt = now;
		slowSince = fastSince = null;
		return next;
	}
}
