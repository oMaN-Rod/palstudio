import * as THREE from 'three';
import type { LodInput } from './simplify';

// Hysteresis limits swaps at the detail boundary during small pans.
export function useReduced(diameter: number, minPixels: number, wasReduced: boolean) {
	if (minPixels <= 3) return false;
	const threshold = Math.min(138, 52 + minPixels * 2.2);
	return diameter < threshold * (wasReduced ? 1.12 : 0.88);
}

export function createLodCache(repaint: () => void) {
	let worker: Worker | undefined;
	let failed = false;
	let serial = 0;
	const entries = new Map<THREE.BufferGeometry, { id: number; reduced?: THREE.BufferGeometry }>();
	const pending = new Map<number, THREE.BufferGeometry>();
	function release(source: THREE.BufferGeometry) {
		const entry = entries.get(source);
		if (!entry) return;
		source.removeEventListener('dispose', onDispose);
		pending.delete(entry.id);
		entry.reduced?.dispose();
		entries.delete(source);
	}
	function onDispose(event: { target: THREE.BufferGeometry }) {
		release(event.target);
	}
	function stop() {
		worker?.terminate();
		worker = undefined;
		pending.clear();
	}
	function start() {
		const w = new Worker(new URL('./sceneryLod.worker.ts', import.meta.url), { type: 'module' });
		w.onerror = () => {
			failed = true;
			stop();
		};
		w.onmessage = ({ data }: { data: { id: number; result: LodInput | null } }) => {
			const source = pending.get(data.id);
			pending.delete(data.id);
			const entry = source && entries.get(source);
			if (!entry || !data.result) return;
			const { indices, positions, normals } = data.result;
			const geo = new THREE.BufferGeometry();
			geo.setAttribute('position', new THREE.BufferAttribute(positions, 3));
			geo.setAttribute('normal', new THREE.BufferAttribute(normals, 3));
			geo.setIndex(new THREE.BufferAttribute(indices, 1));
			entry.reduced = geo;
			repaint();
		};
		return w;
	}
	return {
		request(source: THREE.BufferGeometry) {
			const cached = entries.get(source);
			if (cached) return cached.reduced ?? source;
			const index = source.index;
			const { position, normal } = source.attributes;
			if (
				failed ||
				!index ||
				index.count < 1200 ||
				!normal ||
				position.itemSize !== 3 ||
				normal.itemSize !== 3 ||
				position.array.length !== 3 * position.count ||
				normal.array.length !== 3 * position.count
			)
				return source;
			try {
				worker ??= start();
				const input = {
					positions: new Float32Array(position.array),
					normals: new Float32Array(normal.array),
					indices: new Uint32Array(index.array)
				};
				const id = ++serial;
				worker.postMessage({ id, input }, [
					input.positions.buffer,
					input.normals.buffer,
					input.indices.buffer
				]);
				entries.set(source, { id });
				pending.set(id, source);
				source.addEventListener('dispose', onDispose);
			} catch {
				failed = true;
				stop();
			}
			return source;
		},
		clear() {
			stop();
			for (const source of entries.keys()) release(source);
		}
	};
}

// Only allocate a second batch when some copies are big enough to need the
// original mesh and enough small copies survive to justify another draw call.
export function splitDetail(
	matrices: Float32Array,
	count: number,
	radius: number,
	pixels: number,
	minPixels: number,
	clip: ArrayLike<number> | null,
	centerDepth: number,
	previous: Uint8Array
) {
	let small = 0;
	for (let i = 0; i < count; i++) {
		const o = i * 16;
		const w = clip
			? clip[3] * matrices[o + 12] +
				clip[7] * matrices[o + 13] +
				clip[11] * matrices[o + 14] +
				clip[15]
			: 0;
		const perspective = w > 0 && centerDepth > 0 ? centerDepth / w : 1;
		let scaleSq = 0;
		for (let j = o; j < o + 12; j += 4) {
			scaleSq = Math.max(scaleSq, matrices[j] ** 2 + matrices[j + 1] ** 2 + matrices[j + 2] ** 2);
		}
		const diameter = 2 * radius * pixels * Math.sqrt(scaleSq) * perspective;
		previous[i] = useReduced(diameter, minPixels, previous[i] === 1) ? 1 : 0;
		small += previous[i];
	}
	return small === count || small >= 4 ? small : 0;
}

export function splitMatrices(
	source: Float32Array,
	target: Float32Array,
	flags: Uint8Array,
	count: number
) {
	let full = 0,
		small = 0;
	for (let i = 0; i < count; i++) {
		const out = flags[i] ? target : source;
		const offset = 16 * (flags[i] ? small++ : full++);
		if (out !== source || offset !== i * 16) {
			for (let k = 0; k < 16; k++) out[offset + k] = source[16 * i + k];
		}
	}
}

export function uploadInstances(inst: THREE.InstancedMesh, count: number) {
	inst.visible = count > 0;
	inst.count = count;
	if (!count) return;
	inst.instanceMatrix.clearUpdateRanges();
	inst.instanceMatrix.addUpdateRange(0, count * 16);
	inst.instanceMatrix.needsUpdate = true;
}
