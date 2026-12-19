import { expData } from '$lib/data/exp.svelte';
import { palsData } from '$lib/data/pals.svelte';
import { getStats } from '$lib/utils';
import { getAppState } from '$states';
import { MAX_LEVEL } from '$lib/constants';
import {
	EntryState,
	type Pal,
	type Player,
	type PresetProfile,
	type WorkSuitability
} from '$types';

const prefixTypeMap = [
	['predator_', 'Predator'],
	['summon_', 'Summon'],
	['raid_', 'Raid'],
	['gym_', 'Tower Boss']
] as const;

export function canBeLucky(character_id: string): [string, boolean] {
	const lowerCaseId = character_id.toLowerCase();
	for (const [prefix, type] of prefixTypeMap) {
		if (lowerCaseId.includes(prefix)) {
			return [type, false];
		}
	}

	return ['', true];
}

// These species are kept under one exact character id.
const EXACT_CHARACTER_IDS = new Map<string, string>([
	['kingwhale', 'KingWhale_Otomo'],
	['worldtreedragon', 'WorldTreeDragon_otomo']
]);

export function exactCharacterId(character_id: string): string | null {
	const bare = character_id
		.replace(/^BOSS_/i, '')
		.replace(/_Otomo$/i, '')
		.toLowerCase();
	return EXACT_CHARACTER_IDS.get(bare) ?? null;
}

export function formatBossCharacterId(pal: Pal): void {
	pal.character_id = pal.character_id.replace('Boss_', 'BOSS_');

	// The game will not load a constrained species unless it stays flagged boss or lucky.
	const exact = exactCharacterId(pal.character_id);
	if (exact) {
		pal.character_id = `BOSS_${exact}`;
		if (!pal.is_boss && !pal.is_lucky) {
			pal.is_boss = true;
		}
		return;
	}

	if (pal && (pal.is_boss || pal.is_lucky) && !pal.character_id.startsWith('BOSS_')) {
		pal.character_id = `BOSS_${pal.character_id}`;
	} else if (pal && !pal.is_boss && !pal.is_lucky && pal.character_id.startsWith('BOSS_')) {
		pal.character_id = pal.character_id.replace('BOSS_', '');
	}
}

export function editLucky(pal: Pal): [string, boolean] {
	const [type, valid] = canBeLucky(pal.character_id);
	if (!valid) {
		return [type, false];
	}
	if (pal) {
		pal.is_lucky = !pal.is_lucky;
		pal.is_boss = pal.is_lucky ? false : pal.is_boss;
		formatBossCharacterId(pal);
		pal.state = EntryState.MODIFIED;
	}
	return [type, true];
}

export function canBeAlpha(character_id: string): [string, boolean] {
	const lowerCaseId = character_id.toLowerCase();
	const excludedPrefixes = [
		...prefixTypeMap,
		['yakushimamonster', 'This'],
		['yakushimaboss001_small', 'This'],
		['quest_farmer03_', 'This']
	];

	for (const [prefix, type] of excludedPrefixes) {
		if (lowerCaseId.startsWith(prefix)) {
			return [type, false];
		}
	}

	return ['', true];
}

export function editAlpha(pal: Pal, force: boolean = false): [string, boolean] {
		const [type, valid] = canBeAlpha(pal.character_id);
		if (!valid) {
			pal.is_boss = false;
			pal.is_lucky = false;
			pal.state = EntryState.MODIFIED;
			return [type, false];
		}
		pal.is_boss = force ? true : !pal.is_boss;
		pal.is_lucky = pal.is_boss ? false : pal.is_lucky;
		formatBossCharacterId(pal);
		pal.state = EntryState.MODIFIED;
		return [type, true];
	}

export function editAwakened(pal: Pal): void {
	pal.is_awakened = !pal.is_awakened;
	pal.state = EntryState.MODIFIED;
}

export function editImported(pal: Pal): void {
	pal.is_imported = !pal.is_imported;
	pal.state = EntryState.MODIFIED;
}

export function formatNickname(nickname: string, prefix: string | undefined) {
	if (prefix && !nickname.startsWith(prefix)) {
		return `${prefix} ${nickname}`;
	}
	return nickname;
}

export async function handleMaxOutPal(pal: Pal, player: Player): Promise<void> {
	if (!pal) return;
	const appState = getAppState();
	pal.level = appState.settings.cheat_mode ? 255 : MAX_LEVEL;
	let maxLevelData;
	try {
		maxLevelData = await expData.getExpDataByLevel(pal.level + 1);
	} catch (error) {
		console.error('Error maxing out pal:', error);
		return;
	}
	pal.exp = maxLevelData.PalTotalEXP - maxLevelData.PalNextEXP;
	editAlpha(pal, true);
	pal.is_awakened = true;
	pal.talent_hp = appState.settings.cheat_mode ? 255 : 100;
	pal.talent_shot = appState.settings.cheat_mode ? 255 : 100;
	pal.talent_defense = appState.settings.cheat_mode ? 255 : 100;
	pal.rank = appState.settings.cheat_mode ? 255 : 5;
	pal.rank_hp = appState.settings.cheat_mode ? 255 : 20;
	pal.rank_defense = appState.settings.cheat_mode ? 255 : 20;
	pal.rank_attack = appState.settings.cheat_mode ? 255 : 20;
	pal.rank_craftspeed = appState.settings.cheat_mode ? 255 : 20;
	getStats(pal, player);
	pal.hp = pal.max_hp;
	pal.state = EntryState.MODIFIED;
	const palData = palsData.getByKey(pal.character_key);
	if (palData) {
		pal.stomach = palData.max_full_stomach;
		for (const [key, value] of Object.entries(palData.work_suitability)) {
			if (value === 0) continue;
			pal.work_suitability[key as WorkSuitability] = Math.min(10 - value, 9);
		}
	} else {
		pal.stomach = 150;
	}
	pal.friendship_point = 200000;
}

export const applyPalPreset = (pal: Pal, presetProfile: PresetProfile, player?: Player): void => {
	if (!presetProfile.pal_preset) return;

	const palData = palsData.getByKey(pal.character_key);
	if (!palData) return;

	const skipKeys = new Set(['character_id', 'character_key', 'lock', 'lock_element', 'element']);
	const [, canBeBossValue] = canBeLucky(pal.character_id);

	for (const [key, value] of Object.entries(presetProfile.pal_preset)) {
		if (skipKeys.has(key) || value == null) continue;

		if (key === 'is_boss' || key === 'is_lucky') {
			handleBossLuckyFlags(pal, palData, key, value as boolean, canBeBossValue);
		} else {
			(pal as Record<string, any>)[key] = value;
		}
	}

	getStats(pal, player);
	pal.hp = pal.max_hp;
	pal.stomach = palData.max_full_stomach;
	pal.state = EntryState.MODIFIED;
};

function handleBossLuckyFlags(
	pal: Pal,
	palData: any,
	key: 'is_boss' | 'is_lucky',
	value: boolean,
	canBeBossValue: boolean
): void {
	if (!canBeBossValue || !palData.is_pal) {
		pal.is_boss = false;
		pal.is_lucky = false;
		return;
	}

	if (key === 'is_boss') {
		pal.is_boss = value;
		if (value) pal.is_lucky = false;
	} else {
		pal.is_lucky = value;
		if (value) pal.is_boss = false;
	}
}

export enum WazaID {
	None = 0,
	Human_Punch = 1,
	WorkAttack = 2,
	Throw = 3,
	Scratch = 4,
	EnergyShot = 5,
	Unique_Anubis_LowRoundKick = 6,
	Unique_Anubis_GroundPunch = 7,
	Unique_Anubis_Tackle = 8,
	Unique_Deer_PushupHorn = 9,
	HyperBeam = 10,
	PowerShot = 11,
	PowerBall = 12,
	Unique_Garm_Bite = 13,
	Intimidate = 14,
	Unique_Boar_Tackle = 15,
	Unique_PinkCat_CatPunch = 16,
	Unique_FlowerDinosaur_Whip = 17,
	Unique_SheepBall_Roll = 18,
	Unique_ChickenPal_ChickenPeck = 19,
	Unique_Gorilla_GroundPunch = 20,
	Unique_Grassmammoth_Earthquake = 21,
	AirCanon = 22,
	Unique_GrassPanda_MusclePunch = 23,
	Unique_RobinHood_BowSnipe = 24,
	Unique_Alpaca_Tackle = 25,
	Unique_KingAlpaca_BodyPress = 26,
	Unique_Werewolf_Scratch = 27,
	Unique_FengyunDeeper_CloudTempest = 28,
	Unique_Baphomet_SwallowKite = 29,
	Unique_HerculesBeetle_BeetleTackle = 30,
	Unique_HawkBird_Storm = 31,
	Unique_Eagle_GlidingNail = 32,
	SelfDestruct = 33,
	SelfDestruct_Bee = 34,
	SelfExplosion = 35,
	Unique_Garm_BiteV2 = 36,
	Unique_GuardianDog_Bite = 37,
	Unique_GuardianDog_BiteV2 = 38,
	RadiantBarrage = 39,
	FireBlast = 40,
	Flamethrower = 41,
	FireBall = 42,
	FlareArrow = 43,
	FireSeed = 44,
	Unique_Horus_FlareBird = 45,
	FlareTornado = 46,
	Inferno = 47,
	Unique_FireKirin_Tackle = 48,
	Unique_AmaterasuWolf_FireCharge = 49,
	Unique_VolcanicMonster_MagmaAttack = 50,
	Unique_FlameBuffalo_FlameHorn = 51,
	Eruption = 52,
	FlameWall = 53,
	FlameFunnel = 54,
	Unique_AmaterasuWolf_Bite = 55,
	Unique_AmaterasuWolf_BiteV2 = 56,
	WaterGun = 57,
	WaterWave = 58,
	HydroPump = 59,
	WaterBall = 60,
	TidalWave = 61,
	AquaJet = 62,
	BubbleShot = 63,
	AcidRain = 64,
	SeaGush = 65,
	RipTide = 66,
	DiversionLaser = 67,
	HydroSlicer = 68,
	Unique_KingWhale_HomingBubble = 69,
	Unique_KingWhale_AquaBlade = 70,
	CreepingBubble = 71,
	Unique_KingWhale_Ripple = 72,
	Unique_KingWhale_Maelstrom = 73,
	Unique_KingWhale_TidalWave = 74,
	Unique_KingWhale_AquaTornado = 75,
	Unique_KingWhale_TidalBore = 76,
	Unique_KingWhale_TidalBore_Ultra = 77,
	Unique_KingWhale_SuperTidalBore = 78,
	Unique_KingWhale_SuperTidalBore_Ultra = 79,
	Unique_KingWhale_WaveTackle = 80,
	Unique_KingWhale_Breaching = 81,
	Unique_KingWhale_Breaching_P3 = 82,
	Unique_KingWhale_BaseCampAttack = 83,
	Unique_KingWhale_HomingBubble_Ultra = 84,
	Unique_KingWhale_AquaBlade_Ultra = 85,
	CreepingBubble_Ultra = 86,
	Unique_KingWhale_Maelstrom_Ultra = 87,
	Unique_KingWhale_AquaTornado_Ultra = 88,
	Unique_KingWhale_WaveTackle_Ultra = 89,
	Unique_KingWhale_Breaching_Ultra = 90,
	Unique_BluePlatypus_Toboggan = 91,
	Unique_TentacleTurtle_HydroSpin = 92,
	Unique_SakuraSaurus_Water_SplashTackle = 93,
	WindCutter = 94,
	GrassTornado = 95,
	SolarBeam = 96,
	SeedMachinegun = 97,
	SeedMine = 98,
	RootAttack = 99,
	SpecialCutter = 100,
	CrossWind = 101,
	ReflectiveShuriken = 102,
	HealingTree = 103,
	Unique_QueenBee_SpinLance = 104,
	ThunderRain = 105,
	ThunderBall = 106,
	LineThunder = 107,
	CrossThunder = 108,
	ThreeThunder = 109,
	ElecWave = 110,
	Thunderbolt = 111,
	ThunderFunnel = 112,
	SpreadPulse = 113,
	LockonLaser = 114,
	LightningStrike = 115,
	ThunderSpear = 116,
	Unique_ElecPanda_ElecScratch = 117,
	Unique_Kirin_LightningTackle = 118,
	Unique_FlowerDinosaur_Electric_ThunderWhip = 119,
	Unique_ThunderDog_Bite = 120,
	Unique_ThunderDog_BiteV2 = 121,
	IceMissile = 122,
	BlizzardLance = 123,
	SnowStorm = 124,
	IcicleThrow = 125,
	IceBlade = 126,
	Unique_IceHorse_IceBladeAttack = 127,
	Unique_IceNarwhal_JumpingHorn = 128,
	Unique_KingAlpaca_Ice_IcePress = 129,
	SandTornado = 130,
	ThrowRock = 131,
	RockLance = 132,
	MudShot = 133,
	StoneShotgun = 134,
	Unique_DrillGame_ShellAttack = 135,
	Unique_Deer_Ground_DirtyHorn = 136,
	Unique_Gorilla_Ground_EarthPunch = 137,
	Unique_GoldenHorse_Bite = 138,
	Unique_GoldenHorse_BiteV2 = 139,
	DarkLaser = 140,
	DarkWave = 141,
	ShadowBall = 142,
	Psychokinesis = 143,
	PoisonShot = 144,
	GhostFlame = 145,
	GravityShot = 146,
	Unique_DarkCrow_TelePoke = 147,
	Unique_Baphomet_Dark_DarkKite = 148,
	Unique_IceHorse_Dark_DarkBladeAttack = 149,
	Unique_AmaterasuWolf_Dark_Bite = 150,
	Unique_AmaterasuWolf_Dark_BiteV2 = 151,
	Unique_BlackPuppy_Bite = 152,
	Unique_BlackPuppy_BiteV2 = 153,
	DragonMeteor = 154,
	DragonBreath = 155,
	DragonWave = 156,
	DragonCanon = 157,
	Unique_FairyDragon_FairyTornado = 158,
	Funnel_DreamDemon = 159,
	Funnel_RaijinDaughter = 160,
	Funnel_RaijinDaughter_Water = 161,
	StardustArrow = 162,
	Tremor = 163,
	FrostBreath = 164,
	DiamondFall = 165,
	BeamSlicer = 166,
	Commet = 167,
	DarkBall = 168,
	PoisonFog = 169,
	DarkLegion = 170,
	DarkCanon = 171,
	DarkArrow = 172,
	DarkPulse = 173,
	Apocalypse = 174,
	StarMine = 175,
	AirBlade = 176,
	HolyBlast = 177,
	RootLance = 178,
	LineGeyser = 179,
	WallSplash = 180,
	TriSpark = 181,
	ThunderStorm = 182,
	SandTwister = 183,
	IcicleLine = 184,
	ThreeCommet = 185,
	CommetRain = 186,
	BlastCanon = 187,
	ChargeCanon = 188,
	RangeThunder = 189,
	Railbolt = 190,
	ShokeiLaser = 191,
	BubbleShower = 192,
	WaterBalloon = 193,
	IciclePierce = 194,
	DoubleIcicleThrow = 195,
	IceAge = 196,
	RaidCutter = 197,
	WindEdge = 198,
	FlareTwister = 199,
	TrisRing = 200,
	Unique_BirdDragon_FireBreath = 201,
	Unique_BlackMetalDragon_FirePunch = 202,
	Unique_DarkScorpion_Pierce = 203,
	Unique_GhostBeast_Tossin = 204,
	Unique_JetDragon_JumpBeam = 205,
	Unique_ThunderBird_ThunderStorm = 206,
	Unique_Yeti_SnowBall = 207,
	Unique_NaughtyCat_CatPress = 208,
	Unique_IceDeer_IceHorn = 209,
	Unique_KingBahamut_AirCrash = 210,
	Unique_Manticore_InfernoStrike = 211,
	Unique_SoldierBee_NeedleLance = 212,
	Unique_ThunderDog_InazumaShorai = 213,
	Unique_BlackCentaur_TwoSpearRushes = 214,
	Unique_BlackGriffon_TackleLaser = 215,
	Unique_SakuraSaurus_SideTackle = 216,
	Unique_ThunderDragonMan_ThunderSwordAttack = 217,
	Unique_RedArmorBird_TriplePeck = 218,
	Unique_CaptainPenguin_BodySlide = 219,
	Unique_CaptainPenguin_Black_BodySlide_Electric = 220,
	Unique_Ronin_Iai = 221,
	Unique_GrassRabbitMan_GrassRoundKick = 222,
	Unique_SaintCentaur_OneSpearRushes = 223,
	Unique_Umihebi_WindingTackle = 224,
	Unique_WeaselDragon_FlyingTackle = 225,
	Unique_WhiteTiger_IceScratch = 226,
	Unique_IceCrocodile_SpitAttack = 227,
	Unique_BirdDragon_Ice_IceBreath = 228,
	Unique_FireKirin_Dark_DarkTossin = 229,
	Unique_VolcanicMonster_Ice_IceAttack = 230,
	Unique_LeafMomonga_SomerSault = 231,
	Unique_Yeti_Grass_GrassBall = 232,
	Unique_GrassPanda_Electric_ElectricPunch = 233,
	Unique_NightLady_WarpBeam = 234,
	Unique_NightLady_WarpBeam_Straight = 235,
	Unique_NightLady_FlameNightmare = 236,
	Unique_MoonQueen_MoonBeam = 237,
	Unique_MoonQueen_MoonBlade = 238,
	Unique_KingBahamut_ArmSmash = 239,
	Unique_WingGolem_RoundCutter = 240,
	Unique_ScorpionMan_Uppercut = 241,
	Unique_FeatherOstrich_Tossin = 242,
	Unique_DarkAlien_JumpScractch = 243,
	Unique_SifuDog_Counter = 244,
	Unique_ThunderDragonMan_NumerousSwordAttack = 245,
	Unique_ElecPanda_GatlingAttack = 246,
	Unique_LilyQueen_LilyHealing = 247,
	Unique_LilyQueen_LilyHealing_Boss = 248,
	Unique_LilyQueen_WindBarrier = 249,
	Unique_Horus_PerfectStorm = 250,
	Unique_BlackGriffon_TackleLaser2 = 251,
	Unique_MoonQueen_IceMoonBlade = 252,
	Unique_DarkMechaDragon_SetFunnel = 253,
	Unique_DarkMechaDragon_ConvergentBeam = 254,
	Unique_DarkMechaDragon_FunnelLaser = 255,
	Unique_DarkMechaDragon_BeamSlash = 256,
	Unique_DarkMechaDragon_WarpComet = 257,
	Unique_Umihebi_Fire_FireWindingTackle = 258,
	Unique_PurpleSpider_SpiderRaid = 259,
	Unique_MysteryMask_LifeSteal = 260,
	Unique_GrimGirl_BrutalMachete = 261,
	Unique_SnowTigerBeastman_TrampleSlash = 262,
	Unique_SnowTigerBeastman_SnowImpact = 263,
	Unique_WhiteShieldDragon_ShieldTackle = 264,
	Unique_NightBlueHorse_DeathStep = 265,
	Unique_BlueThunderHorse_FlashDash = 266,
	Unique_WhiteDeer_HolyPillar = 267,
	Unique_GoldenHorse_StoneDash = 268,
	Unique_WhiteTiger_Ground_IronScratch = 269,
	Unique_FengyunDeeper_Electric_ThunderTempest = 270,
	Unique_Werewolf_Ice_SnowScratch = 271,
	Unique_Horus_Water_AquaStorm = 272,
	Unique_AmaterasuWolf_Dark_DarkCharge = 273,
	Unique_OctopursGirl_InkJet = 274,
	Unique_StuffedShark_HiddenWeapon = 275,
	Unique_Plesiosaur_LongBreath = 276,
	Unique_TropicalOstrich_DashKick = 277,
	Unique_GhostAnglerfish_SweepBait = 278,
	Unique_GhostAnglerfish_Fire_SweepBait_Fire = 279,
	Unique_PoseidonOrca_TorrentLaser = 280,
	Unique_VolcanoDragon_VolcanicLaser = 281,
	Unique_VolcanoDragon_MagmaSpit = 282,
	Unique_Sekhmet_RollingScratch = 283,
	Unique_Sekhmet_SomersaultScratch = 284,
	Unique_LegendDeer_WarpPillarBurst = 285,
	Unique_LegendDeer_BarrierRelease_Normal = 286,
	Unique_LegendDeer_BarrierRelease_Grass = 287,
	Unique_LegendDeer_BarrierRelease_Water = 288,
	Unique_LegendDeer_RadiantPurge = 289,
	Unique_LegendDeer_RadiantWingRush = 290,
	Unique_LegendDeer_RadiantPurge_Otomo = 291,
	PredatorBeam = 292,
	PredatorWave = 293,
	PredatorLockon = 294,
	RockBeat = 295,
	IceWall = 296,
	WindBurst = 297,
	Unique_SamuraiDog_Bite = 298,
	Unique_SamuraiDog_BiteV2 = 299,
	Unique_NightBlueHorse_Neutral_Tossin = 300,
	Unique_NightBlueHorse_Neutral_AirStep = 301,
	Unique_Kirin_Ice_IceTackle = 302,
	Unique_ThunderDog_Ice_KoriShorai = 303,
	Unique_ScorpionMan_Erectric_UpperThunder = 304,
	Unique_ThunderDog_Ice_Bite = 305,
	Unique_ThunderDog_Ice_BiteV2 = 306,
	Unique_BluePlatypus_Toboggan_Fire = 307,
	Unique_NightBlueHorse_Tossin = 308,
	Unique_BlueThunderHorse_Tossin = 309,
	Unique_MonochromeQueen_BalletJump = 310,
	Unique_CuteMole_DiggingAttack = 311,
	Unique_SamuraiDog_DashSlash = 312,
	Unique_GrassGolem_ArmCannon = 313,
	Unique_GrassGolem_RocketPunch = 314,
	Unique_SnakeGirl_SnakeShot = 315,
	Unique_MummyPal_MummyAttack = 316,
	Unique_ClownRabbit_TrickShow = 317,
	Unique_CubeTurtle_CubePress = 318,
	Unique_SumoDog_SumoStomp = 319,
	Unique_ElecSnail_ShellCharge = 320,
	Unique_LotusDragon_LotusBloom = 321,
	Unique_DomeArmorDragon_ExplosiveMissile = 322,
	Unique_GhostDragon_TailSlash = 323,
	Unique_GhostDragon_PhosphorousBeam = 324,
	Unique_GrassMinotaur_BullRush = 325,
	Unique_GrassMinotaur_Ice_BullRush = 326,
	Unique_PandaGirl_RapidKick = 327,
	Unique_LanternButler_LanternFlame = 328,
	Unique_RockBeast_RockHorn = 329,
	Unique_RockBeast_Ice_IceHorn = 330,
	Unique_ElecPomeranian_Bite = 331,
	Unique_ElecPomeranian_BiteV2 = 332,
	Unique_BlueSkyDragon_Tossin = 333,
	Unique_BlueSkyDragon_SweepBreath = 334,
	Unique_BlueSkyDragon_DrainStorm = 335,
	Unique_RedFlowerBird_JumpKick = 336,
	Unique_WhiteDeer_Dark_DarkPillar = 337,
	Unique_GrassGolem_Dark_DarkArmCannon = 338,
	Unique_WingGolem_Fire_FlameCutter = 339,
	Unique_ThunderBird_Ice_SnowStrom = 340,
	Unique_CubeTurtle_Neutral_HolyPress = 341,
	Unique_VolcanoDragon_Ice_IcicleSpit = 342,
	Unique_VolcanoDragon_Ice_IceLaser = 343,
	Unique_GrassMinotaur_BullRush_Lower = 344,
	Unique_GrassMinotaur_Ice_BullRush_Lower = 345,
	Unique_Mothman_GiantSpore = 346,
	Unique_Mothman_SporeScatter = 347,
	Unique_FlowerPrince_PoisonGasDance = 348,
	Unique_FlowerPrince_PoisonGasTackle = 349,
	Unique_WorldTreeDragon_PaldiumShot = 350,
	Unique_WorldTreeDragon_PaldiumCannon = 351,
	Unique_WorldTreeDragon_PaldiumExplosion = 352,
	Unique_WorldTreeDragon_HaloBeam = 353,
	Unique_WorldTreeDragon_BigBang = 354,
	Unique_WorldTreeDragon_Supernova = 355,
	Unique_WorldTreeDragon_PaldiumRain = 356,
	Unique_WorldTreeDragon_HaloCutter = 357,
	Unique_WorldTreeDragon_LaserGliding = 358,
	Unique_LilyQueen_GYM_Act = 359,
	Unique_ThunderDragonMan_GYM_Act = 360,
	Unique_MoonQueen_GYM_Act = 361,
	Unique_MoonQueen_GYM_Hard_Act = 362,
	Unique_BlueSkyDragon_GYM_Act = 363,
	BlueThunderHorse_PartnerSkill = 364,
	Unique_Ronin_Iai_PartnerSkill = 365,
	PoseidonOrca_PartnerSkill_SpearBullet = 366,
	PoseidonOrca_PartnerSkill = 367,
	GrassGolem_PartnerSkill = 368,
	GrassGolem_Dark_PartnerSkill = 369,
	WorldTreeDragon_PartnerSkill = 370,
	Human_Rolling = 371,
	Weapon_Use = 372,
	Unique_Yakushima_SummonServant = 373,
	Unique_Yakushima_EyeTossin = 374,
	Unique_Yakushima_MouthTossin = 375,
	Unique_YakushimaMonster001_SlimePress_Normal = 376,
	Unique_YakushimaMonster001_SlimePress_Leaf = 377,
	Unique_YakushimaMonster001_SlimePress_Water = 378,
	Unique_YakushimaMonster001_SlimePress_Fire = 379,
	Unique_YakushimaMonster001_SlimePress_Dark = 380,
	Unique_YakushimaMonster001_SlimePress_Rainbow = 381,
	Unique_YakushimaBoss001_Small_DemonEyeCharge = 382,
	Unique_YakushimaMonster002_SwordCharge = 383,
	Unique_YakushimaMonster003_BatCharge = 384,
	Unique_YakushimaBoss001_Green_PhantasmalBolt = 385,
	Unique_YakushimaBoss001_Green_PhantasmalEye = 386,
	Unique_YakushimaBoss001_Green_PhantasmalSphere = 387,
	Unique_YakushimaBoss001_Green_PhantasmalDeathray = 388,
	Unique_YakushimaBoss002_PhantasmalBolt = 389,
	Unique_YakushimaBoss002_PhantasmalEye = 390,
	Unique_YakushimaBoss002_PhantasmalSphere = 391,
	Unique_YakushimaBoss002_PhantasmalDeathray = 392,
	Unique_YakushimaBoss001_Green_2_PhantasmalBolt = 393,
	Unique_YakushimaBoss001_Green_2_PhantasmalEye = 394,
	Unique_YakushimaBoss001_Green_2_PhantasmalSphere = 395,
	Unique_YakushimaBoss001_Green_2_PhantasmalDeathray = 396,
	Unique_YakushimaBoss002_2_PhantasmalBolt = 397,
	Unique_YakushimaBoss002_2_PhantasmalEye = 398,
	Unique_YakushimaBoss002_2_PhantasmalSphere = 399,
	Unique_YakushimaBoss002_2_PhantasmalDeathray = 400,
	Unique_TowerBoss_Otomo_MeleeCombo = 401,
	Unique_WorldTreeDragon_ElementBarrier = 402,
	Unique_ForestBoss_Otomo_MeleeCombo = 403,
	Unique_SakurajimaBoss_Otomo_MeleeCombo = 404,
	Unique_VikingBoss_Otomo_MeleeCombo = 405,
	Unique_SorajimaBoss_Otomo_MeleeCombo = 406,
	MAX = 407,
}

export function wazaIdFromStr(value: string): [WazaID | null, string] {
	if (!value.startsWith("EPalWazaID::")) {
		return [null, value];
	}

	const idPart = value.split("::").pop()!;

	if (idPart in WazaID) {
		const waza = WazaID[idPart as keyof typeof WazaID];
		if (typeof waza === "number") {
			return [waza, `EPalWazaID::${WazaID[waza]}`];
		}
	}

	const numericId = parseInt(idPart, 10);
	if (!isNaN(numericId) && numericId in WazaID) {
		return [numericId as WazaID, `EPalWazaID::${WazaID[numericId]}`];
	}

	return [null, value];
}

export function wazaIdToStr(waza: WazaID): string {
	return `EPalWazaID::${WazaID[waza]}`;
}

export const suitabilityImageMap = {
	EmitFlame: 'kindling',
	Watering: 'watering',
	Seeding: 'planting',
	GenerateElectricity: 'generating',
	Handcraft: 'handiwork',
	Collection: 'gathering',
	Deforest: 'deforesting',
	Mining: 'mining',
	OilExtraction: 'extracting',
	ProductMedicine: 'production',
	Cool: 'cooling',
	Transport: 'transporting',
	MonsterFarm: 'farming'
};

export function getWorkSuitabilityFormattedName(suitability: WorkSuitability): string {
	return (
		suitabilityImageMap[suitability].charAt(0).toUpperCase() +
		suitabilityImageMap[suitability].slice(1)
	);
}