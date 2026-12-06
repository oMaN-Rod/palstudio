<script lang="ts">
	// Multi-select for passive skills, built on the same Combobox + PassiveSkillOption the pal
	// editor uses, so the option rows look identical everywhere. Used for the target's required
	// passives and for the passives of a pool entry.
	import Icon from '$lib/components/ui/icons/Icon.svelte';
	import { Combobox } from '$components/ui';
	import { PassiveSkillOption } from '$components/pal';
	import { passiveSkillsData } from '$lib/data/passiveSkills.svelte';
	import type { SelectOption } from '$types';
	import { palSkillName } from '$lib/utils/breedingHelpers';
	import * as m from '$i18n/messages';

	let {
		value = [],
		onchange,
		max = 4,
		exclude = [],
		/** Hides the picker once `max` is reached instead of disabling it. */
		hideWhenFull = false
	}: {
		value?: string[];
		onchange?: (next: string[]) => void;
		max?: number;
		exclude?: string[];
		hideWhenFull?: boolean;
	} = $props();

	// The combobox keeps its own selection; clearing it after a pick re-opens on an empty search.
	let pick = $state<string | number | undefined>(undefined);

	const taken = $derived(new Set(value));
	const blocked = $derived(new Set(exclude));
	const full = $derived(value.length >= max);

	const options = $derived.by<SelectOption[]>(() => {
		// Best passives first, like the editor's skill list.
		return Object.values(passiveSkillsData.passiveSkills ?? {})
			.filter((skill) => !taken.has(skill.id) && !blocked.has(skill.id))
			.sort(
				(a, b) =>
					b.details.rank - a.details.rank || a.localized_name.localeCompare(b.localized_name)
			)
			.map((skill) => ({ value: skill.id, label: skill.localized_name }));
	});

	function add(id: string | number) {
		const skill = String(id);
		if (!skill || full || value.includes(skill)) return;
		onchange?.([...value, skill]);
	}

	function remove(skill: string) {
		onchange?.(value.filter((v) => v !== skill));
	}
</script>

<div class="space-y-1.5">
	{#if value.length}
		<div class="flex flex-wrap gap-1">
			{#each value as skill (skill)}
				<span class="chip chip-success px-1.5 py-0 text-[10px]">
					{palSkillName(skill)}
					<button
						type="button"
						class="hover:text-error-300 ml-0.5 align-middle"
						onclick={() => remove(skill)}
						aria-label={m.breeding_remove_passive({ name: palSkillName(skill) })}
						title={m.breeding_remove()}
					>
						<Icon icon="tabler:x" size={9} class="inline" />
					</button>
				</span>
			{/each}
		</div>
	{/if}

	{#if !(full && hideWhenFull)}
		<div class="flex items-center gap-1.5">
			<div class="min-w-0 flex-1">
				<Combobox
					label=""
					{options}
					placeholder={full ? m.breeding_passive_slots_full() : m.breeding_add_passive()}
					disabled={full}
					value={pick}
					onChange={(id) => {
						add(id);
						pick = undefined;
					}}
				>
					{#snippet selectOption(option)}
						<PassiveSkillOption {option} />
					{/snippet}
				</Combobox>
			</div>
			<span class="text-surface-400 shrink-0 font-mono text-[10px] tabular-nums">
				{value.length}/{max}
			</span>
		</div>
	{/if}
</div>
