import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { Mesh } from 'three';
import { expect, it } from 'vitest';
import { createMeshoptGLTFLoader } from '../mesh/meshLibrary';
import { useReduced } from './sceneryLod';
import { simplify } from './simplify';

it('retains full detail near the camera, with a dead band at the transition', () => {
	expect(useReduced(32, 10, false)).toBe(true);
	expect(useReduced(74, 10, false)).toBe(false);
	expect(useReduced(74, 10, true)).toBe(true);
	expect(useReduced(160, 10, true)).toBe(false);
	expect(useReduced(18, 3, true)).toBe(false);
});

it('reduces a frequently instanced cliff while preserving valid normals and positions', async () => {
	const path = resolve(
		__dirname,
		'../../../../../../static/models/scenery/SM_Cliff_Formation_6_25a3fe.glb'
	);
	const gltf = await createMeshoptGLTFLoader().parseAsync(
		Uint8Array.from(readFileSync(path)).buffer,
		''
	);
	const mesh = gltf.scene.getObjectByProperty('isMesh', true) as Mesh;
	const geo = mesh.geometry;
	const input = {
		positions: new Float32Array(geo.attributes.position.array),
		normals: new Float32Array(geo.attributes.normal.array),
		indices: new Uint32Array(geo.index!.array)
	};
	const small = await simplify(input);
	expect(small).toBeTruthy();
	expect(small!.indices.length).toBeLessThan(input.indices.length * 0.8);
	expect(small!.indices.length % 3).toBe(0);
	expect(small!.indices.every((i) => i < small!.positions.length / 3)).toBe(true);
	expect(small!.normals.length).toBe(small!.positions.length);
	expect(small!.normals.every(Number.isFinite)).toBe(true);
	expect(small!.positions.every(Number.isFinite)).toBe(true);
});
