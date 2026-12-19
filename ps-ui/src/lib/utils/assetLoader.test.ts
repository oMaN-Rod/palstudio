import { describe, expect, it } from 'vitest';
import { assetLoader } from './assetLoader';

describe('cleanseCharacterId', () => {
	it.each([
		['GYM_Horus_otomo_Quest_DesertBoss', 'gym_horus'],
		['ThunderDragonMan_Quest_ElectricBoss', 'thunderdragonman'],
		['PREDATOR_NightBlueHorse_Quest_VikingBoss_Rejoin', 'nightbluehorse'],
		['PREDATOR_WhiteTiger_Ground_Quest_VikingBoss_Capture03', 'whitetiger_ground']
	])('strips the boss quest suffix from %s', (key, expected) => {
		expect(assetLoader.cleanseCharacterId(key)).toBe(expected);
	});

	it.each([
		['AmaterasuWolf_Dark_Quest_Enemy', 'amaterasuwolf_dark_quest_enemy'],
		['Quest_Farmer03_SheepBall', 'sheepball'],
		['BOSS_Anubis', 'anubis']
	])('keeps the rest of %s', (key, expected) => {
		expect(assetLoader.cleanseCharacterId(key)).toBe(expected);
	});
});
