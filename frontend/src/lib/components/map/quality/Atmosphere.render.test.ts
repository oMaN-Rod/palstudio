import { render } from '@testing-library/svelte';
import type { Map as MLMap } from 'maplibre-gl';
import { expect, it, vi } from 'vitest';
import Atmosphere from './Atmosphere.svelte';

it('limits blur to the far band and resets the sky and blur on returning to 2D', async () => {
	const host = document.createElement('div');
	const canvas = document.createElement('canvas');
	host.append(canvas);
	const setSky = vi.fn();
	const map = { isStyleLoaded: () => true, setSky, getCanvas: () => canvas } as unknown as MLMap;
	const view = render(Atmosphere, {
		map,
		show3d: true,
		effectiveTier: 'high',
		pitch: 70,
		blur: true,
		fog: true
	});
	const band = () => host.querySelector<HTMLElement>('.map-distance-blur')!;
	expect(band().style.display).toBe('block');
	expect(parseFloat(band().style.height)).toBeGreaterThan(35);
	expect(parseFloat(band().style.height)).toBeLessThan(46);
	expect(setSky).toHaveBeenLastCalledWith(expect.objectContaining({ 'fog-color': '#8fa3b4' }));
	await view.rerender({ pitch: 10 });
	expect(band().style.display).toBe('none');
	await view.rerender({ pitch: 70, effectiveTier: 'potato' });
	expect(band().style.display).toBe('none');
	await view.rerender({ show3d: false, effectiveTier: 'high' });
	expect(band().style.display).toBe('none');
	expect(setSky).toHaveBeenLastCalledWith(expect.objectContaining({ 'fog-color': 'transparent' }));
	view.unmount();
	expect(host.childElementCount).toBe(1);
});
