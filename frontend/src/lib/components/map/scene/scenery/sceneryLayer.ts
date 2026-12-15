// Positions are absolute world centimetres that already include terrain elevation,
// so unlike structures no DEM height is added.
//
// This layer owns no map subscription: update() re-derives the viewport-culled
// bucket set each call, so the caller must re-invoke it on camera move.
import { MercatorCoordinate, type CustomLayerInterface, type Map as MLMap } from 'maplibre-gl';
import * as THREE from 'three';
import { lngLatToPixel } from '../../geo/mercator';
import { cmPerPx, MAIN_MAP_SEA_LEVEL_CM, MAP_SIZE, pixelToWorld, type MapArea } from '../../geo/utils';
import { DEFAULT_LAYER_QUALITY, type LayerQuality } from '../../quality/mapQuality';
import { measureView, type ViewScale } from '../../quality/viewScale';
import { evictMesh, onMeshLoaded, requestMesh } from '../mesh/meshLibrary';
import { getSharedRenderer } from '../structures/structureLayer';
import type { SceneryBucketData, SceneryRun, SceneryStream } from './sceneryFormat';
import { createLodCache, splitDetail, splitMatrices, uploadInstances } from './sceneryLod';
import {
	createSceneryMaterial,
	setSceneryMaterialFog,
	setSceneryMaterialMap,
	setSceneryMaterialOpacity
} from './sceneryMaterial';
import {
	BAKED_STRIDE,
	bakeInstances,
	composeInstanceMatrices,
	type SceneryLod
} from './sceneryMatrices';
import { sunreachWater } from './sunreachWater';
import { mosaicTexture, type TintMosaic } from './sceneryTint';
export * from './sceneryMatrices';

const MODEL_DIR = '/models/scenery';

export type ViewBounds = { minX: number; minY: number; maxX: number; maxY: number };

// Bounds are world centimetres. Buckets are guaranteed to contain their own
// placements, so overlap-with-view is a sufficient visibility test.
export function selectBuckets(buckets: SceneryBucketData[], view: ViewBounds): number[] {
	const out: number[] = [];
	for (let i = 0; i < buckets.length; i++) {
		const b = buckets[i];
		if (b.maxX < view.minX || b.minX > view.maxX) continue;
		if (b.maxY < view.minY || b.minY > view.maxY) continue;
		out.push(i);
	}
	return out;
}

// One entry per distinct mesh index, so rebuild() allocates one InstancedMesh
// per mesh rather than one per (bucket x mesh) pair.
export function mergeRunsByMesh(
	stream: SceneryStream,
	bucketIndices: number[]
): Map<number, SceneryRun[]> {
	const out = new Map<number, SceneryRun[]>();
	for (const bucketIndex of bucketIndices) {
		const bucket = stream.buckets[bucketIndex];
		if (!bucket) continue;
		for (const run of bucket.runs) {
			let runs = out.get(run.meshIndex);
			if (!runs) {
				runs = [];
				out.set(run.meshIndex, runs);
			}
			runs.push(run);
		}
	}
	return out;
}

// cmToMerc follows the camera's centre latitude, so most frames of a pan shift it
// by a fraction of a percent -- enough to invalidate every cached matrix, far too
// little to see. A new value is adopted only past this relative threshold.
export const SCENERY_SCALAR_EPSILON = 1e-3;

export function stabilizeScalar(
	next: number,
	current: number,
	epsilon = SCENERY_SCALAR_EPSILON
): number {
	if (!Number.isFinite(current) || current === 0) return next;
	return Math.abs(next - current) <= Math.abs(current) * epsilon ? current : next;
}

// Fallback for the shader's uBase uniform wherever no map texture is bound.
export const SCENERY_BASE_COLOR = 0x8a8578;

export type SceneryLayer = CustomLayerInterface & {
	update(stream: SceneryStream, area: MapArea, verticalScale: number): void;
	// Draw distance, distance LOD and fog (see quality/mapQuality).
	setQuality(quality: LayerQuality): void;
	// Swaps the material's map texture in place; instances re-sample it on the
	// next paint, so no InstancedMesh rebuild is needed.
	setTint(mosaic: TintMosaic | null): void;
	setOpacity(opacity: number): void;
	dispose(): void;
	visibleBucketsForTest(bounds: ViewBounds): number[];
};

export function createSceneryLayer(opts: { id: string }): SceneryLayer {
	const scene = new THREE.Scene();
	const camera = new THREE.Camera();
	let renderer: THREE.WebGLRenderer | null = null;
	let map: MLMap | null = null;
	let stream: SceneryStream | null = null;
	let area: MapArea = 'MainMap';
	let verticalScale = 1;
	let tint: TintMosaic | null = null;
	let tintTexture: THREE.Texture | null = null;
	let disposed = false;
	let queuedFrame: number | null = null;

	const lodCache = createLodCache(queueRebuild);
	const detailFlags = new WeakMap<THREE.InstancedMesh, Uint8Array>();
	const coarse = new Map<number, THREE.InstancedMesh>();
	const meshObjects = new Map<number, THREE.InstancedMesh>();
	// Camera-independent per-bucket caches, valid for the life of the stream:
	// runs grouped by mesh, and baked instance data keyed `${bucket}:${mesh}`.
	const bucketRuns = new Map<number, Map<number, SceneryRun[]>>();
	const bakedChunks = new Map<string, Float32Array>();
	let lastCmToMerc = Number.NaN;
	let lastPixelsPerMercatorUnit = Number.NaN;
	let lastBucketIndices: number[] = [];
	let quality: LayerQuality = DEFAULT_LAYER_QUALITY;
	let lastLodCenter: { x: number; y: number } | null = null;
	// Off-screen culling reads the last painted frame's projection; turning the
	// camera changes what is on screen without moving the centre, so the
	// orientation (in 3-degree steps) is part of the early-out.
	let lastClip: Float32Array | null = null;
	let lastOrientation = '';
	// Despawn: when each mesh was last drawn, for unloading the long-unused ones.
	const meshLastUsed = new Map<number, number>();
	let lastSweep = 0;
	// Forces the next rebuild past the early-out for changes the camera
	// comparison cannot see (a mesh finishing loading, a new stream).
	let dirty = true;

	const material = createSceneryMaterial();
	const water = sunreachWater(material);
	water.visible = false;
	scene.add(water);
	material.uniforms.uBase.value = new THREE.Color(SCENERY_BASE_COLOR).convertLinearToSRGB();

	function releaseMesh(inst: THREE.InstancedMesh) {
		scene.remove(inst);
		// Geometry belongs to meshLibrary's shared cache -- disposing it here would
		// free its GPU buffers while the object stays cached, so a later cache hit
		// would render nothing. Only the instance-matrix buffer belongs to us.
		inst.dispose();
	}

	function clearGroups() {
		for (const inst of meshObjects.values()) releaseMesh(inst);
		meshObjects.clear();
		for (const inst of coarse.values()) releaseMesh(inst);
		coarse.clear();
		lastBucketIndices = [];
		lastCmToMerc = Number.NaN;
		lastPixelsPerMercatorUnit = Number.NaN;
		dirty = true;
	}

	// World-cm view rectangle for the current camera. Corners are min/maxed rather
	// than assumed ordered, since the game's map axes don't match lng/lat directly.
	function currentViewBounds(): ViewBounds | null {
		if (!map) return null;
		const bounds = map.getBounds();
		const sw = bounds.getSouthWest();
		const ne = bounds.getNorthEast();
		const [pxSW, pySW] = lngLatToPixel(sw.lng, sw.lat);
		const [pxNE, pyNE] = lngLatToPixel(ne.lng, ne.lat);
		const wSW = pixelToWorld(pxSW, pySW, area);
		const wNE = pixelToWorld(pxNE, pyNE, area);
		return {
			minX: Math.min(wSW.worldX, wNE.worldX),
			maxX: Math.max(wSW.worldX, wNE.worldX),
			minY: Math.min(wSW.worldY, wNE.worldY),
			maxY: Math.max(wSW.worldY, wNE.worldY)
		};
	}

	// The view rectangle clipped to a square of the draw distance around the view
	// centre: in a tilted view getBounds() reaches the horizon and would select
	// nearly every bucket in the world.
	function boundedViewBounds(view: ViewScale | null): ViewBounds | null {
		const bounds = currentViewBounds();
		if (!bounds || !view || !Number.isFinite(quality.drawDistance)) return bounds;
		const reach = quality.drawDistance * view.halfWidthWorld;
		const clipped = {
			minX: Math.max(bounds.minX, view.centerWorld.x - reach),
			maxX: Math.min(bounds.maxX, view.centerWorld.x + reach),
			minY: Math.max(bounds.minY, view.centerWorld.y - reach),
			maxY: Math.min(bounds.maxY, view.centerWorld.y + reach)
		};
		return clipped.minX <= clipped.maxX && clipped.minY <= clipped.maxY ? clipped : bounds;
	}

	function runsFor(bucketIndex: number): Map<number, SceneryRun[]> {
		let grouped = bucketRuns.get(bucketIndex);
		if (!grouped) {
			grouped = mergeRunsByMesh(stream!, [bucketIndex]);
			bucketRuns.set(bucketIndex, grouped);
		}
		return grouped;
	}

	function bakedFor(bucketIndex: number, meshIndex: number): Float32Array {
		const key = `${bucketIndex}:${meshIndex}`;
		let chunk = bakedChunks.get(key);
		if (!chunk) {
			chunk = bakeInstances(runsFor(bucketIndex).get(meshIndex) ?? [], area);
			bakedChunks.set(key, chunk);
		}
		return chunk;
	}

	// Allocates with headroom so a pan bringing one more bucket of the same mesh
	// into view refills the existing buffer instead of reallocating it.
	function meshFor(
		meshIndex: number,
		geometry: THREE.BufferGeometry,
		capacity: number,
		groups = meshObjects
	): THREE.InstancedMesh {
		const existing = groups.get(meshIndex);
		if (existing && existing.instanceMatrix.count >= capacity) {
			return existing;
		}
		if (existing) releaseMesh(existing);
		const inst = new THREE.InstancedMesh(geometry, material, Math.ceil(capacity * 1.25) + 1);
		inst.frustumCulled = false;
		inst.instanceMatrix.setUsage(THREE.DynamicDrawUsage);
		scene.add(inst);
		groups.set(meshIndex, inst);
		return inst;
	}

	function sameBuckets(a: number[], b: number[]): boolean {
		if (a.length !== b.length) return false;
		for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) return false;
		return true;
	}

	function rebuild() {
		if (!stream || !map || disposed) return;

		const center = map.getCenter();
		const merc = MercatorCoordinate.fromLngLat([center.lng, center.lat], 0);
		const cmToMerc = stabilizeScalar(
			verticalScale * merc.meterInMercatorCoordinateUnits(),
			lastCmToMerc
		);
		// One repeat per 32 game metres. Use the fixed map extent to keep the
		// pattern stationary during pans and skip texture work on low tiers.
		material.uniforms.uRockFrequency.value =
			quality.minPixels <= 14 ? (cmPerPx(area) * MAP_SIZE) / 3200 : 0;
		// Read fresh rather than cached: worldSize changes with zoom.
		const pixelsPerMercatorUnit = stabilizeScalar(
			map.transform.worldSize,
			lastPixelsPerMercatorUnit
		);

		// Retain the atlas when the scene is too small for individual islands.
		const fade = THREE.MathUtils.smoothstep(map.transform.worldSize, 1024, 3072);
		water.visible = area === 'MainMap' && fade > 0;
		water.position.z = MAIN_MAP_SEA_LEVEL_CM * cmToMerc;
		water.material.uniforms.uFade.value = fade;
		const viewScale = measureView(map, area);
		// Fog follows the camera on every call, ahead of the early-out below.
		if (viewScale && quality.fog) {
			const far = quality.fog.distance * viewScale.halfWidthMerc;
			setSceneryMaterialFog(material, viewScale.centerMerc, far * quality.fog.start, far);
		} else {
			setSceneryMaterialFog(material, null, 0, 0);
		}
		const lod: SceneryLod | null = viewScale
			? {
					centerX: viewScale.centerMerc.x,
					centerY: viewScale.centerMerc.y,
					halfWidth: viewScale.halfWidthMerc,
					maxDistance: quality.drawDistance * viewScale.halfWidthMerc,
					minPixels: quality.minPixels,
					falloff: quality.lodFalloff,
					clip: lastClip
				}
			: null;
		const orientation = lastClip
			? `${Math.round(map.getBearing() / 3)}:${Math.round(map.getPitch() / 3)}`
			: '';

		const view = boundedViewBounds(viewScale);
		const bucketIndices = view
			? selectBuckets(stream.buckets, view)
			: stream.buckets.map((_, i) => i);

		// Distance culling depends on where the centre is, not just which buckets
		// are in view: re-cull once it has moved a tenth of a half-width.
		const centerMoved =
			!!lod &&
			(lod.falloff > 0 || Number.isFinite(lod.maxDistance) || !!lod.clip) &&
			(!lastLodCenter ||
				Math.hypot(lod.centerX - lastLodCenter.x, lod.centerY - lastLodCenter.y) >
					lod.halfWidth * 0.1);

		// The scene is a function of exactly these things. MapLibre calls this every
		// frame of a camera move; small pans and turns (under a tenth of a
		// half-width, or 3 degrees) leave them untouched, which the culling margin
		// (FRUSTUM_MARGIN) covers until the next rebuild.
		if (
			!dirty &&
			!centerMoved &&
			orientation === lastOrientation &&
			cmToMerc === lastCmToMerc &&
			pixelsPerMercatorUnit === lastPixelsPerMercatorUnit &&
			sameBuckets(bucketIndices, lastBucketIndices)
		) {
			// Nothing to rebuild, but the fog centre moved with the camera. A repaint
			// changes no camera state, so this cannot feed back into another update.
			if (quality.fog && viewScale) map.triggerRepaint();
			return;
		}
		dirty = false;
		lastCmToMerc = cmToMerc;
		lastPixelsPerMercatorUnit = pixelsPerMercatorUnit;
		lastBucketIndices = bucketIndices;
		lastLodCenter = lod ? { x: lod.centerX, y: lod.centerY } : null;
		lastOrientation = orientation;

		// Use the current transform on a rebuild. The last painted camera may be
		// several degrees behind a pan or a jump and can drop visible cliffs.
		const clip = map.transform.getProjectionDataForCustomLayer?.(true).mainMatrix ?? lastClip;
		if (lod) lod.clip = clip;

		// Which visible buckets contribute to each mesh, so the draw-call count
		// stays per distinct mesh rather than per (bucket x mesh) pair.
		const bucketsByMesh = new Map<number, number[]>();
		for (const bucketIndex of bucketIndices) {
			if (!stream.buckets[bucketIndex]) continue;
			for (const meshIndex of runsFor(bucketIndex).keys()) {
				const list = bucketsByMesh.get(meshIndex);
				if (list) list.push(bucketIndex);
				else bucketsByMesh.set(meshIndex, [bucketIndex]);
			}
		}

		for (const [meshIndex, buckets] of bucketsByMesh) {
			const name = stream.meshes[meshIndex];
			const geometry = requestMesh(name, MODEL_DIR);
			// Loading or failed; onMeshLoaded requeues a rebuild. Leave what is
			// already on screen alone.
			if (!geometry) continue;

			if (!geometry.boundingSphere) geometry.computeBoundingSphere();
			const geometryRadius = geometry.boundingSphere!.radius;

			let capacity = 0;
			for (const bucketIndex of buckets) {
				capacity += bakedFor(bucketIndex, meshIndex).length / BAKED_STRIDE;
			}

			const inst = meshFor(meshIndex, geometry, capacity);
			const target = inst.instanceMatrix.array as Float32Array;
			let count = 0;
			for (const bucketIndex of buckets) {
				count += composeInstanceMatrices(
					bakedFor(bucketIndex, meshIndex),
					geometryRadius,
					cmToMerc,
					pixelsPerMercatorUnit,
					target,
					count,
					lod
				);
			}
			let small = 0;
			inst.geometry = geometry;
			if (count && quality.minPixels > 3 && (geometry.index?.count ?? 0) >= 1200) {
				let flags = detailFlags.get(inst);
				if (!flags) {
					flags = new Uint8Array(inst.instanceMatrix.count);
					detailFlags.set(inst, flags);
				}
				const n = splitDetail(
					target,
					count,
					geometryRadius,
					pixelsPerMercatorUnit,
					quality.minPixels,
					clip,
					map.transform.cameraToCenterDistance,
					flags
				);
				const reduced = n ? lodCache.request(geometry) : geometry;
				if (reduced !== geometry) {
					if (n === count) inst.geometry = reduced;
					else {
						const far = meshFor(meshIndex, reduced, n, coarse);
						far.geometry = reduced;
						splitMatrices(target, far.instanceMatrix.array as Float32Array, flags, count);
						small = n;
						uploadInstances(far, n);
					}
				}
			}
			if (!small && coarse.has(meshIndex)) uploadInstances(coarse.get(meshIndex)!, 0);
			uploadInstances(inst, count - small);
		}

		for (const [meshIndex, inst] of meshObjects) {
			if (bucketsByMesh.has(meshIndex)) continue;
			releaseMesh(inst);
			meshObjects.delete(meshIndex);
			const far = coarse.get(meshIndex);
			if (far) releaseMesh(far);
			coarse.delete(meshIndex);
		}

		const now = performance.now();
		for (const [meshIndex, inst] of meshObjects) {
			if (inst.count > 0 || !meshLastUsed.has(meshIndex)) meshLastUsed.set(meshIndex, now);
		}
		despawnUnused(now);

		map.triggerRepaint();
	}

	// Unloads meshes no instance has drawn for the tier's despawn time. Checked at
	// most every 5 s; a mesh with instances on screen is never touched.
	function despawnUnused(now: number) {
		if (!stream || !Number.isFinite(quality.despawnMs) || now - lastSweep < 5000) return;
		lastSweep = now;
		for (const [meshIndex, usedAt] of meshLastUsed) {
			if (now - usedAt < quality.despawnMs) continue;
			const held = meshObjects.get(meshIndex);
			if (held && held.count > 0) continue;
			if (held) {
				releaseMesh(held);
				meshObjects.delete(meshIndex);
			}
			const far = coarse.get(meshIndex);
			if (far) releaseMesh(far);
			coarse.delete(meshIndex);
			meshLastUsed.delete(meshIndex);
			const name = stream.meshes[meshIndex];
			if (name) evictMesh(name);
		}
	}

	const layer: SceneryLayer = {
		id: opts.id,
		type: 'custom',
		renderingMode: '3d',

		onAdd(m, gl) {
			map = m;
			renderer = getSharedRenderer(m.getCanvas(), gl as WebGLRenderingContext);
		},

		// State is saved unconditionally, not gated on `map`, so
		// visibleBucketsForTest works without a live GL context.
		update(next, nextArea, nextScale) {
			// The caches depend on the stream and area and nothing else --
			// verticalScale reaches the scene only via cmToMerc, reapplied per compose.
			if (next !== stream || nextArea !== area) {
				bucketRuns.clear();
				bakedChunks.clear();
				clearGroups();
				lodCache.clear();
				// Indices name meshes of the old stream; the new one numbers its own.
				meshLastUsed.clear();
			}
			stream = next;
			area = nextArea;
			verticalScale = nextScale;
			if (!map || disposed) return;
			rebuild();
		},

		setQuality(next) {
			quality = next;
			dirty = true;
			if (!map || disposed) return;
			rebuild();
			map.triggerRepaint();
		},

		setTint(mosaic) {
			if (mosaic === tint) return;
			tint = mosaic;
			const previousTexture = tintTexture;
			tintTexture = mosaic ? mosaicTexture(mosaic) : null;
			setSceneryMaterialMap(material, tintTexture);
			// A 4096x4096 RGBA texture is 64 MB of VRAM; without this, one leaks per
			// area switch.
			previousTexture?.dispose();
			map?.triggerRepaint();
		},

		setOpacity(opacity) {
			setSceneryMaterialOpacity(material, opacity);
			map?.triggerRepaint();
		},

		render(_gl, args) {
			if (!renderer) return;
			const firstClip = lastClip === null;
			lastClip ??= new Float32Array(16);
			lastClip.set(args.defaultProjectionData.mainMatrix);
			// The first painted frame is the first chance to cull off-screen instances.
			if (firstClip) queueRebuild();
			camera.projectionMatrix.fromArray(args.defaultProjectionData.mainMatrix);
			renderer.resetState();
			renderer.render(scene, camera);
		},

		dispose() {
			disposed = true;
			unsubscribeMeshLoaded();
			if (queuedFrame !== null) cancelAnimationFrame(queuedFrame);
			clearGroups();
			lodCache.clear();
			bucketRuns.clear();
			bakedChunks.clear();
			water.geometry.dispose();
			water.material.dispose();
			material.dispose();
			tintTexture?.dispose();
			// Shared across layers: released here, never disposed.
			renderer = null;
			map = null;
		},

		visibleBucketsForTest(bounds) {
			return stream ? selectBuckets(stream.buckets, bounds) : [];
		}
	};

	// Fetch and worker responses arrive in separate tasks. Coalesce them across
	// an entire frame so loading a biome does not cause hundreds of scene scans.
	function queueRebuild() {
		if (queuedFrame !== null || disposed) return;
		queuedFrame = requestAnimationFrame(() => {
			queuedFrame = null;
			dirty = true;
			rebuild();
		});
	}

	const unsubscribeMeshLoaded = onMeshLoaded(() => queueRebuild(), MODEL_DIR);

	return layer;
}
