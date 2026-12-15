import { MercatorCoordinate, type Map as MLMap } from 'maplibre-gl';
import { Matrix4, Vector3 } from 'three';
import { expect, it } from 'vitest';
import bosses from '../../../../../../data/json/bosses.json';
import travel from '../../../../../../data/json/fast_travel_points.json';
import travelEn from '../../../../../../data/json/l10n/en/fast_travel_points.json';
import towers from '../../../../../../data/json/towers.json';
import { buildFastTravelFC, buildMapObjectFC } from '../features/features';
import { verticalScaleFactor } from '../geo/mercator';
import { groundPoints } from '../geo/sunreach';
import { cmPerPx, mapOf } from '../geo/utils';
import { buildMapLayerFC } from '../layers/mapLayerFeatures';
import { groundMarkers, markerCamera } from './elevatedMarkers';
import { palInstanceMatrix } from './pal/palLayer';
import { buildPalPortalFC } from './pal/palPortalFC';

const skyBosses = Object.values(bosses).flatMap((p) =>
	'spawner_id' in p && p.spawner_id.startsWith('skyisland_') && 'character_id' in p
		? [{ ...p, pal: p.character_id.replace(/^BOSS_/, '') }]
		: []
);

it('splits Sunreach icons and rings from ordinary mainland features only in 3D', () => {
	expect(skyBosses).toHaveLength(8);
	const beach = { x: -671901, y: -172407, z: -443, pal: 'test' };
	const points = [...skyBosses, beach];
	const fc = buildMapObjectFC(points, 'alpha_pal', 'MainMap');
	expect(groundMarkers(fc, false)).toBe(fc);
	expect(fc.features).toHaveLength(9);
	expect(groundMarkers(fc, true).features.map((f) => f.properties.pal)).toEqual(['test']);
	const rings = groundPoints(
		points.map((p) => ({ ...p, key: p.pal, defeated: false })),
		'MainMap',
		true
	);
	expect(buildPalPortalFC(rings, [], 'MainMap', 20).features).toHaveLength(1);
	expect(groundPoints([{ ...skyBosses[0], z: 0 }], 'MainMap', true)).toHaveLength(1);
});

it('uses MainMap and absolute heights for the named Sunreach watchtower, travel sites and tower boss', () => {
	const entries = Object.entries(travel)
		.map(([guid, p]) => ({
			...p,
			guid,
			localized_name:
				(travelEn as Record<string, { localized_name: string }>)[guid]?.localized_name ?? ''
		}))
		.filter(
			(p) =>
				p.localized_name === 'Sunreach Watchtower' ||
				p.fast_travel_point_id.startsWith('SkyIsland_')
		);
	expect(entries).toHaveLength(7);
	const fc = buildFastTravelFC(entries, 'MainMap');
	expect(groundMarkers(fc, true).features).toHaveLength(0);
	expect(fc.features.map((f) => f.properties.z)).toEqual(entries.map((p) => p.z));
	const key = 'BOSS_BATTLE_NAME_SorajimaBoss';
	const tower = buildMapLayerFC(
		'tower_boss',
		{ shape: 'keyed', points: [{ key, entry: towers[key] }] },
		'MainMap'
	);
	expect(tower.features[0].properties.z).toBe(towers[key].z);
	expect(groundMarkers(tower, true).features).toHaveLength(0);
});

it('projects every sky boss onto the same point as the rendered Pal, including height overrides', () => {
	const fc = buildMapObjectFC(skyBosses, 'alpha_pal', 'MainMap');
	for (const pitch of [0, 35, 72, 80])
		for (const bearing of [0, 90, 180]) {
			const center = { lng: -9, lat: -66 };
			const matrix = new Matrix4()
				.makeRotationX((-pitch * Math.PI) / 180)
				.multiply(new Matrix4().makeRotationZ((bearing * Math.PI) / 180))
				.multiply(new Matrix4().makeTranslation(-0.5, -0.78, 0));
			matrix.elements[7] = 0.22;
			const project = markerCamera(
				{
					getCenter: () => center,
					getCanvas: () => ({ clientWidth: 1337, clientHeight: 712 })
				} as unknown as MLMap,
				'MainMap',
				matrix.elements
			);
			const cm =
				verticalScaleFactor(center.lat, cmPerPx('MainMap')) *
				MercatorCoordinate.fromLngLat(center).meterInMercatorCoordinateUnits();
			for (const [i, p] of skyBosses.entries())
				for (const height of [0, 1500]) {
					expect(mapOf(p.x, p.y)).toBe('MainMap');
					const f = fc.features[i];
					expect(f.properties.z).toBe(p.z);
					const anchor = MercatorCoordinate.fromLngLat(f.geometry.coordinates);
					const icon = project(anchor, Number(f.properties.z), [0, 0, height]);
					const model = palInstanceMatrix(p.x, p.y, p.z, 0, 'MainMap', cm, 15, height);
					const expected = new Vector3().setFromMatrixPosition(model).applyMatrix4(matrix);
					expect(icon?.x).toBeCloseTo((1 + expected.x) * 668.5, 5);
					expect(icon?.y).toBeCloseTo((1 - expected.y) * 356, 5);
					if (pitch > 35) expect(icon!.y).toBeLessThan(project(anchor, 0)!.y - 5);
				}
		}
});
