import { BoxGeometry, InstancedMesh, Matrix4, SphereGeometry } from 'three';
import { afterEach, expect, it, vi } from 'vitest';
import { createLodCache, splitDetail, splitMatrices, uploadInstances } from './sceneryLod';
import { simplify } from './simplify';

afterEach(() => vi.unstubAllGlobals());

it('keeps a close copy at full detail even when the rest are distant', () => {
	const matrices = new Float32Array(16 * 6);
	const projection = new Matrix4();
	projection.elements[7] = 1;
	for (let i = 0; i < 6; i++)
		new Matrix4().makeTranslation(i, i % 3 === 0 ? 0 : 4, 0).toArray(matrices, i * 16);
	const flags = new Uint8Array(6);
	const n = splitDetail(matrices, 6, 1, 60, 10, projection.elements, 1, flags);
	expect(n).toBe(4);
	const far = new Float32Array(n * 16);
	splitMatrices(matrices, far, flags, 6);
	expect([matrices[12], matrices[28]]).toEqual([0, 3]);
	expect([far[12], far[28], far[44], far[60]]).toEqual([1, 2, 4, 5]);
	expect(splitDetail(matrices, 6, 1, 60, 3, projection.elements, 1, flags)).toBe(0);
});
it('uploads only the visible prefix and hides empty batches', () => {
	const inst = new InstancedMesh(new BoxGeometry(), undefined, 80);
	uploadInstances(inst, 40);
	uploadInstances(inst, 5);
	expect(inst.instanceMatrix.updateRanges).toEqual([{ start: 0, count: 80 }]);
	uploadInstances(inst, 0);
	expect(inst.visible).toBe(false);
});
it('keeps the original while loading and releases worker geometry on eviction', async () => {
	let worker: Stub;
	class Stub {
		constructor() {
			worker = this;
		}
		postMessage = vi.fn();
		terminate = vi.fn();
		onmessage = vi.fn();
	}
	vi.stubGlobal('Worker', Stub);
	const source = new SphereGeometry(10, 48, 48);
	const repaint = vi.fn();
	const cache = createLodCache(repaint);
	expect(cache.request(source)).toBe(source);
	expect(cache.request(source)).toBe(source);
	expect(worker!.postMessage).toHaveBeenCalledTimes(1);
	const { input, id } = worker!.postMessage.mock.calls[0][0];
	expect(input.positions.buffer).not.toBe(source.attributes.position.array.buffer);
	const result = await simplify(input);
	worker!.onmessage({ data: { id, result } });
	expect(repaint).toHaveBeenCalledOnce();
	const small = cache.request(source);
	expect(small.index!.count).toBeLessThan(source.index!.count);
	const release = vi.spyOn(small, 'dispose');
	source.dispose();
	expect(release).toHaveBeenCalledOnce();
	worker!.onmessage({ data: { id, result } });
	expect(repaint).toHaveBeenCalledOnce();
	cache.clear();
	expect(worker!.terminate).toHaveBeenCalledOnce();
});
