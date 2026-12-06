export interface BreedablePal {
	tribe: string;
	display_name: string;
	icon: string | null;
	combi_rank: number | null;
	rarity: number | null;
	gender_prob: { male: number; female: number };
}

export interface BreedablePalsResponse {
	pals: BreedablePal[];
	total: number;
}

export interface DirectResultItem {
	parent_a: string;
	parent_b: string;
	child: string;
	child_display: string | null;
	child_icon: string | null;
	child_gender_prob: { male: number; female: number } | null;
	combo_type: 'formula' | 'unique';
	// Set only for combos the game gates on parent gender (DT_PalCombiUnique.ParentGenderA/B).
	parent_a_gender?: 'Male' | 'Female' | null;
	parent_b_gender?: 'Male' | 'Female' | null;
}

export interface DirectChildResponse {
	result: DirectResultItem | null;
	results?: DirectResultItem[];
}

export interface DirectPartnersResponse {
	partners: DirectResultItem[];
}

export interface DirectParentsResponse {
	parents: DirectResultItem[];
}

export interface BreedingStep {
	parent_a: string;
	parent_b: string;
	child: string;
	inherited_passives: string[];
	gender_feasible: boolean;
	// Lineage refs, one set per parent: *_step indexes Chain.steps, *_source indexes Chain.sources.
	parent_a_step?: number;
	parent_b_step?: number;
	parent_a_source?: number;
	parent_b_source?: number;
	// Estimates (absent on chains cached before the effort model landed).
	/** Gender each parent must have for this step; absent = the parent's own gender stands. */
	parent_a_gender?: 'Male' | 'Female' | null;
	parent_b_gender?: 'Male' | 'Female' | null;
	/** Gender this child has to be hatched as for the rest of the plan to work. */
	child_gender?: 'Male' | 'Female' | null;
	/** Per-egg odds of this step's wanted passives and IVs (0..1). Gender is folded into expected_eggs. */
	chance?: number;
	/** Eggs this step averages, gender included. */
	expected_eggs?: number;
	/** Expected seconds for this step alone (parents excluded). */
	seconds?: number;
}

export interface ChainSource {
	type: 'owned' | 'selected' | 'wild';
	pal: string;
	display: string;
	gender: string;
	passives: string[];
	instance_id?: string;
	nickname?: string;
	level?: number;
	owner_uid?: string;
	raw_character_id?: string;
	[key: string]: unknown;
}

export interface Chain {
	target: string;
	generations: number;
	steps: BreedingStep[];
	final_passives: string[];
	sources: ChainSource[];
	gender_feasible: boolean;
	matched_passives: string[];
	/** Eggs the whole chain averages. */
	expected_eggs?: number;
	/** Expected wall-clock seconds for the whole chain. Chains are ranked by this. */
	estimate_seconds?: number;
}

/** What the search did, for the "explored N pairs" line. */
export interface SolveStats {
	generations: number;
	frontier_peak: number;
	pairs_bred: number;
	results_found: number;
}

export interface ChainResponse {
	chains: Chain[];
	total: number;
	elapsed_ms: number;
	warnings: string[];
	stats?: SolveStats | null;
}

export interface SelectedPal {
	species: string;
	gender?: string | null;
	passives?: string[];
}

/** A pal's IVs as the save stores them (0–100). `attack` is the save's `talent_shot`. */
export interface IvValues {
	hp: number;
	attack: number;
	defense: number;
}

/** Minimum IVs the result must reach. Left-out stats are "don't care". */
export interface IvTarget {
	hp?: number | null;
	attack?: number | null;
	defense?: number | null;
}

// The backend's PlayerSummary uses `nickname`, not `name`, and has no `guild_name`;
// callers map nickname -> name and resolve guild_name separately.
export interface PlayerSummaryT {
	uid: string;
	name: string;
	pal_count: number;
	guild_name?: string;
}
export interface PalInput {
	character_id: string;
	gender?: string | null;
	passive_skills?: string[];
	origin: 'owned' | 'selected';
	instance_id?: string;
	nickname?: string;
	level?: number;
	owner_uid?: string;
	ivs?: IvValues;
}

export interface ChainRequest {
	target_pal: string;
	/** Passive skill ids the result must have. At most four. */
	required_passives?: string[];
	target_gender?: string | null;
	max_generations?: number;
	max_results?: number;
	pals?: PalInput[];
	include_wild?: boolean;
	/** Extra passives a bred pal may carry beyond the requested ones (default 1). */
	max_irrelevant_passives?: number;
	/** Minimum IVs the result must reach. */
	required_ivs?: IvTarget;
	/** How many caught pals a route may use: absent = 1, `null` = unlimited. */
	max_wild_pals?: number | null;
}

/** A bred child reports one of these per passive slot the game fills at random. */
export const RANDOM_PASSIVE = '(Random)';
