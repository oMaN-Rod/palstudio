import { EntryState } from '$types';
import * as utils from '$utils';
import { describe, expect, it, vi } from 'vitest';
import type { AppState } from './appState.svelte';
import { processGuilds } from './saveOperations.svelte';

function fixture(chestModified: boolean, baseModified: boolean) {
	const container = (id: string, modified: boolean) => ({
		id,
		state: modified ? EntryState.MODIFIED : EntryState.NONE,
		slots: []
	});
	const guild = {
		id: 'guild',
		name: 'Guild',
		state: EntryState.NONE,
		guild_chest: container('chest', chestModified),
		bases: {
			base: {
				id: 'base',
				storage_containers: {
					changed: container('changed', baseModified),
					unchanged: container('unchanged', false)
				}
			}
		}
	};
	return { guild, state: { guilds: { guild } } as unknown as AppState };
}

describe('processGuilds', () => {
	it('emits only the chest when it alone is modified', () => {
		const { guild, state } = fixture(true, false);
		const { modifiedGuilds } = processGuilds(state);
		expect(modifiedGuilds).toEqual([
			['guild', { guild_chest: { ...guild.guild_chest, state: EntryState.MODIFIED } }]
		]);
		expect(guild.guild_chest.state).toBe(EntryState.NONE);
	});

	it('emits the chest and modified base container together', () => {
		const { state } = fixture(true, true);
		const [[, guild]] = processGuilds(state).modifiedGuilds;
		expect(guild.guild_chest?.id).toBe('chest');
		expect(Object.keys(guild.bases!.base.storage_containers)).toEqual(['changed']);
	});

	it('omits an unchanged chest when a base container changes', () => {
		const { state } = fixture(false, true);
		const [[, guild]] = processGuilds(state).modifiedGuilds;
		expect(guild.guild_chest).toBeUndefined();
		expect(Object.keys(guild.bases!.base.storage_containers)).toEqual(['changed']);
	});

	it('emits guild name and level changes without unchanged containers', () => {
		const { state } = fixture(false, false);
		const guild = state.guilds.guild;
		guild.state = EntryState.MODIFIED;
		guild.name = 'Renamed';
		guild.base_camp_level = 7;
		const [[, emitted]] = processGuilds(state).modifiedGuilds;
		expect(emitted.name).toBe('Renamed');
		expect(emitted).toMatchObject({ base_camp_level: 7 });
		expect(emitted.bases!.base.storage_containers).toEqual({});
		expect(emitted.guild_chest).toBeUndefined();
	});

	it('does not copy or emit an unchanged guild', () => {
		const { state } = fixture(false, false);
		const copy = vi.spyOn(utils, 'deepCopy');
		expect(processGuilds(state).modifiedGuilds).toEqual([]);
		expect(copy).not.toHaveBeenCalled();
		copy.mockRestore();
	});
});
