import { describe, expect, it } from 'vitest';
import { resolvePalModelKey } from './palModelKey';

const INVENTORY = new Set([
	'anubis',
	'blackpuppy',
	'cubeturtle',
	'cubeturtle_neutral',
	'elecpanda',
	'grimgirl',
	'kingwhale',
	'nightlady',
	'whitealiendragon',
	'yeti',
	'yeti_grass'
]);
const has = (key: string) => INVENTORY.has(key);

describe('resolvePalModelKey', () => {
	it.each([
		['GYM_ElecPanda_Otomo_Skin001', 'grassboss_skin001'],
		['GYM_LilyQueen_Otomo_Skin002', 'lilyqueen_skin002'],
		['LilyQueen_Dark_Skin002', 'lilyqueen_ice_skin002']
	])('uses the blueprint mesh for %s', (id, expected) => {
		expect(resolvePalModelKey(id, (key) => key === expected)).toBe(expected);
	});

	it('does not replace a missing skin with the ordinary model', () => {
		expect(resolvePalModelKey('Anubis_Skin001', has)).toBeNull();
	});

	it('takes an exact model key as it stands', () => {
		expect(resolvePalModelKey('anubis', has)).toBe('anubis');
	});

	it('matches the manifest case, whatever case the caller holds', () => {
		expect(resolvePalModelKey('Anubis', has)).toBe('anubis');
	});

	it('prefers a variant that has its own model over the base it derives from', () => {
		expect(resolvePalModelKey('cubeturtle_neutral', has)).toBe('cubeturtle_neutral');
	});

	it('falls back to the base model for a variant with no model of its own', () => {
		expect(resolvePalModelKey('blackpuppy_ice', has)).toBe('blackpuppy');
	});

	it('peels as many variant tokens as it takes', () => {
		expect(resolvePalModelKey('nightlady_dark_2', has)).toBe('nightlady');
	});

	it.each([
		['boss_kingwhale', 'kingwhale'],
		['predator_grimgirl', 'grimgirl'],
		['raid_nightlady', 'nightlady'],
		['summon_whitealiendragon', 'whitealiendragon'],
		['gym_elecpanda', 'elecpanda'],
		['POLICE_Yeti', 'yeti'],
		['Quest_Farmer03_Anubis', 'anubis']
	])('strips the spawn-context prefix on %s', (id, expected) => {
		expect(resolvePalModelKey(id, has)).toBe(expected);
	});

	it.each([
		['BOSS_KingWhale_Otomo', 'kingwhale'],
		['SUMMON_WhiteAlienDragon_MAX', 'whitealiendragon'],
		['RAID_NightLady_Dark_2', 'nightlady'],
		['PREDATOR_Yeti', 'yeti']
	])('resolves %s, prefix and suffix together', (id, expected) => {
		expect(resolvePalModelKey(id, has)).toBe(expected);
	});

	it('never peels down to a bare prefix token', () => {
		expect(resolvePalModelKey('boss_nothing_here', (key) => key === 'boss')).toBeNull();
	});

	it('strips at most one prefix, so a Pal really named after one survives', () => {
		expect(resolvePalModelKey('raid_boss_thing', (key) => key === 'boss_thing')).toBe('boss_thing');
	});

	it('returns null when no amount of peeling finds a model', () => {
		expect(resolvePalModelKey('blackfurdragon', has)).toBeNull();
	});

	it('returns null for a single token with no model', () => {
		expect(resolvePalModelKey('garm', has)).toBeNull();
	});

	it('returns null for an empty key rather than matching something', () => {
		expect(resolvePalModelKey('', has)).toBeNull();
	});
});
