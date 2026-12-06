<script lang="ts">
	import { queryParam } from '$lib/utils/urlState.svelte';
	import Icon from '$lib/components/ui/icons/Icon.svelte';
	import { Seo } from '$lib/components/seo';
	import { onMount, type Snippet } from 'svelte';
	import { BottomSheet } from '$components/ui/sheet';
	import type { SheetSnap } from '$components/ui/sheet/sheetSnap';
	import { layout } from '$utils/layout.svelte';
	import * as m from '$i18n/messages';
	import { getAppState } from '$states/appState.svelte';
	import { isWebBuild } from '$lib/utils/platform';
	import { breedingApi } from '$lib/breeding/api';
	import { passiveSkillsData } from '$lib/data/passiveSkills.svelte';
	import Spinner from '$lib/components/ui/spinner/Spinner.svelte';
	import ChainCard from '$lib/components/breeding/ChainCard.svelte';
	import GraphView from '$lib/components/breeding/GraphView.svelte';
	import BreedingSidePanel from '$lib/components/breeding/BreedingSidePanel.svelte';
	import type { TreeNode } from '$lib/breeding/dendrogram/types';
	import type { LayoutMode } from '$lib/breeding/dendrogram/layouts';
	import { directToTreeNode, chainToTree } from '$lib/breeding/dendrogram/treeBuilder';
	import type {
		BreedablePal,
		ChainResponse,
		ChainRequest,
		DirectChildResponse,
		DirectParentsResponse,
		DirectPartnersResponse,
		PlayerSummaryT
	} from '$lib/breeding/types';
	import type { PlayerSummary } from '$types';

	import BreedingDirectView from './components/BreedingDirectView.svelte';
	import BreedingChainControls from './components/BreedingChainControls.svelte';
	import {
		ensurePlayerLoaded,
		passiveName,
		saveOwnedPals,
		selectionPals,
		tabPill,
		type ChainResults,
		type ChainViewMode,
		type DirectSub,
		type GraphLayout,
		type Mode,
		type NodeDetail
	} from './breedingPageHelpers';

	const appState = getAppState();

	// The mode lives in the URL (?mode=selection), so it survives a reload and can
	// be linked; a mode this visitor cannot use falls back to 'direct' (below).
	const modeParam = queryParam<Mode>('mode', ['direct', 'selection', 'save'], 'direct');
	// The save tab is hidden from a public-shell visitor with no save (see `tabs`).
	const mode = $derived<Mode>(
		modeParam.current === 'save' && isWebBuild && !appState.saveFile ? 'direct' : modeParam.current
	);
	let directSub = $state<DirectSub>('forward');

	let pals = $state<BreedablePal[]>([]);
	let palMap = $state<Map<string, BreedablePal>>(new Map());
	let palsLoading = $state(true);

	let parentA = $state<string | null>(null);
	let parentB = $state<string | null>(null);
	let directTarget = $state<string | null>(null);
	let directResult = $state<DirectChildResponse | null>(null);
	let partnersResult = $state<DirectPartnersResponse | null>(null);
	let parentsResult = $state<DirectParentsResponse | null>(null);

	let chainTarget = $state<string | null>(null);
	let chainGender = $state<string | null>(null);
	let chainGens = $state(4);
	let chainMaxResults = $state(5);

	let selectedPool = $state<{ tribe: string; gender: string | null }[]>([]);

	let ownerUid = $state<string | null>(null);
	let includeWild = $state(false);

	const players = $derived.by<PlayerSummaryT[]>(() => {
		const summaries = Object.values(appState.playerSummaries ?? {}) as PlayerSummary[];
		return summaries.map((p) => ({
			uid: p.uid,
			name: p.nickname,
			pal_count: p.pal_count,
			guild_name: appState.guildSummaries?.[p.guild_id ?? '']?.name
		}));
	});

	let chainResults = $state<Record<'selection' | 'save', ChainResults>>({
		selection: { chains: [], elapsedMs: null, warnings: [] },
		save: { chains: [], elapsedMs: null, warnings: [] }
	});
	const chainModeKey = $derived(mode === 'save' ? ('save' as const) : ('selection' as const));
	const chains = $derived(chainResults[chainModeKey].chains);
	const chainElapsedMs = $derived(chainResults[chainModeKey].elapsedMs);
	const chainWarnings = $derived(chainResults[chainModeKey].warnings);
	let computing = $state(false);
	let directLoading = $state(false);
	let error = $state<string | null>(null);

	let chainViewMode = $state<ChainViewMode>('list');
	let activeChainIndex = $state(0);
	let selectedTreeNode = $state<TreeNode | null>(null);

	const selectedNodeDetail = $derived.by<NodeDetail | null>(() => {
		const n = selectedTreeNode;
		if (!n) return null;
		return {
			id: n.id,
			tribe: n.tribe,
			display: n.display,
			gender: n.gender,
			passives: n.passives,
			sourceType: n.sourceType,
			isBred: n.isBred,
			isTarget: n.isTarget,
			stepIndex: n.stepIndex
		};
	});

	let graphLayout = $state<GraphLayout>('all-in-one');
	let currentGen = $state(1);
	let sidePanelCollapsed = $state(false);
	let controlsOpen = $state(false);
	let controlsSnap = $state<SheetSnap>('half');
	let graphViewMode = $state<LayoutMode>('dendrogram');

	const chainTrees = $derived<TreeNode[]>(
		chains.map((c) => {
			const depth = graphLayout === 'per-gen' ? currentGen : undefined;
			return chainToTree(c, palMap, depth);
		})
	);
	const maxDepth = $derived(chains.length > 0 ? Math.max(...chains.map((c) => c.generations)) : 1);

	// Unique combos the game gates on parent gender return more than one row;
	// render every row the backend sent rather than just the headline one.
	const directForwardResults = $derived(
		directResult?.results ?? (directResult?.result ? [directResult.result] : [])
	);

	const directTrees = $derived.by<TreeNode[]>(() => {
		if (directSub === 'forward' && directForwardResults.length) {
			return directForwardResults.map((r) => directToTreeNode(r, palMap));
		}
		if (directSub === 'reverse' && partnersResult?.partners.length) {
			return partnersResult.partners.map((p) => directToTreeNode(p, palMap));
		}
		if (directSub === 'parents' && parentsResult?.parents.length) {
			return parentsResult.parents.map((p) => directToTreeNode(p, palMap));
		}
		return [];
	});

	$effect(() => {
		void chains.length;
		activeChainIndex = 0;
		selectedTreeNode = null;
	});

	onMount(async () => {
		try {
			const res = await breedingApi.breedingPals();
			pals = res.pals;
			palMap = new Map(res.pals.map((p) => [p.tribe, p]));
			void passiveSkillsData.getByKey;
			await passiveSkillsData.reset().catch(() => {});
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			palsLoading = false;
		}
	});

	async function runDirect() {
		directLoading = true;
		error = null;
		directResult = null;
		partnersResult = null;
		parentsResult = null;
		try {
			if (directSub === 'forward' && parentA && parentB) {
				directResult = await breedingApi.breedingDirectChild({
					parent_a: parentA,
					parent_b: parentB
				});
			} else if (directSub === 'reverse' && parentA && directTarget) {
				partnersResult = await breedingApi.breedingDirectPartners({
					parent_a: parentA,
					target_child: directTarget
				});
			} else if (directSub === 'parents' && directTarget) {
				parentsResult = await breedingApi.breedingDirectParents({ target_child: directTarget });
			}
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			directLoading = false;
		}
	}

	async function runChain() {
		if (!chainTarget) return;
		computing = true;
		error = null;
		chainResults[chainModeKey] = { chains: [], elapsedMs: null, warnings: [] };
		try {
			if (mode === 'save') {
				const loaded = await ensurePlayerLoaded(appState.players, ownerUid);
				if (!loaded) {
					error = ownerUid ? m.breeding_loading_player_failed() : m.breeding_no_loaded_players();
					computing = false;
					return;
				}
			}
			const req: ChainRequest = {
				target_pal: chainTarget,
				required_passives: [],
				target_gender: chainGender,
				max_generations: chainGens,
				max_results: chainMaxResults,
				include_wild: mode === 'save' ? includeWild : false,
				pals: mode === 'save' ? saveOwnedPals(appState.players, ownerUid) : selectionPals(selectedPool)
			};
			const res: ChainResponse = await breedingApi.breedingChain(req);
			chainResults[chainModeKey] = {
				chains: res.chains,
				elapsedMs: res.elapsed_ms,
				warnings: res.warnings
			};
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			computing = false;
		}
	}

	function clearSaveResults() {
		chainResults.save = { chains: [], elapsedMs: null, warnings: [] };
	}

	function addToPool(tribe: string) {
		if (!selectedPool.some((p) => p.tribe === tribe)) {
			selectedPool = [...selectedPool, { tribe, gender: null }];
		}
	}
	function removeFromPool(tribe: string) {
		selectedPool = selectedPool.filter((p) => p.tribe !== tribe);
	}
	function setPoolGender(tribe: string, gender: string | null) {
		selectedPool = selectedPool.map((p) => (p.tribe === tribe ? { ...p, gender } : p));
	}

	function switchMode(next: Mode) {
		modeParam.current = next;
		error = null;
		activeChainIndex = 0;
		selectedTreeNode = null;
	}

	$effect(() => {
		void directSub;
		directResult = null;
		partnersResult = null;
		parentsResult = null;
	});

	const canRunDirect = $derived(
		directSub === 'forward'
			? !!(parentA && parentB)
			: directSub === 'reverse'
				? !!(parentA && directTarget)
				: !!directTarget
	);
	const canRunChain = $derived(
		!!chainTarget &&
			(mode === 'save' || selectedPool.length > 0) &&
			(mode !== 'save' || !!appState.saveFile)
	);

	const ownedPalCount = $derived.by<number>(() => {
		if (mode !== 'save') return 0;
		const playerMap = appState.players ?? {};
		const players = ownerUid
			? playerMap[ownerUid]
				? [playerMap[ownerUid]]
				: []
			: Object.values(playerMap);
		return players.reduce((sum, p) => sum + Object.keys(p?.pals ?? {}).length, 0);
	});

	const allTabs: { id: Mode; icon: string; label: () => string }[] = [
		{ id: 'direct', icon: 'tabler:transfer', label: () => m.breeding_tabs_direct() },
		{ id: 'selection', icon: 'tabler:list-check', label: () => m.breeding_tabs_selection() },
		{ id: 'save', icon: 'tabler:database', label: () => m.breeding_tabs_save() }
	];

	// `mode` starts on 'direct', so hiding the save tab for a public-shell
	// visitor (no loaded save) can never strand them on a hidden tab.
	const tabs = $derived(
		isWebBuild && !appState.saveFile ? allTabs.filter((tab) => tab.id !== 'save') : allTabs
	);
</script>

<Seo
	pathname="/breeding"
	title={m.breeding_meta_title()}
	description={m.breeding_meta_description()}
/>

<div
	class="animate-fade-in space-y-5 p-5 {chainViewMode === 'graph'
		? 'flex h-full min-h-0 max-w-full flex-col'
		: 'mx-auto max-w-5xl'}"
>
	<div class="flex flex-wrap items-center justify-between gap-3">
		<div class="flex items-center gap-2">
			<Icon icon="tabler:git-merge" size={20} class="text-primary-400" />
			<h1 class="heading-gradient text-xl font-bold">{m.breeding_title()}</h1>
		</div>
		{#if chainElapsedMs !== null}
			<span class="text-surface-400 font-mono text-xs">{chainElapsedMs}ms</span>
		{/if}
	</div>

	<div class="flex items-center gap-1.5">
		{#each tabs as tab (tab.id)}
			<button
				class="tap-target flex items-center gap-1.5 rounded-sm px-3.5 py-2 text-sm font-medium transition-all {tabPill(
					mode === tab.id
				)}"
				onclick={() => switchMode(tab.id)}
			>
				<Icon icon={tab.icon} size={15} />
				{tab.label()}
			</button>
		{/each}
		<div
			class="bg-surface-950/50 border-surface-700/40 ml-auto flex gap-1 rounded-sm border p-0.5"
			role="group"
			aria-label="View mode"
		>
			<button
				class="tap-target flex items-center gap-1 rounded-sm px-2.5 py-1 text-xs font-medium transition-all {tabPill(
					chainViewMode === 'list'
				)}"
				onclick={() => (chainViewMode = 'list')}
			>
				<Icon icon="tabler:list" size={12} />
				{m.breeding_view_list()}
			</button>
			<button
				class="tap-target flex items-center gap-1 rounded-sm px-2.5 py-1 text-xs font-medium transition-all {tabPill(
					chainViewMode === 'graph'
				)}"
				onclick={() => (chainViewMode = 'graph')}
			>
				<Icon icon="tabler:git-merge" size={12} />
				{m.breeding_view_graph()}
			</button>
		</div>
	</div>

	<div class={chainViewMode === 'graph' ? 'flex min-h-0 flex-1 flex-col' : ''}>
		{#if palsLoading}
			<div class="flex justify-center py-12"><Spinner size="size-6" /></div>
		{:else if mode === 'direct' && chainViewMode === 'list'}
			<BreedingDirectView
				{pals}
				bind:directSub
				bind:parentA
				bind:parentB
				bind:directTarget
				{canRunDirect}
				{directLoading}
				onRunDirect={runDirect}
				{error}
				{directResult}
				{partnersResult}
				{parentsResult}
				{directForwardResults}
				{palMap}
			/>
		{:else if mode === 'direct' && chainViewMode === 'graph'}
			{#if error && !directTrees.length}
				<div
					class="bg-error-500/10 border-error-500/30 text-error-300 flex items-center gap-1.5 rounded-md border px-3 py-2 text-xs"
				>
					<Icon icon="tabler:alert-triangle" size={13} class="shrink-0" /><span>{error}</span>
				</div>
			{/if}
			{#snippet directPanel(inSheet: boolean)}
				<BreedingSidePanel
					mode="direct"
					chains={[]}
					{pals}
					activeChainIndex={0}
					{directSub}
					ondirectSubChange={(s) => (directSub = s as DirectSub)}
					{parentA}
					onparentAChange={(t) => (parentA = t)}
					{parentB}
					onparentBChange={(t) => (parentB = t)}
					{directTarget}
					ondirectTargetChange={(t) => (directTarget = t)}
					{canRunDirect}
					{directLoading}
					oncomputeDirect={() => {
						controlsOpen = false;
						runDirect();
					}}
					chainTarget={null}
					chainGender={null}
					{chainGens}
					{chainMaxResults}
					selectedPool={[]}
					players={[]}
					ownerUid={null}
					includeWild={false}
					saveLoaded={false}
					computing={false}
					canRunChain={false}
					{error}
					{palMap}
					{passiveName}
					selectedNode={selectedNodeDetail}
					showHeader={!inSheet}
					collapsed={!inSheet && sidePanelCollapsed}
					oncollapsedChange={(v) => (sidePanelCollapsed = v)}
				/>
			{/snippet}
			<div class="flex min-h-0 flex-1 gap-4">
				<div
					class="border-surface-700/30 bg-surface-950/20 relative min-h-0 min-w-0 flex-1 overflow-hidden rounded-md border"
				>
					{#if directTrees.length}
						<GraphView
							trees={directTrees}
							{palMap}
							{passiveName}
							activeIndex={activeChainIndex}
							onactiveIndexChange={(idx) => (activeChainIndex = idx)}
							graphLayout={'all-in-one'}
							maxDepth={1}
							bind:viewMode={graphViewMode}
							onselect={(node) => (selectedTreeNode = node)}
						/>
					{:else}
						<div
							class="text-surface-400 flex h-full flex-1 items-center justify-center text-xs italic"
						>
							{m.breeding_select_parents_hint()}
						</div>
					{/if}
					{#if layout.phone}
						{@render controlsButton()}
					{/if}
				</div>
				{#if !layout.phone}
					{@render sidePanelColumn(directPanel, 'w-64')}
				{/if}
			</div>
			{#if layout.phone}
				<BottomSheet
					open={controlsOpen}
					bind:snap={controlsSnap}
					snaps={['half', 'tall']}
					title={m.breeding_controls()}
					onClose={() => (controlsOpen = false)}
				>
					{@render directPanel(true)}
				</BottomSheet>
			{/if}
		{:else if chainViewMode === 'list'}
			<div class="space-y-4">
				{#if mode === 'save' && !appState.saveFile}
					<div class="text-surface-400 flex flex-col items-center justify-center gap-2 py-12">
						<Icon icon="tabler:database" size={32} />
						<span class="text-sm font-medium">{m.breeding_save_required()}</span>
						<p class="text-xs">{m.breeding_save_required_hint()}</p>
					</div>
				{:else}
					<BreedingChainControls
						{pals}
						{mode}
						{palMap}
						bind:chainTarget
						bind:chainGender
						bind:chainGens
						bind:chainMaxResults
						{selectedPool}
						{players}
						{ownerUid}
						bind:includeWild
						{ownedPalCount}
						{canRunChain}
						{computing}
						onRunChain={runChain}
						onAddToPool={addToPool}
						onRemoveFromPool={removeFromPool}
						onSetPoolGender={setPoolGender}
						onOwnerUidChange={(uid) => {
							ownerUid = uid;
							clearSaveResults();
						}}
					/>

					{#if error}<div
							class="bg-error-500/10 border-error-500/30 text-error-300 flex items-center gap-1.5 rounded-md border px-3 py-2 text-xs"
						>
							<Icon icon="tabler:alert-triangle" size={13} class="shrink-0" /><span>{error}</span>
						</div>{/if}
					{#each chainWarnings as w, i (i)}
						<p class="text-warning-400 flex items-center gap-1 text-xs">
							<Icon icon="tabler:alert-triangle" size={13} />{w}
						</p>
					{/each}

					{#if computing && !chains.length}
						<div class="text-surface-400 flex items-center justify-center gap-2 py-12">
							<Spinner size="size-5" />
							<span class="text-sm">{m.breeding_computing()}</span>
						</div>
					{:else if chains.length}
						<div class="space-y-3">
							<h3 class="text-surface-400 text-xs font-semibold tracking-wider uppercase">
								{m.breeding_chains()} ({chains.length})
							</h3>
							{#each chains as chain, i (i)}
								<ChainCard {chain} {palMap} {passiveName} />
							{/each}
						</div>
					{:else if !computing && chainElapsedMs !== null}
						<div class="text-surface-400 flex flex-col items-center justify-center gap-2 py-12">
							<Icon icon="tabler:search-off" size={28} />
							<span class="text-sm">{m.breeding_no_chains()}</span>
						</div>
					{/if}
				{/if}
			</div>
		{:else if mode === 'save' && !appState.saveFile}
			<div class="text-surface-400 flex flex-col items-center justify-center gap-2 py-12">
				<Icon icon="tabler:database" size={32} />
				<span class="text-sm font-medium">{m.breeding_save_required()}</span>
				<p class="text-xs">{m.breeding_save_required_hint()}</p>
			</div>
		{:else}
			{#if error}<div
					class="bg-error-500/10 border-error-500/30 text-error-300 flex items-center gap-1.5 rounded-md border px-3 py-2 text-xs"
				>
					<Icon icon="tabler:alert-triangle" size={13} class="shrink-0" /><span>{error}</span>
				</div>{/if}
			{#each chainWarnings as w, i (i)}
				<p class="text-warning-400 flex items-center gap-1 text-xs">
					<Icon icon="tabler:alert-triangle" size={13} />{w}
				</p>
			{/each}

			{#snippet chainPanel(inSheet: boolean)}
				<BreedingSidePanel
					mode={mode === 'save' ? 'save' : 'selection'}
					{pals}
					showHeader={!inSheet}
					collapsed={!inSheet && sidePanelCollapsed}
					oncollapsedChange={(v) => (sidePanelCollapsed = v)}
					{chains}
					{activeChainIndex}
					onactiveChainIndexChange={(idx) => (activeChainIndex = idx)}
					{chainTarget}
					onchainTargetChange={(t) => (chainTarget = t)}
					{chainGender}
					onchainGenderChange={(g) => (chainGender = g)}
					{chainGens}
					onchainGensChange={(n) => (chainGens = n)}
					{chainMaxResults}
					onchainMaxResultsChange={(n) => (chainMaxResults = n)}
					{selectedPool}
					onaddToPool={(t) => addToPool(t)}
					onremoveFromPool={(t) => removeFromPool(t)}
					onsetPoolGender={(t, g) => setPoolGender(t, g)}
					{players}
					{ownerUid}
					onownerUidChange={(uid) => {
						ownerUid = uid;
						clearSaveResults();
					}}
					{includeWild}
					onincludeWildChange={(val) => (includeWild = val)}
					saveLoaded={!!appState.saveFile}
					{computing}
					{canRunChain}
					oncompute={() => {
						controlsOpen = false;
						runChain();
					}}
					{error}
					{palMap}
					{passiveName}
					selectedNode={selectedNodeDetail}
				/>
			{/snippet}
			<div class="flex min-h-0 flex-1 gap-4">
				<div
					class="border-surface-700/30 bg-surface-950/20 relative min-h-0 min-w-0 flex-1 overflow-hidden rounded-md border"
				>
					<GraphView
						trees={chainTrees}
						{chains}
						{palMap}
						{passiveName}
						activeIndex={activeChainIndex}
						onactiveIndexChange={(idx) => (activeChainIndex = idx)}
						{graphLayout}
						ongraphLayoutChange={(v) => (graphLayout = v)}
						bind:viewMode={graphViewMode}
						{currentGen}
						oncurrentGenChange={(v) => (currentGen = v)}
						{maxDepth}
						onselect={(node) => (selectedTreeNode = node)}
					/>
					{#if layout.phone}
						{@render controlsButton()}
					{/if}
				</div>
				{#if !layout.phone}
					{@render sidePanelColumn(chainPanel, 'w-80')}
				{/if}
			</div>
			{#if layout.phone}
				<BottomSheet
					open={controlsOpen}
					bind:snap={controlsSnap}
					snaps={['half', 'tall']}
					title={m.breeding_controls()}
					onClose={() => (controlsOpen = false)}
				>
					{@render chainPanel(true)}
				</BottomSheet>
			{/if}
		{/if}
	</div>
</div>

{#snippet sidePanelColumn(panel: Snippet<[boolean]>, width: string)}
	<div class="{sidePanelCollapsed ? 'w-10' : width} shrink-0 transition-all duration-200">
		<div
			class="border-surface-700/20 bg-surface-900/90 h-full overflow-hidden rounded-md border shadow-xl backdrop-blur-sm"
		>
			{@render panel(false)}
		</div>
	</div>
{/snippet}

{#snippet controlsButton()}
	<button
		type="button"
		class="bg-primary-500 text-surface-950 absolute right-3 bottom-3 flex size-12 items-center justify-center rounded-full shadow-lg"
		aria-label={m.breeding_controls()}
		onclick={() => (controlsOpen = true)}
	>
		<Icon icon="tabler:adjustments" size={22} />
	</button>
{/snippet}
