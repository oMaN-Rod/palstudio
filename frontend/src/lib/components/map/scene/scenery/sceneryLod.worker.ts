import { simplify, type LodInput } from './simplify';

self.onmessage = async ({ data }: { data: { id: number; input: LodInput } }) => {
	const result = await simplify(data.input).catch(() => null);
	self.postMessage(
		{ id: data.id, result },
		{
			transfer: result
				? [result.positions.buffer, result.normals.buffer, result.indices.buffer]
				: []
		}
	);
};
