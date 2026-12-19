import { describe, expect, it } from 'vitest';
import type { ItemContainerSlot } from '$types';
import { copyItemToSlot } from './item-slots';

describe('copyItemToSlot', () => {
	it('copies an egg into an empty slot with independent data and marks it modified', () => {
		const egg = {
			type: 'egg' as const,
			local_id: '11111111-2222-3333-4444-555555555555',
			modified: false,
			character_id: 'SheepBall',
			gender: 'Male',
			durability: 0,
			talent_hp: 70,
			talent_shot: 60,
			talent_defense: 50,
			learned_skills: ['EPalWazaID::Move_Water'],
			active_skills: ['EPalWazaID::Move_Fire'],
			passive_skills: ['Rare']
		};
		const source = { slot_index: 3, static_id: 'EggSheepBall', count: 1, dynamic_item: egg };
		const target: ItemContainerSlot = { slot_index: 7, static_id: 'None', count: 0 };
		const before = structuredClone(source);

		copyItemToSlot(source, target);

		expect(target).toEqual({
			...before,
			slot_index: 7,
			dynamic_item: {
				...before.dynamic_item,
				local_id: '00000000-0000-0000-0000-000000000000',
				modified: true
			}
		});
		expect(target.dynamic_item).not.toBe(egg);
		target.dynamic_item?.active_skills.push('EPalWazaID::Move_Water');
		expect(source).toEqual(before);
	});
});
