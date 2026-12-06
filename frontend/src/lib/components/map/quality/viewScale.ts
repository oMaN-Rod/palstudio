import { MercatorCoordinate, type Map as MLMap } from 'maplibre-gl';
import { lngLatToPixel } from '../geo/mercator';
import { pixelToWorld, type MapArea } from '../geo/utils';

/**
 * The yardstick every quality distance is measured in: where the view is
 * centred, and the ground distance from there to the right edge of the
 * screen at the centre's depth ("one half-width"), in both mercator units
 * (what the scenery shader and matrices use) and world centimetres (what pal
 * and map-object positions use). Measured at the centre's depth rather than
 * from getBounds(), which in a tilted view reaches the horizon.
 */
export type ViewScale = {
	centerMerc: { x: number; y: number };
	halfWidthMerc: number;
	centerWorld: { x: number; y: number };
	halfWidthWorld: number;
};

export function measureView(map: MLMap, area: MapArea): ViewScale | null {
	// Test stubs (and a map torn down mid-frame) have no projection.
	if (typeof map.unproject !== 'function' || typeof map.project !== 'function') return null;
	const container = map.getContainer?.();
	const width = container?.clientWidth ?? 0;
	const height = container?.clientHeight ?? 0;
	if (width <= 0 || height <= 0) return null;

	const center = map.getCenter();
	const centerPoint = map.project(center);
	const y = Number.isFinite(centerPoint.y) ? centerPoint.y : height / 2;
	const edge = map.unproject([width, y]);

	const cMerc = MercatorCoordinate.fromLngLat(center, 0);
	const eMerc = MercatorCoordinate.fromLngLat(edge, 0);
	const halfWidthMerc = Math.hypot(eMerc.x - cMerc.x, eMerc.y - cMerc.y);

	const [cpx, cpy] = lngLatToPixel(center.lng, center.lat);
	const [epx, epy] = lngLatToPixel(edge.lng, edge.lat);
	const cWorld = pixelToWorld(cpx, cpy, area);
	const eWorld = pixelToWorld(epx, epy, area);
	const halfWidthWorld = Math.hypot(eWorld.worldX - cWorld.worldX, eWorld.worldY - cWorld.worldY);

	if (!(halfWidthMerc > 0) || !(halfWidthWorld > 0)) return null;
	return {
		centerMerc: { x: cMerc.x, y: cMerc.y },
		halfWidthMerc,
		centerWorld: { x: cWorld.worldX, y: cWorld.worldY },
		halfWidthWorld
	};
}

/**
 * Whether a mercator point is on screen under `matrix` (MapLibre's
 * mercator-to-clip "mainMatrix", column-major), with `margin` extra screen
 * fraction on every side. Points behind the camera are never on screen.
 */
export function onScreen(
	matrix: ArrayLike<number>,
	x: number,
	y: number,
	z: number,
	margin: number
): boolean {
	const w = matrix[3] * x + matrix[7] * y + matrix[11] * z + matrix[15];
	if (!(w > 0)) return false;
	const limit = w * (1 + margin);
	const cx = matrix[0] * x + matrix[4] * y + matrix[8] * z + matrix[12];
	if (cx < -limit || cx > limit) return false;
	const cy = matrix[1] * x + matrix[5] * y + matrix[9] * z + matrix[13];
	return cy >= -limit && cy <= limit;
}

// Generous: the projection a layer culls against is the one from its last
// painted frame, so the margin also covers the camera moving since then.
export const FRUSTUM_MARGIN = 0.3;
