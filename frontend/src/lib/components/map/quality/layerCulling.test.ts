import { describe, expect, it } from 'vitest';
import {
	BAKED_STRIDE as OBJECT_STRIDE,
	composeMapObjectMatrices
} from '../scene/objects/mapObjectLayer';
import { composeInstanceMatrices, type SceneryLod } from '../scene/scenery/sceneryLayer';

// Scenery bakes 13 floats per instance: 0..1 mercator x/y, 12 the longest column.
const SCENERY_STRIDE = 13;

function sceneryBake(instances: { x: number; y: number; scale: number }[]): Float32Array {
	const baked = new Float32Array(instances.length * SCENERY_STRIDE);
	instances.forEach((inst, i) => {
		const o = i * SCENERY_STRIDE;
		baked[o] = inst.x;
		baked[o + 1] = inst.y;
		baked[o + 3] = baked[o + 7] = baked[o + 11] = inst.scale;
		baked[o + 12] = inst.scale;
	});
	return baked;
}

// geometryRadius 0.5, cmToMerc 1, 1 px per unit: an instance's on-screen diameter
// in px equals its scale, which keeps the thresholds below readable.
function compose(baked: Float32Array, lod: SceneryLod | null) {
	const target = new Float32Array((baked.length / SCENERY_STRIDE) * 16);
	return composeInstanceMatrices(baked, 0.5, 1, 1, target, 0, lod);
}

const lod = (overrides: Partial<SceneryLod> = {}): SceneryLod => ({
	centerX: 0,
	centerY: 0,
	halfWidth: 100,
	maxDistance: 300,
	minPixels: 10,
	falloff: 0,
	...overrides
});

describe('scenery distance culling', () => {
	it('keeps the flat size rule when no LOD is given', () => {
		const baked = sceneryBake([
			{ x: 0, y: 0, scale: 12 },
			{ x: 5000, y: 0, scale: 12 },
			{ x: 0, y: 0, scale: 5 }
		]);
		expect(compose(baked, null)).toBe(2);
	});

	it('drops everything past the draw distance', () => {
		const baked = sceneryBake([
			{ x: 0, y: 0, scale: 50 },
			{ x: 299, y: 0, scale: 50 },
			{ x: 301, y: 0, scale: 50 },
			{ x: 0, y: -400, scale: 500 }
		]);
		expect(compose(baked, lod())).toBe(2);
	});

	it('demands more size the further an instance is', () => {
		// falloff 1: at 3 half-widths the 10 px floor becomes 10 * (1 + 2) = 30 px.
		const baked = sceneryBake([
			{ x: 50, y: 0, scale: 11 },
			{ x: 300, y: 0, scale: 25 },
			{ x: 300, y: 0, scale: 31 }
		]);
		expect(compose(baked, lod({ falloff: 1, maxDistance: Infinity }))).toBe(2);
	});

	it('uses the tier floor instead of the default threshold', () => {
		const baked = sceneryBake([{ x: 0, y: 0, scale: 5 }]);
		expect(compose(baked, lod({ minPixels: 3 }))).toBe(1);
		expect(compose(baked, lod({ minPixels: 40 }))).toBe(0);
	});
});

describe('map object draw distance', () => {
	function objectBake(items: { x: number; y: number; cull: number }[]): Float32Array {
		const baked = new Float32Array(items.length * OBJECT_STRIDE);
		items.forEach((item, i) => {
			const o = i * OBJECT_STRIDE;
			baked[o + 3] = item.x;
			baked[o + 4] = item.y;
			baked[o + 5] = item.cull;
		});
		return baked;
	}
	const composeObjects = (baked: Float32Array, minCull: number, maxCull?: number) =>
		composeMapObjectMatrices(
			baked,
			1,
			0,
			0,
			minCull,
			new Float32Array((baked.length / OBJECT_STRIDE) * 16),
			0,
			maxCull
		);

	it('still raises every cull distance to the view radius', () => {
		const baked = objectBake([{ x: 900, y: 0, cull: 100 }]);
		expect(composeObjects(baked, 1000)).toBe(1);
	});

	it('caps the raised distance at the draw distance', () => {
		const baked = objectBake([
			{ x: 400, y: 0, cull: 100 },
			{ x: 900, y: 0, cull: 100 },
			{ x: 900, y: 0, cull: 5000 }
		]);
		// A view radius reaching the horizon (1e9) no longer draws everything.
		expect(composeObjects(baked, 1e9, 500)).toBe(1);
	});
});
