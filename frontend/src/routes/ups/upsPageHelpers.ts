// Pure helpers moved verbatim from `+page.svelte`'s script: no state access.
import {
	EntryState,
	PalGender,
	type Pal,
	type PalData,
	type UPSPal,
	type WorkSuitability
} from '$types';

export function nicknameOf(upsPal: UPSPal): string {
	return upsPal.nickname || upsPal.character_id;
}

export function formatDate(dateString: string): string {
	return new Date(dateString).toLocaleString();
}

/** `+page.svelte`'s `handleOpenPal` conversion, verbatim. */
export function toEditorPal(upsPal: UPSPal): Pal {
	// Via `Partial<Pal>`: svelte-check rejects a bare `as Pal` on the spread.
	const pal = { ...(upsPal.pal_data as Partial<Pal>), id: upsPal.id } as Pal;
	if (!pal.character_key && upsPal.character_key) {
		pal.character_key = upsPal.character_key;
	}
	const palWithMetadata = {
		...pal,
		__ups_source: true,
		__ups_id: upsPal.id
	};
	return palWithMetadata;
}

/** `+page.svelte`'s `handleAddPal` pal construction, verbatim. */
export function buildNewUpsPal(
	selectedPal: string,
	nickname: string,
	palData: PalData
): Pal {
	let character_key = selectedPal.toLowerCase();
	if (character_key.startsWith('boss_')) {
		character_key = character_key.slice(5);
	} else if (character_key.startsWith('predator_')) {
		character_key = character_key.slice(9);
	} else if (character_key.endsWith('_avatar')) {
		character_key = character_key.slice(0, -7);
	}

	const newPal = {
		instance_id: '00000000-0000-0000-0000-000000000000',
		character_id: selectedPal,
		character_key: character_key,
		nickname: nickname || palData.localized_name,
		name: palData.localized_name,
		level: 1,
		exp: 0,
		rank: 1,
		rank_hp: 0,
		rank_attack: 0,
		rank_defense: 0,
		rank_craftspeed: 0,
		talent_hp: 50,
		talent_shot: 50,
		talent_defense: 50,
		hp: 100,
		max_hp: 100,
		sanity: 100,
		stomach: 100,
		is_lucky: false,
		is_boss: false,
		is_predator: false,
		is_awakened: false,
		is_imported: false,
		is_tower: false,
		is_sick: false,
		gender: PalGender.MALE,
		friendship_point: 0,
		storage_id: '00000000-0000-0000-0000-000000000000',
		storage_slot: 0,
		group_id: null,
		learned_skills: [],
		active_skills: [],
		passive_skills: [],
		work_suitability: {} as Record<WorkSuitability, number>,
		elements: palData.element_types || [],
		state: EntryState.MODIFIED,
		__ups_source: true,
		__ups_new: true
	};

	return newPal;
}
