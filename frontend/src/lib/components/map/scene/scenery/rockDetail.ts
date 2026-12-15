import * as THREE from 'three';

// A small seamless, single-channel relief map. Summing periodic grids keeps
// ledges broad while the higher frequencies fill in when the camera is close.
export function rockDetailTexture() {
	const side = 128;
	const heights = new Float32Array(side * side);
	let seed = 9039;
	for (const size of [8, 16, 32, 64, 128]) {
		const grid = Float32Array.from({ length: size * size }, () => {
			seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
			return seed / 4294967296 - 0.5;
		});
		const at = (x: number, y: number) => grid[(y % size) * size + (x % size)];
		const weight = Math.pow(8 / size, 0.42);
		for (let y = 0; y < side; y++)
			for (let x = 0; x < side; x++) {
				const u = (x * size) / side,
					v = (y * size) / side;
				const i = Math.floor(u),
					j = Math.floor(v),
					fx = u - i,
					fy = v - j;
				const a = at(i, j) * (1 - fx) + at(i + 1, j) * fx;
				const b = at(i, j + 1) * (1 - fx) + at(i + 1, j + 1) * fx;
				heights[y * side + x] += weight * (a * (1 - fy) + b * fy);
			}
	}
	// The last mip should contribute zero contrast, even for a biased seed.
	const mean = heights.reduce((sum, h) => sum + h, 0) / heights.length;
	const data = Uint8Array.from(heights, (h) => Math.max(0, Math.min(255, 128 + 128 * (h - mean))));
	const texture = new THREE.DataTexture(data, side, side, THREE.RedFormat);
	texture.wrapS = texture.wrapT = THREE.RepeatWrapping;
	texture.generateMipmaps = true;
	texture.minFilter = THREE.LinearMipmapLinearFilter;
	texture.magFilter = THREE.LinearFilter;
	texture.needsUpdate = true;
	return texture;
}
