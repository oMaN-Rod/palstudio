import { describe, expect, it, vi } from 'vitest';
import { setPixelRatioQuietly } from './quietPixelRatio';

function fakeMap(withInternals: boolean) {
	const map = {
		setPixelRatio: vi.fn(),
		triggerRepaint: vi.fn(),
		stop: vi.fn()
	} as Record<string, unknown>;
	if (withInternals) {
		map._overridePixelRatio = null;
		map._resizeInternal = vi.fn();
		map._lostContextStyle = { style: null };
	}
	return map as typeof map & { setPixelRatio: ReturnType<typeof vi.fn>; triggerRepaint: ReturnType<typeof vi.fn> };
}

describe('setPixelRatioQuietly', () => {
	it('resizes the canvas without stopping an in-progress drag', () => {
		const map = fakeMap(true);
		setPixelRatioQuietly(map, 0.75);
		expect(map._overridePixelRatio).toBe(0.75);
		expect(map._resizeInternal).toHaveBeenCalledOnce();
		expect(map.triggerRepaint).toHaveBeenCalledOnce();
		expect(map.setPixelRatio).not.toHaveBeenCalled();
		expect(map.stop).not.toHaveBeenCalled();
	});

	it('leaves a lost WebGL context alone', () => {
		const map = fakeMap(true);
		map._lostContextStyle = { style: {} };
		setPixelRatioQuietly(map, 0.5);
		expect(map._resizeInternal).not.toHaveBeenCalled();
	});

	it('falls back to the public API when the internals are gone', () => {
		const map = fakeMap(false);
		setPixelRatioQuietly(map, 0.5);
		expect(map.setPixelRatio).toHaveBeenCalledWith(0.5);
	});
});
