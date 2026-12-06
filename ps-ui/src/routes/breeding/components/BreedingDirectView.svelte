<script lang="ts">
	import Icon from '$lib/components/ui/icons/Icon.svelte';
	import Spinner from '$lib/components/ui/spinner/Spinner.svelte';
	import PalPicker from '$lib/components/breeding/PalPicker.svelte';
	import DirectResult from '$lib/components/breeding/DirectResult.svelte';
	import * as m from '$i18n/messages';
	import type {
		BreedablePal,
		DirectChildResponse,
		DirectParentsResponse,
		DirectPartnersResponse,
		DirectResultItem
	} from '$lib/breeding/types';
	import type { DirectSub } from '../breedingPageHelpers';

	interface Props {
		pals: BreedablePal[];
		directSub: DirectSub;
		parentA: string | null;
		parentB: string | null;
		directTarget: string | null;
		canRunDirect: boolean;
		directLoading: boolean;
		onRunDirect: () => void;
		error: string | null;
		directResult: DirectChildResponse | null;
		partnersResult: DirectPartnersResponse | null;
		parentsResult: DirectParentsResponse | null;
		/** `+page.svelte`'s `directForwardResults` derived. */
		directForwardResults: DirectResultItem[];
		palMap: Map<string, BreedablePal>;
	}

	let {
		pals,
		directSub = $bindable(),
		parentA = $bindable(null),
		parentB = $bindable(null),
		directTarget = $bindable(null),
		canRunDirect,
		directLoading,
		onRunDirect,
		error,
		directResult,
		partnersResult,
		parentsResult,
		directForwardResults,
		palMap
	}: Props = $props();
</script>

<div class="space-y-4">
	<div class="flex gap-1.5">
		{#each [{ id: 'forward', label: m.breeding_parent_a_b() }, { id: 'reverse', label: m.breeding_parent_a_target() }, { id: 'parents', label: m.breeding_target_only() }] as sub}
			<button
				class="rounded-sm px-3.5 py-1.5 text-xs font-medium transition-all {directSub ===
				sub.id
					? 'bg-surface-800 text-surface-50 border-surface-600/60 border'
					: 'text-surface-400 hover:text-surface-200 border border-transparent'}"
				onclick={() => (directSub = sub.id as DirectSub)}
			>
				{sub.label}
			</button>
		{/each}
	</div>

	<div class="card space-y-3">
		<div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
			{#if directSub !== 'parents'}
				<div>
					<span
						class="text-surface-400 mb-1 block text-xs font-semibold tracking-wider uppercase"
					>
						{m.breeding_parent_a()}
					</span>
					<PalPicker {pals} value={parentA} onselect={(t) => (parentA = t)} />
				</div>
			{/if}
			{#if directSub === 'forward'}
				<div>
					<span
						class="text-surface-400 mb-1 block text-xs font-semibold tracking-wider uppercase"
					>
						{m.breeding_parent_b()}
					</span>
					<PalPicker
						{pals}
						value={parentB}
						onselect={(t) => (parentB = t)}
						exclude={parentA ? [parentA] : []}
					/>
				</div>
			{:else if directSub === 'reverse' || directSub === 'parents'}
				<div>
					<span
						class="text-surface-400 mb-1 block text-xs font-semibold tracking-wider uppercase"
					>
						{m.breeding_target_child()}
					</span>
					<PalPicker {pals} value={directTarget} onselect={(t) => (directTarget = t)} />
				</div>
			{/if}
		</div>
		<button
			class="btn btn-primary text-sm"
			disabled={!canRunDirect || directLoading}
			onclick={onRunDirect}
		>
			{#if directLoading}<Spinner size="size-4" />{:else}<Icon
					icon="tabler:player-play"
					size={15}
				/>{/if}
			{m.breeding_compute()}
		</button>
	</div>

	{#if error}<div
			class="bg-error-500/10 border-error-500/30 text-error-300 flex items-center gap-1.5 rounded-md border px-3 py-2 text-xs"
		>
			<Icon icon="tabler:alert-triangle" size={13} class="shrink-0" /><span>{error}</span>
		</div>{/if}

	{#if directSub === 'forward' && directResult}
		<div class="space-y-2">
			<h3 class="text-surface-400 text-xs font-semibold tracking-wider uppercase">
				{m.breeding_result()}
			</h3>
			{#if directForwardResults.length}
				<div class="breed-list">
					{#each directForwardResults as row (`${row.child}-${row.parent_a_gender ?? ''}`)}
						<DirectResult result={row} {palMap} />
					{/each}
				</div>
			{:else}
				<div class="text-surface-400 flex flex-col items-center justify-center gap-2 py-8">
					<Icon icon="tabler:ban" size={24} />
					<span class="text-xs">{m.breeding_no_combo()}</span>
				</div>
			{/if}
		</div>
	{/if}

	{#if directSub === 'reverse' && partnersResult}
		<div class="space-y-2">
			<h3 class="text-surface-400 text-xs font-semibold tracking-wider uppercase">
				{m.breeding_partners()} ({partnersResult.partners.length})
			</h3>
			{#if partnersResult.partners.length}
				<div class="breed-list">
					{#each partnersResult.partners as p, i (i)}
						<DirectResult result={p} {palMap} />
					{/each}
				</div>
			{:else}
				<div class="text-surface-400 flex flex-col items-center justify-center gap-2 py-8">
					<Icon icon="tabler:ban" size={24} />
					<span class="text-xs">{m.breeding_no_combo()}</span>
				</div>
			{/if}
		</div>
	{/if}

	{#if directSub === 'parents' && parentsResult}
		<div class="space-y-2">
			<h3 class="text-surface-400 text-xs font-semibold tracking-wider uppercase">
				{m.breeding_partners()} ({parentsResult.parents.length})
			</h3>
			{#if parentsResult.parents.length}
				<div class="breed-list">
					{#each parentsResult.parents as p, i (i)}
						<DirectResult result={p} {palMap} />
					{/each}
				</div>
			{:else}
				<div class="text-surface-400 flex flex-col items-center justify-center gap-2 py-8">
					<Icon icon="tabler:ban" size={24} />
					<span class="text-xs">{m.breeding_no_combo()}</span>
				</div>
			{/if}
		</div>
	{/if}
</div>
