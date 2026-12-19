import { describe, expect, it, vi } from 'vitest';

vi.mock('$lib/data/exp.svelte', () => ({
	expData: { getExpDataByLevel: vi.fn() }
}));
vi.mock('$lib/data/pals.svelte', () => ({
	palsData: { getByKey: vi.fn() }
}));
vi.mock('$lib/utils', () => ({ getStats: vi.fn() }));
vi.mock('$states', () => ({ getAppState: vi.fn() }));

import { expData } from '$lib/data/exp.svelte';
import { palsData } from '$lib/data/pals.svelte';
import { getStats } from '$lib/utils';
import { getAppState } from '$states';
import { EntryState } from '$types';
import {
	editAlpha,
	editAwakened,
	editImported,
	editLucky,
	exactCharacterId,
	handleMaxOutPal
} from './pals';

function pal() {
	return {
		character_id: 'SheepBall',
		is_boss: false,
		is_lucky: false,
		is_awakened: false,
		is_imported: false,
		state: EntryState.NONE
	} as any;
}

describe('editAwakened', () => {
	it('flips the flag and marks the pal modified', () => {
		const target = pal();
		editAwakened(target);
		expect(target.is_awakened).toBe(true);
		expect(target.state).toBe(EntryState.MODIFIED);
		editAwakened(target);
		expect(target.is_awakened).toBe(false);
	});

	it('leaves boss, lucky, imported and character_id alone', () => {
		const target = pal();
		editAwakened(target);
		expect(target.is_boss).toBe(false);
		expect(target.is_lucky).toBe(false);
		expect(target.is_imported).toBe(false);
		expect(target.character_id).toBe('SheepBall');
	});
});

describe('editImported', () => {
	it('flips the flag and marks the pal modified', () => {
		const target = pal();
		editImported(target);
		expect(target.is_imported).toBe(true);
		expect(target.state).toBe(EntryState.MODIFIED);
		editImported(target);
		expect(target.is_imported).toBe(false);
	});

	it('leaves awakened, boss, lucky and character_id alone', () => {
		const target = pal();
		editImported(target);
		expect(target.is_awakened).toBe(false);
		expect(target.is_boss).toBe(false);
		expect(target.is_lucky).toBe(false);
		expect(target.character_id).toBe('SheepBall');
	});
});

describe('exact character ids', () => {
	it.each(['BOSS_WorldTreeDragon_otomo', 'BOSS_KingWhale_Otomo'])(
		'keeps %s whatever the alpha and lucky toggles say',
		(id) => {
			const target = { ...pal(), character_id: id, is_boss: true };
			for (const toggle of [editAlpha, editLucky, editLucky, editAlpha]) {
				toggle(target);
				expect(target.character_id).toBe(id);
				expect(target.is_boss || target.is_lucky).toBe(true);
			}
		}
	);

	it.each([
		['KingWhale', 'BOSS_KingWhale_Otomo'],
		['WorldTreeDragon', 'BOSS_WorldTreeDragon_otomo']
	])('turns a plain %s into %s', (plain, exact) => {
		const target = { ...pal(), character_id: plain };
		editAlpha(target);
		expect(target.character_id).toBe(exact);
	});

	it('leaves the tower form alone', () => {
		expect(exactCharacterId('GYM_WorldTreeDragon')).toBeNull();
	});
});

describe('handleMaxOutPal', () => {
	it('sets awakened but leaves imported alone', async () => {
		vi.mocked(getAppState).mockReturnValue({
			settings: { cheat_mode: false }
		} as any);
		vi.mocked(expData.getExpDataByLevel).mockResolvedValue({
			PalTotalEXP: 1_000_000,
			PalNextEXP: 0
		} as any);
		vi.mocked(palsData.getByKey).mockReturnValue({
			max_full_stomach: 300,
			work_suitability: {}
		} as any);
		vi.mocked(getStats).mockImplementation((p: any) => {
			p.max_hp = p.is_awakened ? 990_000 : 900_000;
			return undefined;
		});

		const target = pal();
		target.character_key = 'sheepball';
		target.work_suitability = {};

		await handleMaxOutPal(target, { level: 80 } as any);

		expect(target.is_awakened).toBe(true);
		expect(target.is_imported).toBe(false);
		expect(target.hp).toBe(990_000);
	});
});
