import sharp from 'sharp';
import { expect, it } from 'vitest';
import { MAIN_MAP_SEA_LEVEL_CM, MAP_SIZE, worldToPixel } from './utils';

async function sample(x: number, y: number, zoom: number) {
	const [px, py] = worldToPixel(x, y, 'MainMap');
	const side = 512 * 2 ** zoom;
	const col = Math.floor((px * side) / MAP_SIZE);
	const row = side - 1 - Math.floor((py * side) / MAP_SIZE);
	const tile = `static/maps/dem/mainmap/${zoom}/${col >> 9}/${row >> 9}.png`;
	const [red, green] = await sharp(tile)
		.extract({ left: col % 512, top: row % 512, width: 1, height: 1 })
		.raw()
		.toBuffer();
	return red * 512 + green * 2 - 50000;
}

it.each([0, 1, 2, 3, 4])(
	'keeps the MainMap ocean level across landscape edges at zoom %i',
	async (zoom) => {
		// Deep channel north of Grizzbolt, empty grid to its west, and beneath Sunreach.
		for (const [x, y] of [
			[-405000, 180000],
			[-424000, 145000],
			[-809414, 23955],
			[-539710, -320080] // Sea-level river behind a ridge, confirmed by a fishing spot.
		]) {
			expect(await sample(x, y, zoom)).toBe(MAIN_MAP_SEA_LEVEL_CM);
		}
		// The sanctuary is dry land below world zero, just above the ocean.
		const island = await sample(-443860, 183689, zoom);
		expect(island).toBeGreaterThan(MAIN_MAP_SEA_LEVEL_CM);
		expect(island).toBeLessThan(0);
	}
);
