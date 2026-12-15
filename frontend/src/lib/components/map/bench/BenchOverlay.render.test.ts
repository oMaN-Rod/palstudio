import { fireEvent, render } from '@testing-library/svelte';
import type { Map as MLMap } from 'maplibre-gl';
import { expect, it, vi } from 'vitest';
import BenchOverlay from './BenchOverlay.svelte';

const info = vi.hoisted(() => ({
	autoReset: true,
	reset: vi.fn(),
	render: { calls: 14, triangles: 900 },
	memory: { geometries: 11, textures: 4 }
}));
vi.mock('../scene/structures/structureLayer', () => {
	const renderer = { info };
	return { peekSharedRenderer: () => renderer };
});

it('times World Tree map paints and restores renderer counters after the tour', async () => {
	vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
	const log = vi.spyOn(console, 'log').mockImplementation(() => {});
	let paint: (() => void) | undefined;
	const map = {
		jumpTo: vi.fn(),
		once: (_name: string, handler: () => void) => setTimeout(handler, 1),
		on: (_name: string, handler: () => void) => {
			paint = handler;
		},
		off: (_name: string, handler: () => void) => {
			if (paint === handler) paint = undefined;
		},
		triggerRepaint: () => setTimeout(() => paint?.(), 20)
	};
	try {
		const view = render(BenchOverlay, { map: map as unknown as MLMap, area: 'Tree' });
		await fireEvent.click(view.getByText('run bench'));
		await vi.advanceTimersByTimeAsync(15000);
		expect(map.jumpTo).toHaveBeenCalledTimes(4);
		expect(view.getByText(/watchtower: 50.0 fps/).textContent).toContain('14 draws, 900 tris');
		expect(paint).toBeUndefined();
		expect(info.autoReset).toBe(true);
		view.unmount();
	} finally {
		log.mockRestore();
		vi.useRealTimers();
	}
});
