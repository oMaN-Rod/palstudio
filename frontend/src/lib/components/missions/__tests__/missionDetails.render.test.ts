// @vitest-environment jsdom
import { render, screen } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';

import { installViewportStub } from '$utils/__tests__/fixtures/viewportStub';

vi.mock('$states', () => ({ getAppState: () => ({}), getModalState: () => ({}) }));

vi.mock('$lib/data/items.svelte', () => ({
	itemsData: {
		getByKey: (id: string) => ({
			id,
			info: { localized_name: `name of ${id}`, description: '' },
			details: {
				icon: 'egg',
				type_a: 'Material',
				type_b: 'MaterialPalEgg',
				rarity: 4,
				weight: 50,
				dynamic: { type: 'egg', passive_skills: [] }
			}
		})
	}
}));

vi.mock('$lib/data/pals.svelte', () => ({
	palsData: { getByKey: () => undefined }
}));

vi.mock('$utils', async (importOriginal) => ({
	...(await importOriginal<Record<string, unknown>>()),
	assetLoader: { loadImage: (path: string) => path }
}));

installViewportStub();
const { default: MissionDetails } = await import('../MissionDetails.svelte');

describe('MissionDetails egg rewards', () => {
	it('shows the egg item and its level when eggs are the only reward', () => {
		const { container } = render(MissionDetails, {
			mission: {
				id: 'Sub_1',
				localized_name: 'Dragon',
				description: '',
				quest_type: 'Sub',
				rewards: {
					eggs: [
						{
							item_id: 'PalEgg_WorldTreeDragon_01',
							pal: 'BOSS_WorldTreeDragon_otomo',
							level: 1,
							rank: 1,
							talent_level: -1
						}
					]
				}
			}
		});

		expect(screen.getByText('Rewards')).not.toBeNull();
		expect(screen.getAllByAltText('name of PalEgg_WorldTreeDragon_01').length).toBeGreaterThan(0);
		expect(screen.getByText('Level 1')).not.toBeNull();
		expect(container.textContent).not.toContain('-1');
	});
});
