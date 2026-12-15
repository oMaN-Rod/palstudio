import { MercatorCoordinate, type Map as MLMap } from 'maplibre-gl';
import objects from '../../../../../../data/json/map_object_meshes.json';
import type { PointFC } from '../features/features';
import { verticalScaleFactor } from '../geo/mercator';
import { cmPerPx, type MapArea } from '../geo/utils';
import type { MapLayerFC } from '../layers/mapLayerFeatures';
import { mapLayerIconScale } from '../layers/mapLayerFeatures';
import { ICON_SCALE, ICON_ZOOM_MAX, ICON_ZOOM_MIN } from '../style/expressions';
import {
	ICON_LIVE_PAL,
	ICON_LIVE_PLAYER_POINTER,
	ICON_LIVE_POINTER,
	ICON_PLAYER
} from '../style/iconIds';
import type { MapObjectManifest } from './objects/mapObjectMesh';
import { FAST_TRAVEL_RADIUS_CM, PORTAL_HEX, RELIC_RADIUS_CM } from './objects/mapObjectPortal';
import { PORTAL_RADIUS_CM } from './pal/palPortal';

export type MarkerLayer = {
	id: string;
	fc: PointFC | MapLayerFC;
	visible: boolean;
	minZoom?: number;
};
type Feature = (PointFC | MapLayerFC)['features'][number];
type Point = { x: number; y: number };
type Hit = { feature: Feature; layer: string; point: Point; halfWidth: number; halfHeight: number };
type Hover = { type: string; key: string } | null;

// Sunreach has stacked walkable surfaces. Terrain projection gives one elevation
// per XY, so use exactly the absolute Z and clip matrix of the custom mesh layers.
export function projectAnchor(
	matrix: ArrayLike<number>,
	x: number,
	y: number,
	z: number,
	width: number,
	height: number
): Point | null {
	const w = matrix[3] * x + matrix[7] * y + matrix[11] * z + matrix[15];
	if (!(w > 0)) return null;
	const depth = matrix[2] * x + matrix[6] * y + matrix[10] * z + matrix[14];
	if (Math.abs(depth) > w) return null;
	const px = ((1 + (matrix[0] * x + matrix[4] * y + matrix[8] * z + matrix[12]) / w) * width) / 2;
	const py = ((1 - (matrix[1] * x + matrix[5] * y + matrix[9] * z + matrix[13]) / w) * height) / 2;
	return { x: px, y: py };
}

type Display = {
	watchtowerSize: number;
	fastTravelSize: number;
	palHeight: number;
	palSize?: number;
	relicSize?: number;
};
type Offset = readonly [number, number, number];
const ORIGIN: Offset = [0, 0, 0];

// A watchtower’s interaction statue sits above its actor pivot. Follow its
// blueprint translation, including the user's scale, in the model's axis order.
export function markerOffset(feature: Feature, display?: Display): Offset {
	if (!display) return ORIGIN;
	const p = feature.properties;
	if (p.type === 'fast_travel' && typeof p.actorClass === 'string') {
		const parts = (objects as unknown as MapObjectManifest)[p.actorClass]?.parts;
		const statue = parts?.find((part) => part.mesh.startsWith('SM_FastTravelStatue'));
		if (statue) {
			const [x, y, z] = statue.loc;
			const scale = p.watchtower ? display.watchtowerSize : display.fastTravelSize;
			return [y * scale, -x * scale, z * scale];
		}
	}
	if (p.type === 'alpha_pal' || p.type === 'predator_pal' || (p.type === 'boss' && p.pal)) {
		return [0, 0, display.palHeight];
	}
	return ORIGIN;
}

export function markerCamera(
	map: MLMap,
	area: MapArea,
	matrix = map.transform.getProjectionDataForCustomLayer(true).mainMatrix
) {
	const center = map.getCenter();
	const scalar =
		verticalScaleFactor(center.lat, cmPerPx(area)) *
		MercatorCoordinate.fromLngLat(center).meterInMercatorCoordinateUnits();
	const { clientWidth: w, clientHeight: h } = map.getCanvas();
	return (anchor: MercatorCoordinate, z: number, offset: Offset = ORIGIN) =>
		projectAnchor(
			matrix,
			anchor.x + scalar * offset[0],
			anchor.y + scalar * offset[1],
			(z + offset[2]) * scalar,
			w,
			h
		);
}

// Cache the horizontal circle in world units. Each frame the camera projects
// it at the portal's absolute altitude, including perspective at steep pitches.
function markerRing(feature: Feature, display?: Display) {
	const p = feature.properties;
	let radius: number, color: string;
	if (p.type === 'base' && typeof p.radius === 'number') {
		radius = p.radius;
		color = '#438dff';
	} else if (display && p.type === 'fast_travel') {
		radius =
			FAST_TRAVEL_RADIUS_CM * (p.watchtower ? display.watchtowerSize : display.fastTravelSize);
		color = p.locked ? PORTAL_HEX.fastTravel.locked : PORTAL_HEX.fastTravel.unknown;
	} else if (p.type === 'relic' && display?.relicSize) {
		radius = RELIC_RADIUS_CM * display.relicSize;
		color = PORTAL_HEX.relic[p.collected ? 'collected' : 'uncollected'];
	} else if (
		display?.palSize &&
		(p.type === 'alpha_pal' || p.type === 'predator_pal' || (p.type === 'boss' && p.pal))
	) {
		radius = PORTAL_RADIUS_CM * display.palSize;
		color = PORTAL_HEX.palRing[p.type === 'predator_pal' ? 'predator' : 'boss'];
	} else return null;
	const offsets = Array.from({ length: 32 }, (_, i): Offset => {
		const angle = (i * Math.PI) / 16;
		return [radius * Math.cos(angle), radius * Math.sin(angle), 0];
	});
	return { offsets, color, defeated: 'defeated' in p && p.defeated };
}

function size(feature: Feature, t: number) {
	const p = feature.properties;
	switch (p.type) {
		case 'map_layer':
			return (0.6 + 0.4 * t) * mapLayerIconScale(p.layer);
		case 'fast_travel':
			return p.watchtower ? 0.36 + 0.24 * t : 0.45 + 0.3 * t;
		case 'relic':
			return 0.4 + 0.2 * t;
		case 'base':
			return 0.5 + 0.33 * t;
		case 'bounty':
			return 0.5 + 0.2 * t;
		case 'live_player':
		case 'live_pal':
		case 'live_palbox':
			return 0.5 + 0.35 * t;
		default:
			return 0.6 + 0.4 * t;
	}
}

export function markerHit(hits: Hit[], point: Point, layers: string[]) {
	for (let i = hits.length - 1; i >= 0; i--) {
		const hit = hits[i];
		if (
			layers.includes(hit.layer) &&
			Math.abs(hit.point.x - point.x) <= hit.halfWidth &&
			Math.abs(hit.point.y - point.y) <= hit.halfHeight
		)
			return hit;
	}
	return null;
}

// Split at the feature level. Both the mainland and the floating islands can
// be visible in one frame, even when the camera is centred over the mainland.
export function groundMarkers<T extends PointFC | MapLayerFC>(fc: T, overlay: boolean): T {
	if (!overlay || !fc.features.some((f) => typeof f.properties.z === 'number')) return fc;
	return { ...fc, features: fc.features.filter((f) => typeof f.properties.z !== 'number') };
}

export function mountElevatedMarkers(map: MLMap, area: MapArea) {
	const canvas = document.createElement('canvas');
	canvas.style.cssText = 'position:absolute;inset:0;width:100%;height:100%;pointer-events:none';
	canvas.setAttribute('aria-hidden', 'true');
	const ctx = canvas.getContext('2d');
	if (!ctx) return null;
	map.getCanvasContainer().appendChild(canvas);
	// A mesh load or fog repaint can leave every marker exactly where it was.
	const previous = new Float64Array(16);
	let dirty = true;
	const images = new Map<string, { canvas: HTMLCanvasElement; ratio: number }>();
	function sprite(id: string) {
		const known = images.get(id);
		if (known) return known;
		const image = map.getImage(id);
		if (!image) {
			dirty = true;
			return;
		}
		const { width, height, data } = image.data;
		const tile = document.createElement('canvas');
		tile.width = width;
		tile.height = height;
		tile
			.getContext('2d')!
			.putImageData(new ImageData(new Uint8ClampedArray(data), width, height), 0, 0);
		const entry = { canvas: tile, ratio: image.pixelRatio || 1 };
		images.set(id, entry);
		return entry;
	}
	let items: {
		feature: Feature;
		layer: string;
		anchor: MercatorCoordinate;
		offset: Offset;
		ring: ReturnType<typeof markerRing>;
		minZoom: number;
	}[] = [];
	let labels = false;
	let hover: Hover = null;
	const hits: Hit[] = [];
	function draw() {
		const { clientWidth: w, clientHeight: h } = map.getCanvas();
		const dpr = Math.min(window.devicePixelRatio || 1, 2);
		const matrix = map.transform.getProjectionDataForCustomLayer(true).mainMatrix;
		if (
			!dirty &&
			canvas.width === Math.round(w * dpr) &&
			canvas.height === Math.round(h * dpr) &&
			previous.every((value, i) => value === matrix[i])
		)
			return;
		dirty = false;
		previous.set(matrix);
		if (canvas.width !== Math.round(w * dpr)) canvas.width = Math.round(w * dpr);
		if (canvas.height !== Math.round(h * dpr)) canvas.height = Math.round(h * dpr);
		const c = ctx!;
		c.setTransform(dpr, 0, 0, dpr, 0, 0);
		c.clearRect(0, 0, w, h);
		hits.length = 0;
		const camera = markerCamera(map, area, matrix);
		const zoom = map.getZoom();
		const t = Math.min(1, Math.max(0, (zoom - ICON_ZOOM_MIN) / (ICON_ZOOM_MAX - ICON_ZOOM_MIN)));
		const occupied = new Set<string>();
		// Paint all footprints before sprites, even when portals overlap.
		rings: for (const { feature, anchor, ring, minZoom } of items) {
			const z = feature.properties.z;
			if (!ring || zoom < minZoom || typeof z !== 'number') continue;
			const center = camera(anchor, z);
			if (!center || center.x < -w || center.y < -h || center.x > 2 * w || center.y > 2 * h)
				continue;
			c.beginPath();
			for (const offset of ring.offsets) {
				const vertex = camera(anchor, z, offset);
				if (!vertex) continue rings;
				c.lineTo(vertex.x, vertex.y);
			}
			c.closePath();
			c.fillStyle = c.strokeStyle = ring.color;
			c.globalAlpha = ring.defeated ? 0.08 : 0.16;
			c.fill();
			c.globalAlpha = ring.defeated ? 0.3 : 0.83;
			c.lineWidth = 1.5;
			c.stroke();
			c.globalAlpha = 1;
		}
		for (const { feature, layer, anchor, offset, minZoom } of items) {
			if (zoom < minZoom) continue;
			const p = feature.properties;
			if (typeof p.z !== 'number') continue;
			const point = camera(anchor, p.z, offset);
			if (!point || point.x < -100 || point.y < -100 || point.x > w + 100 || point.y > h + 100)
				continue;
			const live = p.type.startsWith('live_');
			const img =
				sprite(String(p.icon)) ??
				(live ? sprite(p.type === 'live_player' ? ICON_PLAYER : ICON_LIVE_PAL) : undefined);
			if (!img) continue;
			const scale = ICON_SCALE * size(feature, t);
			const a = (img.canvas.width * scale) / (2 * img.ratio),
				b = (img.canvas.height * scale) / (2 * img.ratio);
			const { x, y } = point;
			const active = hover?.type === p.type && hover.key === p.key;
			const props = feature.properties as Record<string, unknown>;
			const halo = props.locked || props.collected === false;
			if (halo || active) {
				c.beginPath();
				c.arc(
					x,
					y,
					active
						? Math.max(a, b) + 2
						: 3 + (scale * (props.watchtower ? 77 : p.type === 'relic' ? 42 : 52)) / 2,
					0,
					2 * Math.PI
				);
				c.strokeStyle = active ? '#fff' : '#f59e0b';
				c.lineWidth = 1.5;
				c.stroke();
			}
			c.globalAlpha = !active && (halo || props.defeated) ? 0.65 : 1;
			if (live) {
				c.save();
				c.translate(x, y);
				c.rotate(((Number(props.yaw ?? 0) - map.getBearing()) * Math.PI) / 180);
				if (p.type === 'live_player' || (p.type === 'live_pal' && props.species)) {
					const pointer = sprite(
						p.type === 'live_player' ? ICON_LIVE_PLAYER_POINTER : ICON_LIVE_POINTER
					);
					if (pointer) {
						const pw = pointer.canvas.width * scale,
							ph = pointer.canvas.height * scale;
						c.drawImage(pointer.canvas, -pw / 2, -23 * scale - ph / 2, pw, ph);
					}
					c.restore();
					c.drawImage(img.canvas, x - a, y - b, 2 * a, 2 * b);
				} else {
					c.drawImage(img.canvas, -a, -b, 2 * a, 2 * b);
					c.restore();
				}
			} else c.drawImage(img.canvas, x - a, y - b, 2 * a, 2 * b);
			c.globalAlpha = 1;
			const travel = p.type === 'fast_travel';
			if (
				labels &&
				p.name &&
				(travel ? zoom >= 4 : (p.type === 'boss' || p.type === 'bounty') && zoom >= 5)
			) {
				const cell = Math.round(x / 145) + '/' + Math.round((y + b) / 18);
				if (active || !occupied.has(cell)) {
					occupied.add(cell);
					c.font = travel ? '600 14px sans-serif' : '600 11px sans-serif';
					c.textAlign = 'center';
					c.lineWidth = 3;
					c.strokeStyle = '#111827';
					c.fillStyle = 'white';
					c.strokeText(String(p.name), x, y + b + 13, 168);
					c.fillText(String(p.name), x, y + b + 13, 168);
				}
			}
			hits.push({ feature, point, layer, halfWidth: a, halfHeight: b });
		}
	}
	map.on('render', draw);
	return {
		update(layers: MarkerLayer[], showLabels: boolean, display?: Display) {
			dirty = true;
			labels = showLabels;
			hits.length = 0;
			items = layers
				.filter((l) => l.visible)
				.flatMap((l) =>
					l.fc.features
						.filter((f) => typeof f.properties.z === 'number')
						.map((feature) => ({
							feature,
							layer: l.id + '-icons',
							minZoom: l.minZoom ?? 0,
							offset: markerOffset(feature, display),
							ring: markerRing(feature, display),
							anchor: MercatorCoordinate.fromLngLat(feature.geometry.coordinates)
						}))
				);
			map.triggerRepaint();
		},
		hover(next: Hover) {
			dirty = true;
			hover = next;
			map.triggerRepaint();
		},
		pick: (point: Point, layers: string[]) => markerHit(hits, point, layers),
		project(type: string, key: string) {
			const item = items.find(
				(i) => i.feature.properties.type === type && i.feature.properties.key === key
			);
			if (!item) return undefined;
			if (item.minZoom > map.getZoom()) return null;
			const z = item.feature.properties.z;
			return typeof z === 'number'
				? markerCamera(map, area)(item.anchor, z, item.offset)
				: map.project(item.feature.geometry.coordinates);
		},
		dispose() {
			map.off('render', draw);
			canvas.remove();
			images.clear();
		}
	};
}
