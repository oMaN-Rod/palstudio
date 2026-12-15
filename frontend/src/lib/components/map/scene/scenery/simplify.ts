import { MeshoptSimplifier } from 'meshoptimizer/simplifier';

export type LodInput = { positions: Float32Array; normals: Float32Array; indices: Uint32Array };

// The scenery shader needs only position and normal. Re-indexing also drops
// vertices that would otherwise stay resident in both GPU buffers.
export async function simplify(input: LodInput): Promise<LodInput | null> {
	const { indices, positions, normals } = input;
	await MeshoptSimplifier.ready;
	const [reduced] = MeshoptSimplifier.simplify(
		indices,
		positions,
		3,
		Math.floor(indices.length / 12) * 3,
		0.012,
		['LockBorder', 'Permissive']
	);
	if (!reduced.length || reduced.length > indices.length * 0.8) return null;
	const [remap, count] = MeshoptSimplifier.compactMesh(reduced);
	const compact = (src: Float32Array) => {
		const dst = new Float32Array(count * 3);
		for (let i = 0; i < remap.length; i++) {
			const target = remap[i];
			if (target >= count) continue;
			for (let j = 0; j < 3; j++) dst[target * 3 + j] = src[i * 3 + j];
		}
		return dst;
	};
	return { indices: reduced, positions: compact(positions), normals: compact(normals) };
}
