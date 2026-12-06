<script lang="ts">
	// "~2h 15m · ~12 eggs · 19%" for a step or a whole chain. Every field is optional so the
	// same component serves bare rows and full headers.
	import Icon from '$lib/components/ui/icons/Icon.svelte';
	import * as m from '$i18n/messages';
	import { formatBreedingChance, formatBreedingDuration } from '$lib/utils/breedingHelpers';

	let {
		seconds,
		eggs,
		chance = null,
		size = 'md'
	}: {
		seconds?: number;
		eggs?: number;
		/** Per-egg odds (0..1). Left out for whole chains, where it would be misleadingly tiny. */
		chance?: number | null;
		size?: 'sm' | 'md';
	} = $props();
</script>

{#if seconds !== undefined || eggs !== undefined || chance !== null}
	<div
		class="text-surface-300 flex flex-wrap items-center gap-x-2 gap-y-0.5 tabular-nums {size ===
		'sm'
			? 'text-[10px]'
			: 'text-xs'}"
	>
		{#if seconds !== undefined}
			<span class="inline-flex items-center gap-0.5" title={m.breeding_estimated_time()}>
				<Icon icon="tabler:clock" size={11} />~{formatBreedingDuration(seconds)}
			</span>
		{/if}
		{#if eggs !== undefined}
			<span class="inline-flex items-center gap-0.5" title={m.breeding_expected_eggs()}>
				<Icon icon="tabler:egg" size={11} />~{m.breeding_eggs({ n: eggs })}
			</span>
		{/if}
		{#if chance !== null}
			<span class="inline-flex items-center gap-0.5" title={m.breeding_chance_per_egg()}>
				<Icon icon="tabler:chart-dots" size={11} />{formatBreedingChance(chance)}
			</span>
		{/if}
	</div>
{/if}
