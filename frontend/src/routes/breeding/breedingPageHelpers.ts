// Pure helpers and shared types moved verbatim from `+page.svelte`'s script.
// Nothing here touches component state: callers pass the values they read.
import { send } from '$lib/utils/websocketUtils';
import { MessageType, type Pal, type Player } from '$types';
import type { PoolEntry } from '$lib/breeding/settings';
import type { StepEstimate } from '$lib/breeding/dendrogram/types';
import type { Chain, IvValues, PalInput, SolveStats } from '$lib/breeding/types';
import { palSkillName } from '$lib/utils/breedingHelpers';

export type Mode = 'direct' | 'selection' | 'save';
export type DirectSub = 'forward' | 'reverse' | 'parents';
export type ChainViewMode = 'list' | 'graph';
export type GraphLayout = 'all-in-one' | 'per-gen';

export type { PoolEntry } from '$lib/breeding/settings';


export interface NodeDetail {
	id: string;
	tribe: string;
	display: string;
	gender?: string | null;
	passives: string[];
	sourceType?: string;
	isBred: boolean;
	isTarget?: boolean;
	stepIndex?: number;
	estimate?: StepEstimate;
}

export interface ChainResults {
	chains: Chain[];
	elapsedMs: number | null;
	warnings: string[];
	stats?: SolveStats | null;
}

export function passiveName(asset: string): string {
	return palSkillName(asset);
}

export function tabPill(active: boolean): string {
	return active
		? 'bg-primary-500/15 text-primary-300 border-primary-500/40 border'
		: 'text-surface-300 hover:bg-surface-800 border border-transparent';
}

/** `+page.svelte`'s `saveOwnedPals`, with `appState.players` passed in. */
export function saveOwnedPals(
	players: Record<string, Player>,
	ownerUid: string | null
): PalInput[] {
	const playerMap = players ?? {};
	const owned = ownerUid
		? playerMap[ownerUid]
			? [playerMap[ownerUid]]
			: []
		: Object.values(playerMap);
	const pals: Pal[] = [];
	for (const player of owned) {
		if (player?.pals) {
			pals.push(...Object.values(player.pals));
		}
	}
	return pals.map((p) => ({
		character_id: p.character_id,
		gender: p.gender,
		passive_skills: p.passive_skills,
		origin: 'owned' as const,
		instance_id: p.instance_id,
		nickname: p.nickname,
		level: p.level,
		owner_uid: p.owner_uid,
		// The solver only reads IVs when the request asks for some, so send them
		// unconditionally and let it decide.
		ivs: { hp: p.talent_hp, attack: p.talent_shot, defense: p.talent_defense } satisfies IvValues
	}));
}

/** `+page.svelte`'s `selectionPals`, with the pool passed in. */
export function selectionPals(selectedPool: PoolEntry[]): PalInput[] {
	return selectedPool.map((p) => ({
		character_id: p.tribe,
		gender: p.gender,
		passive_skills: p.passives,
		origin: 'selected' as const,
		ivs: p.ivs ?? undefined
	}));
}

/**
 * `+page.svelte`'s `ensurePlayerLoaded`, with `appState.players` passed in.
 * Reads the same map object the page holds, so the poll below sees updates.
 */
export async function ensurePlayerLoaded(
	players: Record<string, Player>,
	uid: string | null
): Promise<boolean> {
	if (!uid) {
		return Object.values(players ?? {}).some((p) => p?.pals);
	}
	if (players?.[uid]?.pals) return true;
	// `sendAndWait` can't be used here: its queue resolves only when a
	// message of the REQUEST's own type arrives, but the backend answers
	// under GET_PLAYER_DETAILS_RESPONSE — so the await would never resolve
	// and Save Mode would hang. Fire the request and poll for the pals.
	send(MessageType.REQUEST_PLAYER_DETAILS, { player_id: uid, origin: 'breeding' });
	const deadline = Date.now() + 20_000;
	while (Date.now() < deadline) {
		if (players?.[uid]?.pals) return true;
		await new Promise((r) => setTimeout(r, 120));
	}
	return false;
}
