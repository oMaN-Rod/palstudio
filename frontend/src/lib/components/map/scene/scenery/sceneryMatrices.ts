import { MercatorCoordinate } from 'maplibre-gl';
import * as THREE from 'three';
import { ueQuatToThree } from '../../geo/coords3d';
import { pixelToLngLat, pixelToMercator } from '../../geo/mercator';
import { worldToPixel, type MapArea } from '../../geo/utils';
import { FRUSTUM_MARGIN, onScreen } from '../../quality/viewScale';
import { MESH_FLIP } from '../structures/structureLayer';
import type { SceneryRun } from './sceneryFormat';

// The definition of the per-instance transform. rebuild() uses the faster
// bakeInstances/composeInstanceMatrices split instead, which the tests pin
// against this instance by instance -- keep the two in step.
export function sceneryInstanceMatrix(
	worldX: number,
	worldY: number,
	worldZ: number,
	quat: [number, number, number, number],
	scale: [number, number, number],
	area: MapArea,
	cmToMerc: number
): THREE.Matrix4 {
	const [px, py] = worldToPixel(worldX, worldY, area);
	const [lng, lat] = pixelToLngLat(px, py);
	// The vertical axis bypasses fromLngLat's altitude argument, which divides by this
	// point's own latitude; cmToMerc is already the camera-centre-derived factor
	// MapLibre's terrain uses, so applying it directly keeps scenery in that same
	// vertical space instead of drifting away from the camera centre.
	const anchor = MercatorCoordinate.fromLngLat([lng, lat]);
	const anchorZ = worldZ * cmToMerc;
	const rotation = MESH_FLIP.clone().multiply(
		new THREE.Matrix4().makeRotationFromQuaternion(
			ueQuatToThree(quat[0], quat[1], quat[2], quat[3])
		)
	);
	// A dimensionless Scale3D multiplier applied on top of meshLibrary's
	// cm-per-unit geometry, in ghostLayer's (x, z, y) axis order.
	const scaleM = new THREE.Matrix4().makeScale(
		cmToMerc * scale[0],
		cmToMerc * scale[2],
		cmToMerc * scale[1]
	);
	return new THREE.Matrix4()
		.makeTranslation(anchor.x, anchor.y, anchorZ)
		.multiply(rotation)
		.multiply(scaleM);
}

// Below this on-screen diameter (CSS pixels) an instance is culled outright --
// a hard cut, not a fade, since a fade needs per-instance opacity.
export const SCENERY_MIN_PIXELS = 10;

const scaleColumn = new THREE.Vector3();

// On-screen diameter in CSS pixels of a sphere of `geometryRadius` under `matrix`.
// Takes the max of the three column lengths, not the average, so a tall thin
// spire isn't culled for being narrow. Reading scale off the columns keeps
// rotation and translation out of the estimate.
export function projectedPixelDiameter(
	matrix: THREE.Matrix4,
	geometryRadius: number,
	pixelsPerMercatorUnit: number
): number {
	scaleColumn.setFromMatrixColumn(matrix, 0);
	let maxScale = scaleColumn.length();
	scaleColumn.setFromMatrixColumn(matrix, 1);
	maxScale = Math.max(maxScale, scaleColumn.length());
	scaleColumn.setFromMatrixColumn(matrix, 2);
	maxScale = Math.max(maxScale, scaleColumn.length());
	return 2 * geometryRadius * maxScale * pixelsPerMercatorUnit;
}

// The screen-size cull rule. composeInstanceMatrices applies it in an
// equivalent pre-multiplied form.
export function meetsScreenSizeThreshold(diameterPx: number): boolean {
	return diameterPx >= SCENERY_MIN_PIXELS;
}

// Everything in sceneryInstanceMatrix except cmToMerc depends only on the stream
// and the area, so it is computed once and reused for the life of the stream.
// Floats per instance:
//   0..1   mercator anchor x/y
//   2      world z, centimetres
//   3..11  rotation * base scale as a 3x3, column-major, at cmToMerc = 1
//   12     the longest of those three column lengths, for the screen-size cull
export const BAKED_STRIDE = 13;

const bakeRotation = new THREE.Matrix4();

export function bakeInstances(runs: SceneryRun[], area: MapArea): Float32Array {
	let total = 0;
	for (const run of runs) total += run.count;
	const baked = new Float32Array(total * BAKED_STRIDE);

	let o = 0;
	for (const run of runs) {
		for (let i = 0; i < run.count; i++) {
			const [px, py] = worldToPixel(run.positions[i * 3], run.positions[i * 3 + 1], area);
			const [mx, my] = pixelToMercator(px, py);

			bakeRotation.makeRotationFromQuaternion(
				ueQuatToThree(
					run.quats[i * 4],
					run.quats[i * 4 + 1],
					run.quats[i * 4 + 2],
					run.quats[i * 4 + 3]
				)
			);
			bakeRotation.premultiply(MESH_FLIP);
			const r = bakeRotation.elements;

			// three.js-space scale diagonal, in sceneryInstanceMatrix's (x, z, y) order.
			const scaleX = run.scales[i * 3];
			const scaleY = run.scales[i * 3 + 2];
			const scaleZ = run.scales[i * 3 + 1];

			baked[o] = mx;
			baked[o + 1] = my;
			baked[o + 2] = run.positions[i * 3 + 2];
			baked[o + 3] = r[0] * scaleX;
			baked[o + 4] = r[1] * scaleX;
			baked[o + 5] = r[2] * scaleX;
			baked[o + 6] = r[4] * scaleY;
			baked[o + 7] = r[5] * scaleY;
			baked[o + 8] = r[6] * scaleY;
			baked[o + 9] = r[8] * scaleZ;
			baked[o + 10] = r[9] * scaleZ;
			baked[o + 11] = r[10] * scaleZ;
			baked[o + 12] = Math.max(
				Math.hypot(baked[o + 3], baked[o + 4], baked[o + 5]),
				Math.hypot(baked[o + 6], baked[o + 7], baked[o + 8]),
				Math.hypot(baked[o + 9], baked[o + 10], baked[o + 11])
			);
			o += BAKED_STRIDE;
		}
	}
	return baked;
}

// Applies the frame's cmToMerc to baked instances and appends those passing the
// screen-size cull to `target` at instance `offset`, returning how many were
// written. Culls by the same rule as meetsScreenSizeThreshold: scaling the 3x3
// by cmToMerc scales each column length by it, so the longest baked column times
// cmToMerc is the matrix's largest column length.
// With `lod` the rule becomes distance-aware: instances past `maxDistance` (mercator
// units from the view centre) are dropped, and the size threshold grows with
// distance (see lodMinPixels), so a tilted view sheds far-off pebbles first while
// cliffs and landmarks stay. Without it the flat SCENERY_MIN_PIXELS rule applies.
export type SceneryLod = {
	centerX: number;
	centerY: number;
	halfWidth: number;
	maxDistance: number;
	minPixels: number;
	falloff: number;
	// Off-screen culling: MapLibre's mercator-to-clip matrix from the last painted
	// frame. Instances outside it (plus a margin) are skipped, except big ones
	// whose bodies can reach on screen from an off-screen anchor.
	clip?: ArrayLike<number> | null;
};

export function composeInstanceMatrices(
	baked: Float32Array,
	geometryRadius: number,
	cmToMerc: number,
	pixelsPerMercatorUnit: number,
	target: Float32Array,
	offset: number,
	lod: SceneryLod | null = null
): number {
	// Scale needed per CSS pixel of on-screen diameter; times a pixel threshold it
	// is the minimum longest-column length an instance must have.
	const scalePerPixel = 1 / (2 * geometryRadius * Math.abs(cmToMerc) * pixelsPerMercatorUnit);
	const minScale = (lod ? lod.minPixels : SCENERY_MIN_PIXELS) * scalePerPixel;
	const maxDistanceSq = lod ? lod.maxDistance * lod.maxDistance : Infinity;
	const falloffPerUnit = lod && lod.halfWidth > 0 ? lod.falloff / lod.halfWidth : 0;
	// Times an instance's longest column, its bounding radius in mercator units.
	const radiusMerc = geometryRadius * Math.abs(cmToMerc);
	let written = 0;

	for (let o = 0; o < baked.length; o += BAKED_STRIDE) {
		if (baked[o + 12] < minScale) continue;
		if (lod) {
			const dx = baked[o] - lod.centerX;
			const dy = baked[o + 1] - lod.centerY;
			const distanceSq = dx * dx + dy * dy;
			if (distanceSq > maxDistanceSq) continue;
			if (falloffPerUnit > 0) {
				const beyond = Math.sqrt(distanceSq) - lod.halfWidth;
				if (beyond > 0 && baked[o + 12] < minScale * (1 + falloffPerUnit * beyond)) continue;
			}
			if (
				lod.clip &&
				baked[o + 12] * radiusMerc < lod.halfWidth * 0.25 &&
				!onScreen(lod.clip, baked[o], baked[o + 1], cmToMerc * baked[o + 2], FRUSTUM_MARGIN)
			) {
				continue;
			}
		}

		let t = (offset + written) * 16;
		target[t] = cmToMerc * baked[o + 3];
		target[t + 1] = cmToMerc * baked[o + 4];
		target[t + 2] = cmToMerc * baked[o + 5];
		target[t + 3] = 0;
		target[t + 4] = cmToMerc * baked[o + 6];
		target[t + 5] = cmToMerc * baked[o + 7];
		target[t + 6] = cmToMerc * baked[o + 8];
		target[t + 7] = 0;
		target[t + 8] = cmToMerc * baked[o + 9];
		target[t + 9] = cmToMerc * baked[o + 10];
		target[t + 10] = cmToMerc * baked[o + 11];
		target[t + 11] = 0;
		target[t + 12] = baked[o];
		target[t + 13] = baked[o + 1];
		target[t + 14] = cmToMerc * baked[o + 2];
		target[t + 15] = 1;
		written++;
	}
	return written;
}
