import type { IvTarget, IvValues } from './types';

/**
 * What the user asked for, in the shape the controls bind to. Kept apart from the wire types
 * because the UI holds blanks ("any gender", empty IV fields) that the request translates.
 */
export interface ChainSettings {
	target: string | null;
	gender: string | null;
	generations: number;
	maxResults: number;
	/** Passive skill ids the result must have. At most four. */
	requiredPassives: string[];
	ivs: IvTarget;
	/** Extra passives a bred pal may carry beyond the requested ones. */
	maxUnwanted: number;
	includeWild: boolean;
	/** How many caught pals a route may use; `null` is unlimited. */
	maxWild: number | null;
}

export function defaultChainSettings(): ChainSettings {
	return {
		target: null,
		gender: null,
		generations: 4,
		maxResults: 5,
		requiredPassives: [],
		ivs: {},
		maxUnwanted: 1,
		includeWild: false,
		maxWild: 1
	};
}

/**
 * One entry in Selection Mode's pool. `id` is what the list is keyed by, so the
 * same species can appear twice (a male with Legend and a female with Runner).
 */
export interface PoolEntry {
	id: string;
	tribe: string;
	gender: string | null;
	passives: string[];
	ivs?: IvValues | null;
}

let poolSeq = 0;

export function newPoolEntry(tribe: string, patch: Partial<PoolEntry> = {}): PoolEntry {
	poolSeq += 1;
	return { id: `${tribe}#${poolSeq}`, tribe, gender: null, passives: [], ...patch };
}
