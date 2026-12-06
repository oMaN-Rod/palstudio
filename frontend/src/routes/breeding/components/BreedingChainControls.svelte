<script lang="ts">
	import Icon from '$lib/components/ui/icons/Icon.svelte';
	import Spinner from '$lib/components/ui/spinner/Spinner.svelte';
	import OwnerSelect from '$lib/components/breeding/OwnerSelect.svelte';
	import ChainTargetFields from '$lib/components/breeding/ChainTargetFields.svelte';
	import PoolEditor from '$lib/components/breeding/PoolEditor.svelte';
	import * as m from '$i18n/messages';
	import type { BreedablePal, PlayerSummaryT } from '$lib/breeding/types';
	import type { ChainSettings, PoolEntry } from '$lib/breeding/settings';
	import type { Mode } from '../breedingPageHelpers';

	interface Props {
		pals: BreedablePal[];
		/** 'selection' renders the pool editor, 'save' the owner picker. */
		mode: Mode;
		palMap: Map<string, BreedablePal>;
		settings: ChainSettings;
		pool: PoolEntry[];
		players: PlayerSummaryT[];
		ownerUid: string | null;
		ownedPalCount: number;
		canRunChain: boolean;
		computing: boolean;
		onRunChain: () => void;
		onOwnerUidChange: (uid: string | null) => void;
	}

	let {
		pals,
		mode,
		palMap,
		settings = $bindable(),
		pool = $bindable([]),
		players,
		ownerUid,
		ownedPalCount,
		canRunChain,
		computing,
		onRunChain,
		onOwnerUidChange
	}: Props = $props();
</script>

<div class="card space-y-3">
	<ChainTargetFields {settings} {pals} />

	<div class="grid grid-cols-2 gap-3">
		<div>
			<span class="text-surface-400 mb-1 block text-xs font-semibold tracking-wider uppercase">
				{m.breeding_max_generations()}
			</span>
			<input
				type="number"
				min="1"
				max="6"
				bind:value={settings.generations}
				class="input text-xs"
			/>
		</div>
		<div>
			<span class="text-surface-400 mb-1 block text-xs font-semibold tracking-wider uppercase">
				{m.breeding_max_results()}
			</span>
			<input
				type="number"
				min="1"
				max="10"
				bind:value={settings.maxResults}
				class="input text-xs"
			/>
		</div>
	</div>

	{#if mode === 'selection'}
		<div>
			<span class="text-surface-400 mb-1 block text-xs font-semibold tracking-wider uppercase">
				{m.breeding_pool()} ({pool.length})
			</span>
			<PoolEditor bind:pool {pals} {palMap} />
		</div>
	{:else}
		<div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
			<OwnerSelect {players} {ownerUid} onownerUidChange={onOwnerUidChange} />
			<div class="space-y-1.5">
				<label class="text-surface-200 flex cursor-pointer items-center gap-2 text-xs">
					<input type="checkbox" bind:checked={settings.includeWild} class="accent-primary-500" />
					{m.breeding_include_wild()}
				</label>
				{#if settings.includeWild}
					<label class="flex items-center gap-2 text-xs">
						<span class="text-surface-400">{m.breeding_max_wild()}</span>
						<select
							class="input flex-1 text-xs"
							value={settings.maxWild === null ? 'any' : String(settings.maxWild)}
							onchange={(e) =>
								(settings.maxWild =
									e.currentTarget.value === 'any' ? null : Number(e.currentTarget.value))}
						>
							{#each [1, 2, 3, 4] as n (n)}
								<option value={String(n)}>{n}</option>
							{/each}
							<option value="any">{m.breeding_wild_unlimited()}</option>
						</select>
					</label>
				{/if}
				<p class="text-surface-400 text-xs">
					{ownedPalCount > 0
						? m.breeding_owned_count({ n: ownedPalCount })
						: m.breeding_no_pals_loaded()}
				</p>
			</div>
		</div>
	{/if}

	<button class="btn btn-primary text-sm" disabled={!canRunChain || computing} onclick={onRunChain}>
		{#if computing}<Spinner size="size-4" />{:else}<Icon icon="tabler:route" size={15} />{/if}
		{m.breeding_find_chains()}
	</button>
</div>
