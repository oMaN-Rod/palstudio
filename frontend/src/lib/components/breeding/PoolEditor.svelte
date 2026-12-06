<script lang="ts">
	// Selection Mode's starting pool. The same species may be added more than once (a male
	// carrying Legend and a female carrying Runner are two different parents), and each entry
	// has its own gender and passives.
	import Icon from '$lib/components/ui/icons/Icon.svelte';
	import PalPicker from './PalPicker.svelte';
	import PalSlot from './PalSlot.svelte';
	import PassiveMultiPicker from './PassiveMultiPicker.svelte';
	import * as m from '$i18n/messages';
	import type { BreedablePal } from '$lib/breeding/types';
	import { newPoolEntry, type PoolEntry } from '$lib/breeding/settings';

	let {
		pool = $bindable([]),
		pals = [],
		palMap
	}: {
		pool?: PoolEntry[];
		pals?: BreedablePal[];
		palMap: Map<string, BreedablePal>;
	} = $props();

	// The entry whose passive editor is open; one at a time keeps the list compact.
	let editingId = $state<string | null>(null);

	function add(tribe: string) {
		pool = [...pool, newPoolEntry(tribe)];
	}

	function update(id: string, patch: Partial<PoolEntry>) {
		pool = pool.map((entry) => (entry.id === id ? { ...entry, ...patch } : entry));
	}
</script>

<div class="space-y-1.5">
	<PalPicker {pals} placeholder={m.breeding_add_to_pool()} onselect={(tribe) => add(tribe)} />
	{#if pool.length}
		<div class="flex flex-wrap gap-1.5">
			{#each pool as entry (entry.id)}
				<div
					class="bg-surface-950/50 border-surface-700/30 flex min-w-56 flex-1 flex-col gap-1 rounded-sm border px-1.5 py-1"
				>
					<div class="flex items-center gap-1">
						<PalSlot
							tribe={entry.tribe}
							display={palMap.get(entry.tribe)?.display_name}
							characterId={entry.tribe}
							size="sm"
						/>
						<select
							class="text-surface-400 cursor-pointer bg-transparent text-[10px] outline-none"
							value={entry.gender ?? ''}
							aria-label={m.breeding_gender()}
							onchange={(e) => update(entry.id, { gender: e.currentTarget.value || null })}
						>
							<option value="">{m.breeding_any()}</option>
							<option value="Male">{m.breeding_male_short()}</option>
							<option value="Female">{m.breeding_female_short()}</option>
						</select>
						<button
							type="button"
							class="chip ml-auto px-1.5 py-0 text-[10px] transition-colors {entry.passives.length
								? 'chip-success'
								: 'hover:border-primary-500/50'} {editingId === entry.id
								? 'ring-primary-400 ring-1'
								: ''}"
							onclick={() => (editingId = editingId === entry.id ? null : entry.id)}
							title={m.breeding_edit_passives()}
							aria-expanded={editingId === entry.id}
						>
							<Icon icon="tabler:sparkles" size={9} class="inline" />
							{entry.passives.length
								? m.breeding_passive_count({ n: entry.passives.length })
								: m.breeding_no_passives()}
						</button>
						<button
							type="button"
							class="text-surface-400 hover:text-error-400 transition-colors"
							onclick={() => {
								pool = pool.filter((p) => p.id !== entry.id);
								if (editingId === entry.id) editingId = null;
							}}
							title={m.breeding_remove()}
							aria-label={m.breeding_remove()}
						>
							<Icon icon="tabler:x" size={11} />
						</button>
					</div>
					{#if editingId === entry.id}
						<PassiveMultiPicker
							value={entry.passives}
							onchange={(next) => update(entry.id, { passives: next })}
						/>
					{/if}
				</div>
			{/each}
		</div>
	{:else}
		<p class="text-surface-400 text-[10px] italic">{m.breeding_pool_empty_hint()}</p>
	{/if}
</div>
