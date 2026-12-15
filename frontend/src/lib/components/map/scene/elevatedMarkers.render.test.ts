import type { Map as MLMap } from 'maplibre-gl';
import { expect, it, vi } from 'vitest';
import bosses from '../../../../../../data/json/bosses.json';
import { buildFastTravelFC, buildMapObjectFC } from '../features/features';
import { mountElevatedMarkers } from './elevatedMarkers';

// MapLibre creates a worker URL on import. jsdom has no Blob URL API.
vi.hoisted(() => {
	window.URL.createObjectURL ??= () => 'blob:maplibre-test';
});

it('moves picking with the projected sprite, honors filters and detaches the overlay', () => {
	const host = document.createElement('div');
	const ctx = {
		beginPath: vi.fn(),
		lineTo: vi.fn(),
		closePath: vi.fn(),
		fill: vi.fn(),
		stroke: vi.fn(),
		setTransform: vi.fn(),
		clearRect: vi.fn(),
		drawImage: vi.fn(),
		putImageData: vi.fn(),
		strokeText: vi.fn(),
		fillText: vi.fn()
	};
	const mock = vi
		.spyOn(HTMLCanvasElement.prototype, 'getContext')
		.mockReturnValue(ctx as unknown as CanvasRenderingContext2D);
	vi.stubGlobal('ImageData', class {});
	try {
		let render = () => {};
		const matrix = [1, 0, 0, 0, 0, 1, 0, 0, 0, 4, 1, 0, -0.5, -0.5, 0, 1];
		const map = {
			getCanvasContainer: () => host,
			getCanvas: () => ({ clientWidth: 800, clientHeight: 600 }),
			getZoom: () => 6,
			getCenter: () => ({ lng: 0, lat: 0 }),
			transform: { getProjectionDataForCustomLayer: () => ({ mainMatrix: matrix }) },
			getImage: () => ({
				pixelRatio: 1,
				data: { width: 48, height: 48, data: new Uint8Array(48 * 48 * 4) }
			}),
			on: vi.fn((_: string, callback: () => void) => {
				render = callback;
			}),
			off: vi.fn(),
			triggerRepaint: vi.fn(),
			project: vi.fn()
		};
		const overlay = mountElevatedMarkers(map as unknown as MLMap, 'Tree')!;
		const fc = buildFastTravelFC(
			[
				{
					guid: 'tower',
					class: 'BP_LevelObject_UnlockMapPoint_C',
					localized_name: 'Tower',
					x: 518250,
					y: -647298.5,
					z: 40000
				}
			],
			'Tree'
		);
		const layer = { fc, id: 'fast-travel', visible: true };
		overlay.update([layer], true);
		render();
		const pt = overlay.project('fast_travel', 'tower')!;
		expect(pt.y).toBeLessThan(180);
		render(); // static markers survive scenery-only repaints
		expect(ctx.drawImage).toHaveBeenCalledOnce();
		expect(ctx.fillText).toHaveBeenCalledOnce();
		expect(map.project).not.toHaveBeenCalled();
		const layers = ['fast-travel-icons'];
		expect(overlay.pick(pt, layers)?.feature.properties.key).toBe('tower');
		expect(overlay.pick({ x: 400, y: 300 }, layers)).toBeNull();
		matrix[12] = -0.25;
		render();
		expect(overlay.pick(pt, layers)).toBeNull();
		expect(overlay.pick({ x: pt.x + 100, y: pt.y }, layers)).toBeTruthy();
		overlay.update([layer], true, { watchtowerSize: 5, fastTravelSize: 20, palHeight: 0 });
		render();
		const enlarged = overlay.project('fast_travel', 'tower')!;
		expect(overlay.pick(enlarged, layers)?.feature.properties.key).toBe('tower');
		overlay.update([layer], true, { watchtowerSize: 1, fastTravelSize: 1, palHeight: 0 });
		render();
		const natural = overlay.project('fast_travel', 'tower')!;
		expect(natural.y).toBeGreaterThan(enlarged.y + 25);
		expect(overlay.pick(enlarged, layers)).toBeNull();
		expect(overlay.pick(natural, layers)?.feature.properties.key).toBe('tower');
		overlay.update([{ ...layer, visible: false }], false);
		render();
		expect(overlay.pick({ x: pt.x + 100, y: pt.y }, layers)).toBeNull();
		overlay.dispose();
		expect(map.off).toHaveBeenCalledWith('render', render);
		expect(host.children.length).toBe(0);

		// MainMap at (-790000, -36026), 4.3 zoom, 72° pitch, bearing 180°.
		// Captured from MapLibre's Mercator transform at 1440 × 900.
		matrix.splice(
			0,
			16,
			-18910.378906,
			0,
			0,
			0,
			0,
			9349.804688,
			9629.97656,
			9591.914063,
			0,
			28775.742187,
			-3128.969238,
			-3116.601807,
			8984.961914,
			-7353.097656,
			-6254.151367,
			-6193.502441
		);
		map.getCanvas = () => ({ clientWidth: 1440, clientHeight: 900 });
		const main = mountElevatedMarkers(map as unknown as MLMap, 'MainMap')!;
		const sky = Object.values(bosses).find(
			(p) => 'character_id' in p && p.character_id === 'BOSS_ElecSnail'
		)!;
		const mixed = buildMapObjectFC(
			[
				{ ...sky, pal: 'ElecSnail' },
				{ x: 0, y: 0, z: 500, pal: 'ground' }
			],
			'alpha_pal',
			'MainMap'
		);
		ctx.drawImage.mockClear();
		ctx.lineTo.mockClear();
		main.update([{ fc: mixed, id: 'alpha', visible: true }], false, {
			palSize: 20,
			palHeight: 0,
			fastTravelSize: 1,
			watchtowerSize: 1
		});
		render();
		expect(ctx.drawImage).toHaveBeenCalledOnce();
		expect(ctx.lineTo).toHaveBeenCalledTimes(32);
		const skyPoint = main.project('alpha_pal', mixed.features[0].properties.key)!;
		expect(skyPoint.x).toBeCloseTo(517.05, 1);
		expect(skyPoint.y).toBeCloseTo(184.42, 1);
		expect(main.pick({ x: 517, y: 184 }, ['alpha-icons'])?.feature.properties.key).toBe(
			mixed.features[0].properties.key
		);
		expect(main.pick({ x: 531, y: 490 }, ['alpha-icons'])).toBeNull();
		expect(main.project('alpha_pal', mixed.features[1].properties.key)).toBeUndefined();
		main.dispose();
	} finally {
		mock.mockRestore();
		vi.unstubAllGlobals();
	}
});
