import type { MapArea } from './utils';

// MainMap's three Sorajima landscape footprints (including the rotated western
// island), padded to include the outer cliffs. All of this rectangle is sea
// level in the ground DEM. Keep swimmers and boats on that surface.
export const SUNREACH = { minX: -878000, maxX: -699000, minY: -165000, maxY: 85000 };

type Position = { x: number; y: number; z?: unknown };

export function hasActorHeight(area: MapArea, { x, y, z }: Position) {
	return (
		typeof z === 'number' &&
		Number.isFinite(z) &&
		(area === 'Tree' ||
			(z > 0 &&
				x >= SUNREACH.minX &&
				x <= SUNREACH.maxX &&
				y >= SUNREACH.minY &&
				y <= SUNREACH.maxY))
	);
}

// MapLibre drapes polygons on the DEM. A portal or base at altitude must
// never leave a second interactive footprint on the ocean below.
export function groundPoints<T extends Position>(points: T[], area: MapArea, overlay: boolean) {
	return overlay ? points.filter((p) => !hasActorHeight(area, p)) : points;
}
