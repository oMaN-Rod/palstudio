import { describe, expect, it } from 'vitest';

import { newPoolEntry } from '$lib/breeding/settings';
import type { Pal, Player } from '$types';
import { saveOwnedPals, selectionPals } from '../breedingPageHelpers';

// A Pal as the save editor hands it over: IVs live in the talent_* fields.
const pal = (patch: Partial<Pal> = {}) =>
	({
		character_id: 'SheepBall',
		gender: 'Male',
		passive_skills: ['Legend'],
		instance_id: 'inst-1',
		nickname: 'Lamb',
		level: 12,
		owner_uid: 'player-1',
		talent_hp: 90,
		talent_shot: 70,
		talent_defense: 0
	}) as unknown as Pal;

describe('saveOwnedPals', () => {
	it('sends each pal with its IVs mapped onto the breeding request', () => {
		const players = { 'player-1': { pals: { a: pal() } } } as unknown as Record<string, Player>;
		expect(saveOwnedPals(players, 'player-1')).toEqual([
			expect.objectContaining({
				character_id: 'SheepBall',
				origin: 'owned',
				passive_skills: ['Legend'],
				// `attack` is the save's `talent_shot`; a real 0 must survive, not become "unknown".
				ivs: { hp: 90, attack: 70, defense: 0 }
			})
		]);
	});
});

describe('selectionPals', () => {
	it("sends each pool entry's own gender and passives, so two of one species stay distinct", () => {
		const pool = [
			newPoolEntry('Kitsunebi', { gender: 'Male', passives: ['MoveSpeed_up_2'] }),
			newPoolEntry('Kitsunebi', { gender: 'Female', passives: ['MoveSpeed_up_3'] })
		];
		expect(pool[0].id).not.toBe(pool[1].id);
		expect(selectionPals(pool)).toEqual([
			{
				character_id: 'Kitsunebi',
				gender: 'Male',
				passive_skills: ['MoveSpeed_up_2'],
				origin: 'selected',
				ivs: undefined
			},
			{
				character_id: 'Kitsunebi',
				gender: 'Female',
				passive_skills: ['MoveSpeed_up_3'],
				origin: 'selected',
				ivs: undefined
			}
		]);
	});
});
