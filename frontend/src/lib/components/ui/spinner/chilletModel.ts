// Reads Chillet's game model and cuts its head out, with no three.js: a glb
// reader that covers what the exporter actually emits for Pal models (one
// mesh node with a dequantizing translation and scale, KHR_mesh_quantization
// attributes in EXT_meshopt_compression buffer views, KHR_texture_transform,
// webp images). Only the standalone meshopt decoder (~29 KB, no three.js
// imports) is borrowed.
import { MeshoptDecoder } from 'three/examples/jsm/libs/meshopt_decoder.module.js';
// A named import lets Vite tree-shake the rest of the 35 KB manifest away.
import { weaseldragon as chilletEntry } from '../../../../../../data/json/pal_meshes.json';

// The model is in metres, standing at the origin and facing +Z. Keeping only
// triangles above HEAD_MIN_Y and in front of HEAD_MIN_Z isolates the head, ears
// and cheek fins, minus the back crest.
const HEAD_MIN_Y = 1.45;
const HEAD_MIN_Z = 0.25;

/** One material's share of the head: interleaved position, normal, uv. */
export interface HeadPart {
	/** 8 floats per vertex (x y z, nx ny nz, u v), non-indexed triangles. */
	vertices: Float32Array;
	image: ImageBitmap;
	alphaCutoff: number;
	doubleSided: boolean;
	/** The body draws first; eye and mouth decals sit on top of it. */
	isBody: boolean;
}

export interface Head {
	parts: HeadPart[];
	/** Half the head's height; geometry is centred on the origin. */
	halfHeight: number;
	/** Half the bounding-box diagonal, for framing the camera. */
	radius: number;
}

/* eslint-disable @typescript-eslint/no-explicit-any -- glTF JSON is untyped. */
type Json = any;

const COMPONENTS: Record<string, number> = { SCALAR: 1, VEC2: 2, VEC3: 3, VEC4: 4 };

function readGlb(buffer: ArrayBuffer): { json: Json; bin: Uint8Array } {
	const view = new DataView(buffer);
	if (view.getUint32(0, true) !== 0x46546c67) throw new Error('not a glb');
	let offset = 12;
	let json: Json = null;
	let bin = new Uint8Array(0);
	while (offset < buffer.byteLength) {
		const length = view.getUint32(offset, true);
		const type = view.getUint32(offset + 4, true);
		const body = new Uint8Array(buffer, offset + 8, length);
		if (type === 0x4e4f534a) json = JSON.parse(new TextDecoder().decode(body));
		else if (type === 0x004e4942) bin = body;
		offset += 8 + length;
	}
	if (!json) throw new Error('glb has no JSON chunk');
	return { json, bin };
}

function bufferViewBytes(json: Json, bin: Uint8Array, index: number): Uint8Array {
	const bv = json.bufferViews[index];
	const meshopt = bv.extensions?.EXT_meshopt_compression;
	if (meshopt) {
		const source = bin.subarray(
			meshopt.byteOffset ?? 0,
			(meshopt.byteOffset ?? 0) + meshopt.byteLength
		);
		const target = new Uint8Array(meshopt.count * meshopt.byteStride);
		MeshoptDecoder.decodeGltfBuffer(
			target,
			meshopt.count,
			meshopt.byteStride,
			source,
			meshopt.mode,
			meshopt.filter ?? 'NONE'
		);
		return target;
	}
	return bin.subarray(bv.byteOffset ?? 0, (bv.byteOffset ?? 0) + bv.byteLength);
}

/** Reads an accessor into floats, applying KHR_mesh_quantization normalization. */
function readAccessor(json: Json, bin: Uint8Array, index: number): Float32Array {
	const acc = json.accessors[index];
	const bv = json.bufferViews[acc.bufferView];
	const bytes = bufferViewBytes(json, bin, acc.bufferView);
	const data = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
	const components = COMPONENTS[acc.type];
	const size = { 5120: 1, 5121: 1, 5122: 2, 5123: 2, 5125: 4, 5126: 4 }[
		acc.componentType as number
	]!;
	const stride =
		bv.byteStride ?? bv.extensions?.EXT_meshopt_compression?.byteStride ?? components * size;
	const out = new Float32Array(acc.count * components);
	const norm = acc.normalized === true;
	for (let i = 0; i < acc.count; i++) {
		for (let c = 0; c < components; c++) {
			const at = (acc.byteOffset ?? 0) + i * stride + c * size;
			let v: number;
			switch (acc.componentType) {
				case 5120:
					v = data.getInt8(at);
					if (norm) v = Math.max(v / 127, -1);
					break;
				case 5121:
					v = data.getUint8(at);
					if (norm) v /= 255;
					break;
				case 5122:
					v = data.getInt16(at, true);
					if (norm) v = Math.max(v / 32767, -1);
					break;
				case 5123:
					v = data.getUint16(at, true);
					if (norm) v /= 65535;
					break;
				case 5125:
					v = data.getUint32(at, true);
					break;
				default:
					v = data.getFloat32(at, true);
			}
			out[i * components + c] = v;
		}
	}
	return out;
}

/** Rotates v by unit quaternion q in place. */
function rotate(q: number[], v: number[]): void {
	const [x, y, z, w] = q;
	const [vx, vy, vz] = v;
	const tx = 2 * (y * vz - z * vy);
	const ty = 2 * (z * vx - x * vz);
	const tz = 2 * (x * vy - y * vx);
	v[0] = vx + w * tx + (y * tz - z * ty);
	v[1] = vy + w * ty + (z * tx - x * tz);
	v[2] = vz + w * tz + (x * ty - y * tx);
}

async function image(json: Json, bin: Uint8Array, textureIndex: number): Promise<ImageBitmap> {
	const img = json.images[json.textures[textureIndex].source];
	const bytes = bufferViewBytes(json, bin, img.bufferView);
	// glTF puts the uv origin top-left, which is how an unflipped upload lands.
	return createImageBitmap(new Blob([bytes as BlobPart], { type: img.mimeType }), {
		premultiplyAlpha: 'none',
		colorSpaceConversion: 'none'
	});
}

export async function loadChilletHead(): Promise<Head> {
	const response = await fetch(`/models/pals/${chilletEntry.file}`);
	if (!response.ok) throw new Error(`model fetch failed: ${response.status}`);
	const [{ json, bin }] = await Promise.all([
		response.arrayBuffer().then(readGlb),
		MeshoptDecoder.ready
	]);

	const node = json.nodes.find((n: Json) => n.mesh !== undefined);
	const t: number[] = node.translation ?? [0, 0, 0];
	const s: number[] = node.scale ?? [1, 1, 1];
	const r: number[] = node.rotation ?? [0, 0, 0, 1];
	const mesh = json.meshes[node.mesh];

	type Raw = { tris: number[][]; prim: Json };
	const raws: Raw[] = [];
	const positionCache = new Map<number, Float32Array>();
	const min = [Infinity, Infinity, Infinity];
	const max = [-Infinity, -Infinity, -Infinity];

	for (const prim of mesh.primitives) {
		const posIndex = prim.attributes.POSITION;
		let pos = positionCache.get(posIndex);
		if (!pos) {
			pos = readAccessor(json, bin, posIndex);
			for (let i = 0; i < pos.length; i += 3) {
				const v = [pos[i] * s[0], pos[i + 1] * s[1], pos[i + 2] * s[2]];
				rotate(r, v);
				pos[i] = v[0] + t[0];
				pos[i + 1] = v[1] + t[1];
				pos[i + 2] = v[2] + t[2];
			}
			positionCache.set(posIndex, pos);
		}
		const index = readAccessor(json, bin, prim.indices);
		const keep = (i: number) => pos[i * 3 + 1] > HEAD_MIN_Y && pos[i * 3 + 2] > HEAD_MIN_Z;
		const tris: number[][] = [];
		for (let k = 0; k < index.length; k += 3) {
			const tri = [index[k], index[k + 1], index[k + 2]];
			if (!tri.every(keep)) continue;
			tris.push(tri);
			for (const i of tri) {
				for (let c = 0; c < 3; c++) {
					min[c] = Math.min(min[c], pos[i * 3 + c]);
					max[c] = Math.max(max[c], pos[i * 3 + c]);
				}
			}
		}
		if (tris.length) raws.push({ tris, prim });
	}
	if (!raws.length) throw new Error('head cut is empty');

	const center = [0, 1, 2].map((c) => (min[c] + max[c]) / 2);
	const parts = await Promise.all(
		raws.map(async ({ tris, prim }): Promise<HeadPart> => {
			const pos = positionCache.get(prim.attributes.POSITION)!;
			const nrm = readAccessor(json, bin, prim.attributes.NORMAL);
			const uv = readAccessor(json, bin, prim.attributes.TEXCOORD_0);
			const material = json.materials[prim.material];
			const texInfo = material.pbrMetallicRoughness.baseColorTexture;
			const xf = texInfo.extensions?.KHR_texture_transform ?? {};
			const [ox, oy] = xf.offset ?? [0, 0];
			const [sx, sy] = xf.scale ?? [1, 1];
			const rot = xf.rotation ?? 0;
			const cos = Math.cos(rot);
			const sin = Math.sin(rot);

			const vertices = new Float32Array(tris.length * 3 * 8);
			let o = 0;
			for (const tri of tris) {
				for (const i of tri) {
					vertices[o++] = pos[i * 3] - center[0];
					vertices[o++] = pos[i * 3 + 1] - center[1];
					vertices[o++] = pos[i * 3 + 2] - center[2];
					const n = [nrm[i * 3], nrm[i * 3 + 1], nrm[i * 3 + 2]];
					rotate(r, n);
					vertices[o++] = n[0];
					vertices[o++] = n[1];
					vertices[o++] = n[2];
					// KHR_texture_transform: offset * rotation * scale, baked in.
					const u = uv[i * 2] * sx;
					const v = uv[i * 2 + 1] * sy;
					vertices[o++] = cos * u + sin * v + ox;
					vertices[o++] = -sin * u + cos * v + oy;
				}
			}
			return {
				vertices,
				image: await image(json, bin, texInfo.index),
				alphaCutoff: material.alphaMode === 'MASK' ? (material.alphaCutoff ?? 0.5) : 0,
				doubleSided: material.doubleSided === true,
				isBody: String(material.name ?? '')
					.toLowerCase()
					.includes('body')
			};
		})
	);
	parts.sort((a, b) => Number(b.isBody) - Number(a.isBody));

	const size = [0, 1, 2].map((c) => max[c] - min[c]);
	return {
		parts,
		halfHeight: size[1] / 2,
		radius: Math.hypot(size[0], size[1], size[2]) / 2
	};
}
