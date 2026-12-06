import { describe, expect, it } from 'vitest';

import { formatBreedingChance, formatBreedingDuration } from './breedingHelpers';

describe('formatBreedingDuration', () => {
	it('uses one unit under an hour and two beyond it', () => {
		expect(formatBreedingDuration(45 * 60)).toBe('45m');
		expect(formatBreedingDuration((2 * 60 + 15) * 60)).toBe('2h 15m');
		expect(formatBreedingDuration(28 * 60 * 60)).toBe('1d 4h');
	});

	it('never shows a zero for a real step, and is stable for junk input', () => {
		// The cheapest possible step is one egg plus incubation; rounding must not erase it.
		expect(formatBreedingDuration(1)).toBe('1m');
		expect(formatBreedingDuration(0)).toBe('0m');
		expect(formatBreedingDuration(Number.NaN)).toBe('0m');
	});
});

describe('formatBreedingChance', () => {
	it('keeps more digits as the odds shrink', () => {
		// Inheriting all four passives is the textbook 10%.
		expect(formatBreedingChance(0.1)).toBe('10%');
		expect(formatBreedingChance(0.055)).toBe('5.5%');
		expect(formatBreedingChance(0.0185)).toBe('1.9%');
		expect(formatBreedingChance(0.0123)).toBe('1.2%');
		expect(formatBreedingChance(0.0004)).toBe('0.04%');
	});
});
