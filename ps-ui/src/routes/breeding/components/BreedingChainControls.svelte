<script lang="ts">
	import Icon from '$lib/components/ui/icons/Icon.svelte';
	import Spinner from '$lib/components/ui/spinner/Spinner.svelte';
	import PalPicker from '$lib/components/breeding/PalPicker.svelte';
	import OwnerSelect from '$lib/components/breeding/OwnerSelect.svelte';
	import * as m from '$i18n/messages';
	import type { BreedablePal, PlayerSummaryT } from '$lib/breeding/types';
	import type { Mode, PoolEntry } from '../breedingPageHelpers';

	interface Props {
		pals: BreedablePal[];
		/** 'selection' renders the pool editor, 'save' the owner picker. */
		mode: Mode;
		palMap: Map<string, BreedablePal>;
		chainTarget: string | null;
		chainGender: string | null;
		chainGens: number;
		chainMaxResults: number;
		selectedPool: PoolEntry[];
		players: PlayerSummaryT[];
		ownerUid: string | null;
		includeWild: boolean;
		ownedPalCount: number;
		canRunChain: boolean;
		computing: boolean;
		onRunChain: () => void;
		onAddToPool: (tribe: string) => void;
		onRemoveFromPool: (tribe: string) => void;
		onSetPoolGender: (tribe: string, gender: string | null) => void;
		onOwnerUidChange: (uid: string | null) => void;
	}

	let {
		pals,
		mode,
		palMap,
		chainTarget = $bindable(null),
		chainGender = $bindable(null),
		chainGens = $bindable(4),
		chainMaxResults = $bindable(5),
		selectedPool,
		players,
		ownerUid,
		includeWild = $bindable(false),
		ownedPalCount,
		canRunChain,
		computing,
		onRunChain,
		onAddToPool,
		onRemoveFromPool,
		onSetPoolGender,
		onOwnerUidChange
	}: Props = $props();
</script>

<div class="card space-y-3">
	<div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
		<div>
			<span
				class="text-surface-400 mb-1 block text-xs font-semibold tracking-wider uppercase"
			>
				{m.breeding_target()}
			</span>
			<PalPicker {pals} value={chainTarget} onselect={(t) => (chainTarget = t)} />
		</div>
		<div>
			<span
				class="text-surface-400 mb-1 block text-xs font-semibold tracking-wider uppercase"
			>
				{m.breeding_gender()}
			</span>
			<select bind:value={chainGender} class="input text-xs">
				<option value={null}>{m.breeding_any_gender()}</option>
				<option value="Male">{m.breeding_male()}</option>
				<option value="Female">{m.breeding_female()}</option>
			</select>
		</div>
	</div>

	<div class="grid grid-cols-2 gap-3">
		<div>
			<span
				class="text-surface-400 mb-1 block text-xs font-semibold tracking-wider uppercase"
			>
				{m.breeding_max_generations()}
			</span>
			<input type="number" min="1" max="6" bind:value={chainGens} class="input text-xs" />
		</div>
		<div>
			<span
				class="text-surface-400 mb-1 block text-xs font-semibold tracking-wider uppercase"
			>
				{m.breeding_max_results()}
			</span>
			<input
				type="number"
				min="1"
				max="10"
				bind:value={chainMaxResults}
				class="input text-xs"
			/>
		</div>
	</div>

	{#if mode === 'selection'}
		<div>
			<span
				class="text-surface-400 mb-1 block text-xs font-semibold tracking-wider uppercase"
			>
				{m.breeding_pool()} ({selectedPool.length})
			</span>
			<PalPicker
				{pals}
				placeholder={m.breeding_add_to_pool()}
				onselect={(t) => onAddToPool(t)}
				exclude={selectedPool.map((p) => p.tribe)}
			/>
			{#if selectedPool.length}
				<div class="mt-2 flex flex-wrap gap-1.5">
					{#each selectedPool as member (member.tribe)}
						<div
							class="bg-surface-950/50 border-surface-700/30 flex items-center gap-1 rounded-sm border px-1.5 py-0.5"
						>
							<button
								class="flex items-center gap-1 text-xs"
								onclick={() =>
									onSetPoolGender(
										member.tribe,
										member.gender === 'Male'
											? 'Female'
											: member.gender === 'Female'
												? null
												: 'Male'
									)}
								title={m.breeding_toggle_gender()}
							>
								{member.gender ?? m.breeding_any()}
							</button>
							<span class="text-surface-200 text-xs"
								>{palMap.get(member.tribe)?.display_name ?? member.tribe}</span
							>
							<button
								class="text-surface-400 hover:text-error-400 transition-colors"
								onclick={() => onRemoveFromPool(member.tribe)}
								title={m.breeding_remove()}
							>
								<Icon icon="tabler:x" size={10} />
							</button>
						</div>
					{/each}
				</div>
			{/if}
		</div>
	{:else}
		<div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
			<OwnerSelect
				{players}
				{ownerUid}
				onownerUidChange={onOwnerUidChange}
			/>
			<div class="flex flex-col gap-1">
				<label class="text-surface-200 flex cursor-pointer items-center gap-2 text-xs">
					<input type="checkbox" bind:checked={includeWild} class="accent-primary-500" />
					{m.breeding_include_wild()}
				</label>
				<p class="text-surface-400 text-xs">
					{ownedPalCount > 0
						? m.breeding_owned_count({ n: ownedPalCount })
						: m.breeding_no_pals_loaded()}
				</p>
			</div>
		</div>
	{/if}

	<button
		class="btn btn-primary text-sm"
		disabled={!canRunChain || computing}
		onclick={onRunChain}
	>
		{#if computing}<Spinner size="size-4" />{:else}<Icon
				icon="tabler:route"
				size={15}
			/>{/if}
		{m.breeding_find_chains()}
	</button>
</div>
