import { describe, expect, it } from 'vitest';
import { onScreen } from './viewScale';

describe('onScreen', () => {
	// x and y pass straight through to clip space with w = 1.
	const identity = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];

	it('keeps points inside the screen plus margin', () => {
		expect(onScreen(identity, 0, 0, 0, 0)).toBe(true);
		expect(onScreen(identity, 1.2, 0, 0, 0)).toBe(false);
		expect(onScreen(identity, 1.2, 0, 0, 0.3)).toBe(true);
		expect(onScreen(identity, 0, -1.4, 0, 0.3)).toBe(false);
	});

	it('drops points behind the camera', () => {
		const behind = [...identity];
		behind[15] = -1;
		expect(onScreen(behind, 0, 0, 0, 0.3)).toBe(false);
	});
});
