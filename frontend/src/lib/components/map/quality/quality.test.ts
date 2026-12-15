import { describe, expect, it } from 'vitest';
import {
	AUTO_COOLDOWN_MS,
	AUTO_DOWN_AFTER_MS,
	AUTO_UP_AFTER_MS,
	createAutoQuality,
	createFrameRateMeter
} from './frameRate';
import {
	distanceBlurBand,
	fogDistance,
	IMAGE_PRESETS,
	IMAGE_QUALITIES,
	isImageQuality,
	isMotionScale,
	isQualityTier,
	layerQuality,
	lodMinPixels,
	MIN_PIXEL_RATIO,
	motionPixelRatio,
	QUALITY_PRESETS,
	QUALITY_TIERS,
	resolvePixelRatio,
	stepTier,
	UNLIMITED_FOG_DISTANCE
} from './mapQuality';

describe('quality presets', () => {
	it('get strictly more generous from potato to epic', () => {
		for (let i = 1; i < QUALITY_TIERS.length; i++) {
			const lower = QUALITY_PRESETS[QUALITY_TIERS[i - 1]];
			const higher = QUALITY_PRESETS[QUALITY_TIERS[i]];
			expect(higher.drawDistance).toBeGreaterThan(lower.drawDistance);
			expect(higher.palDrawDistance).toBeGreaterThan(lower.palDrawDistance);
			expect(higher.minPixels).toBeLessThan(lower.minPixels);
			expect(higher.lodFalloff).toBeLessThan(lower.lodFalloff);
			expect(higher.palMinPixels).toBeLessThan(lower.palMinPixels);
			expect(higher.despawnMs).toBeGreaterThan(lower.despawnMs);
		}
	});

	it('never cull anything a flat, top-down view shows', () => {
		// A flat view reaches at most its corner: ~1.2 half-widths on a 16:9 screen,
		// ~1.45 on a phone held upright.
		for (const tier of QUALITY_TIERS) {
			expect(QUALITY_PRESETS[tier].drawDistance).toBeGreaterThan(1.5);
		}
	});

	it('only epic draws to the horizon', () => {
		expect(QUALITY_PRESETS.epic.drawDistance).toBe(Infinity);
		expect(QUALITY_PRESETS.max.drawDistance).toBeLessThan(Infinity);
	});

	it('recognise and step tiers, clamped at both ends', () => {
		expect(isQualityTier('medium')).toBe(true);
		expect(isQualityTier('ultra')).toBe(false);
		expect(stepTier('medium', 1)).toBe('high');
		expect(stepTier('potato', -1)).toBe('potato');
		expect(stepTier('epic', 1)).toBe('epic');
	});
});

describe('image quality', () => {
	it('lowers the canvas resolution below high', () => {
		expect(resolvePixelRatio('low', false, 2)).toBeCloseTo(1.2);
		expect(resolvePixelRatio('medium', false, 2)).toBeCloseTo(1.6);
		expect(resolvePixelRatio('high', false, 2)).toBe(2);
	});

	it('holds native resolution for sharp icons', () => {
		expect(resolvePixelRatio('low', true, 2)).toBe(2);
		expect(resolvePixelRatio('medium', true, 1)).toBe(1);
	});

	it('stays within sane bounds', () => {
		expect(resolvePixelRatio('low', false, 0.5)).toBe(0.5);
		expect(resolvePixelRatio('high', false, 4)).toBe(3);
		expect(resolvePixelRatio('high', false, Number.NaN)).toBe(1);
	});

	it('gets sharper from low to high, and only high anti-aliases', () => {
		expect(IMAGE_PRESETS.low.renderScale).toBeLessThan(IMAGE_PRESETS.medium.renderScale);
		expect(IMAGE_PRESETS.medium.renderScale).toBeLessThan(IMAGE_PRESETS.high.renderScale);
		expect(IMAGE_QUALITIES.filter((q) => IMAGE_PRESETS[q].antialias)).toEqual(['high']);
		expect(isImageQuality('medium')).toBe(true);
		expect(isImageQuality('potato')).toBe(false);
	});
});

describe('distance LOD', () => {
	it('keeps the floor inside the first half-width and grows past it', () => {
		const high = QUALITY_PRESETS.high;
		expect(lodMinPixels(high, 0)).toBe(high.minPixels);
		expect(lodMinPixels(high, 1)).toBe(high.minPixels);
		expect(lodMinPixels(high, 3)).toBeCloseTo(high.minPixels * (1 + 2 * high.lodFalloff));
	});

	it('is flat on epic', () => {
		expect(lodMinPixels(QUALITY_PRESETS.epic, 50)).toBe(QUALITY_PRESETS.epic.minPixels);
	});

	it('fades over the draw distance, or a fixed distance when unlimited', () => {
		expect(fogDistance(QUALITY_PRESETS.medium)).toBe(QUALITY_PRESETS.medium.drawDistance);
		expect(fogDistance(QUALITY_PRESETS.epic)).toBe(UNLIMITED_FOG_DISTANCE);
		expect(layerQuality('high', false).fog).toBeNull();
		expect(layerQuality('high', true).fog?.distance).toBe(QUALITY_PRESETS.high.drawDistance);
	});
});

describe('distanceBlurBand', () => {
	it('appears only once the camera tilts and grows with it', () => {
		expect(distanceBlurBand('high', 0)).toBeNull();
		expect(distanceBlurBand('high', 25)).toBeNull();
		expect(distanceBlurBand('high', 25.1)!.blurPx).toBeLessThan(0.01);
		const mid = distanceBlurBand('high', 50)!;
		const steep = distanceBlurBand('high', 75)!;
		expect(steep.coverage).toBeGreaterThan(mid.coverage);
		expect(steep.blurPx).toBeGreaterThan(mid.blurPx);
		expect(steep.coverage).toBeLessThan(0.5);
	});

	it('is off on potato', () => {
		expect(distanceBlurBand('potato', 80)).toBeNull();
	});
});

describe('createFrameRateMeter', () => {
	it('reports the rate over a second of continuous frames', () => {
		const meter = createFrameRateMeter();
		let fps: number | null = null;
		for (let t = 0; t <= 1000; t += 20) fps = meter.frame(t);
		expect(fps).toBeCloseTo(50, 0);
	});

	it('says nothing until it has enough frames, and forgets an idle gap', () => {
		const meter = createFrameRateMeter();
		expect(meter.frame(0)).toBeNull();
		expect(meter.frame(16)).toBeNull();
		for (let t = 32; t <= 1000; t += 16) meter.frame(t);
		expect(meter.fps).not.toBeNull();
		expect(meter.frame(5000)).toBeNull();
	});
});

describe('createAutoQuality', () => {
	function feed(auto: ReturnType<typeof createAutoQuality>, fps: number, from: number, to: number) {
		const changes: string[] = [];
		for (let t = from; t <= to; t += 100) {
			const next = auto.sample(fps, t);
			if (next) changes.push(next);
		}
		return changes;
	}

	it('steps down after sustained slow frames', () => {
		const auto = createAutoQuality('high');
		expect(feed(auto, 20, 0, AUTO_DOWN_AFTER_MS - 200)).toEqual([]);
		expect(feed(auto, 20, AUTO_DOWN_AFTER_MS, AUTO_DOWN_AFTER_MS)).toEqual(['medium']);
	});

	it('waits out the cooldown before deciding again', () => {
		const auto = createAutoQuality('high');
		feed(auto, 20, 0, AUTO_DOWN_AFTER_MS);
		expect(auto.tier).toBe('medium');
		expect(
			feed(auto, 20, AUTO_DOWN_AFTER_MS + 100, AUTO_DOWN_AFTER_MS + AUTO_COOLDOWN_MS - 100)
		).toEqual([]);
	});

	it('climbs back slowly, never past the chosen tier', () => {
		const auto = createAutoQuality('medium');
		feed(auto, 20, 0, AUTO_DOWN_AFTER_MS);
		expect(auto.tier).toBe('low');
		const start = AUTO_DOWN_AFTER_MS + AUTO_COOLDOWN_MS;
		const changes = feed(auto, 60, start, start + AUTO_UP_AFTER_MS * 4);
		expect(changes).toEqual(['medium']);
		expect(auto.tier).toBe('medium');
	});

	it('ignores idle periods and steady frame rates', () => {
		const auto = createAutoQuality('high');
		expect(feed(auto, 40, 0, 20000)).toEqual([]);
		expect(auto.sample(null, 30000)).toBeNull();
		expect(auto.tier).toBe('high');
	});

	it('resets when the user picks a new ceiling', () => {
		const auto = createAutoQuality('high');
		feed(auto, 20, 0, AUTO_DOWN_AFTER_MS);
		auto.setCeiling('epic');
		expect(auto.tier).toBe('epic');
	});
});

describe('resolution while moving', () => {
	it('scales only while moving, and never below the floor', () => {
		expect(motionPixelRatio(2, 0.5, false)).toBe(2);
		expect(motionPixelRatio(2, 0.5, true)).toBe(1);
		expect(motionPixelRatio(2, 0.75, true)).toBe(1.5);
		expect(motionPixelRatio(2, 1, true)).toBe(2);
		expect(motionPixelRatio(0.6, 0.5, true)).toBe(MIN_PIXEL_RATIO);
		expect(isMotionScale(0.75)).toBe(true);
		expect(isMotionScale(0.6)).toBe(false);
	});
});
