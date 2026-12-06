<script lang="ts">
	import Icon from '$lib/components/ui/icons/Icon.svelte';
	import * as m from '$i18n/messages';
	import type { BreedablePal, Chain, PlayerSummaryT } from '$lib/breeding/types';
	import { defaultChainSettings, type ChainSettings, type PoolEntry } from '$lib/breeding/settings';
	import PalPicker from './PalPicker.svelte';
	import OwnerSelect from './OwnerSelect.svelte';
	import PoolEditor from './PoolEditor.svelte';
	import ChainTargetFields from './ChainTargetFields.svelte';
	import ChainEstimate from './ChainEstimate.svelte';
	import Spinner from '$lib/components/ui/spinner/Spinner.svelte';
	import { formatBreedingDuration } from '$lib/utils/breedingHelpers';

	/** `estimate` is present for bred nodes once the solver has priced the step. */
	interface NodeDetail {
		id: string;
		tribe: string;
		display: string;
		gender?: string | null;
		passives: string[];
		sourceType?: string;
		isBred: boolean;
		isTarget?: boolean;
		stepIndex?: number;
		estimate?: {
			chance?: number;
			expectedEggs?: number;
			seconds?: number;
			childGender?: string | null;
		};
	}

	let {
		collapsed = false,
		oncollapsedChange,
		showHeader = true,
		mode,
		directSub = 'forward',
		ondirectSubChange,
		parentA = null,
		onparentAChange,
		parentB = null,
		onparentBChange,
		directTarget = null,
		ondirectTargetChange,
		canRunDirect = false,
		directLoading = false,
		oncomputeDirect,
		chains,
		activeChainIndex,
		onactiveChainIndexChange,
		// Only read outside Direct Mode; Direct Mode never renders the chain controls.
		settings = $bindable(defaultChainSettings()),
		pool = $bindable([]),
		players,
		ownerUid,
		onownerUidChange,
		saveLoaded = false,
		computing = false,
		canRunChain = false,
		oncompute,
		error,
		palMap,
		passiveName = (asset: string) => asset,
		selectedNode,
		pals = []
	}: {
		collapsed?: boolean;
		oncollapsedChange?: (val: boolean) => void;
		showHeader?: boolean;
		mode: 'direct' | 'selection' | 'save';
		directSub?: string;
		ondirectSubChange?: (sub: string) => void;
		parentA?: string | null;
		onparentAChange?: (t: string) => void;
		parentB?: string | null;
		onparentBChange?: (t: string) => void;
		directTarget?: string | null;
		ondirectTargetChange?: (t: string) => void;
		canRunDirect?: boolean;
		directLoading?: boolean;
		oncomputeDirect?: () => void;
		chains: Chain[];
		activeChainIndex: number;
		onactiveChainIndexChange?: (idx: number) => void;
		settings?: ChainSettings;
		pool?: PoolEntry[];
		players: PlayerSummaryT[];
		ownerUid: string | null;
		onownerUidChange?: (uid: string | null) => void;
		saveLoaded?: boolean;
		computing?: boolean;
		canRunChain?: boolean;
		oncompute?: () => void;
		error: string | null;
		palMap: Map<string, BreedablePal>;
		passiveName?: (asset: string) => string;
		selectedNode: NodeDetail | null;
		pals?: BreedablePal[];
	} = $props();

	const label = 'text-surface-400 mb-1 block text-xs font-semibold tracking-wider uppercase';
	const section = 'border-surface-700/20 space-y-2.5 border-b px-3 py-3';
</script>

<div class="flex h-full flex-col overflow-y-auto">
	{#if showHeader}
		<div
			class="border-surface-700/20 flex shrink-0 items-center justify-between border-b px-3 py-1.5 {collapsed
				? 'hidden'
				: ''}"
		>
			<span class="text-surface-400 text-xs font-semibold tracking-wider uppercase"
				>{m.breeding_controls()}</span
			>
			<button
				class="btn btn-secondary text-surface-400 hover:text-surface-50 rounded-sm p-1 transition-colors"
				onclick={() => oncollapsedChange?.(!collapsed)}
				title={m.breeding_collapse_panel()}
			>
				<Icon icon="tabler:chevron-right" size={13} />
			</button>
		</div>
	{/if}

	{#if collapsed}
		<button
			class="text-surface-400 hover:text-surface-100 flex w-full flex-1 flex-col items-center justify-center gap-3 py-3 transition-colors"
			onclick={() => oncollapsedChange?.(!collapsed)}
			title={m.breeding_expand_panel()}
		>
			<Icon icon="tabler:chevron-left" size={14} />
			<span class="text-[10px] font-medium tracking-widest uppercase [writing-mode:vertical-rl]">
				{m.breeding_cfg()}
			</span>
		</button>
	{:else}
		{#if chains.length > 0}
			<div class="border-surface-700/20 border-b px-3 pt-3 pb-2">
				<span class="text-surface-400 mb-1.5 block text-xs font-semibold tracking-wider uppercase">
					{m.breeding_chains()} ({chains.length})
				</span>
				<!-- Cheapest first, so button 1 is the recommendation; the tooltip says how long. -->
				<div class="flex flex-wrap gap-1">
					{#each chains as chain, i (i)}
						<button
							class="rounded-sm px-2 py-1 text-xs font-medium transition-all {i === activeChainIndex
								? 'bg-primary-500/15 text-primary-300 border-primary-500/40 border'
								: 'text-surface-200 hover:bg-surface-800 border-surface-700/30 border'}"
							onclick={() => onactiveChainIndexChange?.(i)}
							title="{m.breeding_gen_title({
								name: palMap.get(chain.target)?.display_name ?? chain.target,
								n: chain.generations
							})}{chain.estimate_seconds !== undefined
								? ` · ~${formatBreedingDuration(chain.estimate_seconds)}`
								: ''}"
						>
							{i + 1}
						</button>
					{/each}
				</div>
			</div>
		{/if}

		{#if mode === 'direct'}
			<div class={section}>
				<span class="text-surface-400 block text-xs font-semibold tracking-wider uppercase">
					{m.breeding_direct()}
				</span>
				<div class="flex gap-1">
					{#each ['forward', 'reverse', 'parents'] as sub (sub)}
						<button
							class="rounded-sm px-2 py-1 text-xs font-medium transition-all {directSub === sub
								? 'bg-surface-800 text-surface-50 border-surface-600/60 border'
								: 'text-surface-400 hover:text-surface-200 border border-transparent'}"
							onclick={() => ondirectSubChange?.(sub)}
						>
							{sub === 'forward'
								? m.breeding_a_plus_b_child()
								: sub === 'reverse'
									? m.breeding_a_plus_target()
									: m.breeding_target_with_parents()}
						</button>
					{/each}
				</div>

				{#if directSub !== 'parents'}
					<div>
						<span class={label}>{m.breeding_parent_a()}</span>
						<PalPicker {pals} value={parentA} onselect={(t) => onparentAChange?.(t)} />
					</div>
				{/if}
				{#if directSub === 'forward'}
					<div>
						<span class={label}>{m.breeding_parent_b()}</span>
						<!-- Same species twice is a real pairing in-game, so Parent A stays selectable. -->
						<PalPicker {pals} value={parentB} onselect={(t) => onparentBChange?.(t)} />
					</div>
				{:else if directSub === 'reverse' || directSub === 'parents'}
					<div>
						<span class={label}>{m.breeding_target()}</span>
						<PalPicker {pals} value={directTarget} onselect={(t) => ondirectTargetChange?.(t)} />
					</div>
				{/if}

				<button
					class="btn btn-primary flex w-full items-center justify-center gap-1.5 text-xs"
					disabled={!canRunDirect || directLoading}
					onclick={oncomputeDirect}
				>
					{#if directLoading}<Spinner size="size-3.5" />{:else}<Icon
							icon="tabler:player-play"
							size={13}
						/>{/if}
					{m.breeding_compute()}
				</button>
				{#if error}<p class="text-error-400 text-xs">{error}</p>{/if}
			</div>
		{:else}
			<div class={section}>
				<span class="text-surface-400 block text-xs font-semibold tracking-wider uppercase">
					{m.breeding_configuration()}
				</span>
				<ChainTargetFields bind:settings {pals} />
				<div class="grid grid-cols-2 gap-2">
					<div>
						<span class={label}>{m.breeding_max_generations()}</span>
						<input
							type="number"
							min="1"
							max="6"
							class="input w-full text-xs"
							bind:value={settings.generations}
						/>
					</div>
					<div>
						<span class={label}>{m.breeding_max_results()}</span>
						<input
							type="number"
							min="1"
							max="10"
							class="input w-full text-xs"
							bind:value={settings.maxResults}
						/>
					</div>
				</div>
			</div>

			<div class={section}>
				{#if mode === 'selection'}
					<div>
						<span
							class="text-surface-400 mb-1.5 block text-xs font-semibold tracking-wider uppercase"
						>
							{m.breeding_pool()} ({pool.length})
						</span>
						<PoolEditor bind:pool {pals} {palMap} />
					</div>
				{:else if !saveLoaded}
					<div class="text-surface-400 py-2 text-center text-xs italic">
						{m.breeding_save_required_hint()}
					</div>
				{:else}
					<div class="space-y-2.5">
						<OwnerSelect {players} {ownerUid} onownerUidChange={(uid) => onownerUidChange?.(uid)} />
						<div class="space-y-1.5">
							<label class="text-surface-200 flex cursor-pointer items-center gap-2 text-xs">
								<input
									type="checkbox"
									bind:checked={settings.includeWild}
									class="accent-primary-500"
								/>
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
						</div>
					</div>
				{/if}

				<button
					class="btn btn-primary flex w-full items-center justify-center gap-1.5 text-xs"
					disabled={!canRunChain || computing}
					onclick={oncompute}
				>
					{#if computing}<Spinner size="size-3.5" />{:else}{m.breeding_find_chains()}{/if}
				</button>
				{#if error}<p class="text-error-400 text-xs">{error}</p>{/if}
			</div>

			{#if selectedNode}
				<div class={section}>
					<span class="text-surface-400 block text-xs font-semibold tracking-wider uppercase">
						{m.breeding_node_details()}
					</span>
					<div class="space-y-1.5">
						<p class="text-surface-50 text-xs font-medium">{selectedNode.display}</p>
						{#if selectedNode.estimate}
							<ChainEstimate
								seconds={selectedNode.estimate.seconds}
								eggs={selectedNode.estimate.expectedEggs}
								chance={selectedNode.estimate.chance ?? null}
							/>
						{/if}
						{#if selectedNode.passives.length}
							<div class="flex flex-wrap gap-1">
								{#each selectedNode.passives as p (p)}
									<span class="chip px-1.5 py-0 text-[10px]">{passiveName(p)}</span>
								{/each}
							</div>
						{/if}
					</div>
				</div>
			{/if}
		{/if}
	{/if}
</div>
