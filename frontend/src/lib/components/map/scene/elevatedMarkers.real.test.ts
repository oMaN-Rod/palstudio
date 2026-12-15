import { MercatorCoordinate, type Map as MLMap } from 'maplibre-gl';
import { Matrix4, Vector3 } from 'three';
import { describe, expect, it } from 'vitest';
import travel from '../../../../../../data/json/fast_travel_points.json';
import relics from '../../../../../../data/json/relics.json';
import { buildFastTravelFC, buildRelicFC } from '../features/features';
import { verticalScaleFactor } from '../geo/mercator';
import { cmPerPx, mapOf } from '../geo/utils';
import { markerCamera, markerHit, markerOffset, projectAnchor } from './elevatedMarkers';
import { bakeMapObjectInstances, composeMapObjectMatrices } from './objects/mapObjectLayer';
import { mapObjectPortalMatrix } from './objects/mapObjectPortal';

const points = Object.entries(travel).map(([guid, p]) => ({
	...p,
	guid,
	localized_name: p.fast_travel_point_id
}));
const collectibles = Object.entries(relics).map(([guid, p]) => ({
	...p,
	guid,
	localized_name: p.relic_type
}));
const markers = [
	...buildFastTravelFC(points, 'Tree').features,
	...buildRelicFC(collectibles, 'Tree').features
];
const sources = { ...travel, ...relics } as Record<string, { x: number; y: number; z: number }>;

describe('World Tree stacked surfaces', () => {
	it('keeps every actor altitude including towers far above terrain', () => {
		expect(buildFastTravelFC(points, 'Tree').features).toHaveLength(17);
		expect(markers.length).toBe(
			Object.values(sources).filter((p) => mapOf(p.x, p.y) === 'Tree').length
		);
		for (const f of markers) expect(f.properties.z).toBe(sources[f.properties.key].z);
	});
	for (const [pitch, bearing, lat] of [
		[0, 0, 0],
		[50, 70, 26],
		[80, -130, -65]
	]) {
		it('projects the icon onto the portal anchor at pitch ' + pitch, () => {
			const center = { lng: 0, lat };
			const matrix = new Matrix4()
				.makeRotationX((pitch * Math.PI) / 180)
				.multiply(new Matrix4().makeRotationZ((bearing * Math.PI) / 180))
				.multiply(new Matrix4().makeTranslation(-0.5, -0.5, 0));
			matrix.elements[7] = 0.3;
			const camera = markerCamera(
				{
					getCenter: () => center,
					getCanvas: () => ({ clientWidth: 1200, clientHeight: 800 }),
					transform: { getProjectionDataForCustomLayer: () => ({ mainMatrix: matrix.elements }) }
				} as unknown as MLMap,
				'Tree'
			);
			const scale =
				verticalScaleFactor(lat, cmPerPx('Tree')) *
				MercatorCoordinate.fromLngLat(center).meterInMercatorCoordinateUnits();
			for (const f of markers) {
				const { x, y, z } = sources[f.properties.key];
				const actual = camera(
					MercatorCoordinate.fromLngLat(f.geometry.coordinates),
					Number(f.properties.z)
				);
				const expected = new Vector3()
					.setFromMatrixPosition(mapObjectPortalMatrix(x, y, z, 'Tree', scale, 3))
					.applyMatrix4(matrix);
				expect(actual?.x).toBeCloseTo((1 + expected.x) * 600, 6);
				expect(actual?.y).toBeCloseTo((1 - expected.y) * 400, 6);
			}
		});
	}
	it('rejects hits on the old ground position, hidden layers and clipped points', () => {
		const feature = markers[0];
		const layer = 'fast-travel-icons';
		const hit = { feature, point: { x: 22, y: 50 }, layer, halfWidth: 15, halfHeight: 15 };
		expect(markerHit([hit], hit.point, [layer])).toBe(hit);
		expect(markerHit([hit], { x: 22, y: 170 }, [layer])).toBeNull();
		expect(markerHit([hit], hit.point, ['base-icons'])).toBeNull();
		expect(projectAnchor(new Matrix4().elements, 0, 0, 2, 600, 400)).toBeNull();
		expect(projectAnchor(new Matrix4().multiplyScalar(-1).elements, 0, 0, 0, 600, 400)).toBeNull();
	});
});

it('follows each actual World Tree statue part at game scale and enlarged sizes', () => {
	const center = { lng: 0, lat: 23 };
	const projection = new Matrix4()
		.makeRotationX(1.2)
		.multiply(new Matrix4().makeRotationZ(0.6))
		.multiply(new Matrix4().makeTranslation(-0.5, -0.5, 0));
	const camera = markerCamera(
		{
			getCenter: () => center,
			getCanvas: () => ({ clientWidth: 1440, clientHeight: 900 }),
			transform: { getProjectionDataForCustomLayer: () => ({ mainMatrix: projection.elements }) }
		} as unknown as MLMap,
		'Tree'
	);
	const cm =
		verticalScaleFactor(center.lat, cmPerPx('Tree')) *
		MercatorCoordinate.fromLngLat(center).meterInMercatorCoordinateUnits();
	for (const f of buildFastTravelFC(points, 'Tree').features) {
		const p = points.find((p) => p.guid === f.properties.key)!;
		for (const [watchtowerSize, fastTravelSize] of [
			[1, 1],
			[5, 20],
			[60, 60]
		]) {
			const offset = markerOffset(f, { watchtowerSize, fastTravelSize, palHeight: 0 });
			const actual = camera(MercatorCoordinate.fromLngLat(f.geometry.coordinates), p.z, offset);
			const parts = bakeMapObjectInstances(
				[
					{
						...p,
						actorClass: p.class,
						scale: f.properties.watchtower ? watchtowerSize : fastTravelSize,
						portalColor: '#fff',
						ringRadiusCm: 1,
						rot: [0, 0, 0]
					}
				],
				'Tree'
			);
			const statue = [...parts].find(([name]) => name.startsWith('SM_FastTravelStatue'))!;
			expect(statue).toBeDefined();
			const matrix = new Float32Array(16);
			expect(composeMapObjectMatrices(statue[1], cm, p.x, p.y, 1, matrix, 0)).toBe(1);
			const expected = new Vector3(matrix[12], matrix[13], matrix[14]).applyMatrix4(projection);
			expect(actual?.x).toBeCloseTo((1 + expected.x) * 720, 3);
			expect(actual?.y).toBeCloseTo((1 - expected.y) * 450, 3);
		}
	}
});
