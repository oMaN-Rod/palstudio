<script lang="ts">
	// The graph view's frame: error strip, canvas, the side-panel column on desktop, and the
	// bottom sheet that holds the same panel on a phone. Direct Mode and the chain modes share
	// it; `panel` is the caller's snippet and renders once per surface.
	import type { Snippet } from 'svelte';
	import Icon from '$lib/components/ui/icons/Icon.svelte';
	import { BottomSheet } from '$components/ui/sheet';
	import type { SheetSnap } from '$components/ui/sheet/sheetSnap';
	import { layout } from '$utils/layout.svelte';
	import * as m from '$i18n/messages';
	import GraphView from '$lib/components/breeding/GraphView.svelte';
	import type { BreedablePal, Chain } from '$lib/breeding/types';
	import type { TreeNode } from '$lib/breeding/dendrogram/types';
	import type { LayoutMode } from '$lib/breeding/dendrogram/layouts';
	import type { GraphLayout as GraphLayoutMode } from '../breedingPageHelpers';

	let {
		trees,
		chains = [],
		palMap,
		passiveName = (asset: string) => asset,
		activeIndex = 0,
		onactiveIndexChange,
		graphLayout = 'all-in-one',
		ongraphLayoutChange,
		viewMode = $bindable('dendrogram'),
		currentGen = 1,
		oncurrentGenChange,
		maxDepth = 1,
		onselect,
		error = null,
		emptyHint,
		panel,
		panelWidth,
		sidePanelCollapsed = false,
		controlsOpen = $bindable(false),
		controlsSnap = $bindable('half')
	}: {
		trees: TreeNode[];
		chains?: Chain[];
		palMap: Map<string, BreedablePal>;
		passiveName?: (asset: string) => string;
		activeIndex?: number;
		onactiveIndexChange?: (idx: number) => void;
		graphLayout: GraphLayoutMode;
		ongraphLayoutChange?: (val: GraphLayoutMode) => void;
		viewMode?: LayoutMode;
		currentGen?: number;
		oncurrentGenChange?: (val: number) => void;
		maxDepth?: number;
		onselect?: (node: TreeNode | null) => void;
		error?: string | null;
		emptyHint: string;
		/** The side panel. `true` means it is inside the phone's bottom sheet. */
		panel: Snippet<[boolean]>;
		/** Tailwind width of the expanded panel column, e.g. `w-80`. */
		panelWidth: string;
		sidePanelCollapsed?: boolean;
		controlsOpen?: boolean;
		controlsSnap?: SheetSnap;
	} = $props();
</script>

{#if error && !trees.length}
	<div
		class="bg-error-500/10 border-error-500/30 text-error-300 flex items-center gap-1.5 rounded-md border px-3 py-2 text-xs"
	>
		<Icon icon="tabler:alert-triangle" size={13} class="shrink-0" /><span>{error}</span>
	</div>
{/if}

<div class="flex min-h-0 flex-1 gap-4">
	<div
		class="border-surface-700/30 bg-surface-950/20 relative min-h-0 min-w-0 flex-1 overflow-hidden rounded-md border"
	>
		{#if trees.length}
			<GraphView
				{trees}
				{chains}
				{palMap}
				{passiveName}
				{activeIndex}
				{onactiveIndexChange}
				{graphLayout}
				{ongraphLayoutChange}
				bind:viewMode
				{currentGen}
				{oncurrentGenChange}
				{maxDepth}
				{onselect}
			/>
		{:else}
			<div class="text-surface-400 flex h-full flex-1 items-center justify-center text-xs italic">
				{emptyHint}
			</div>
		{/if}
		{#if layout.phone}
			<button
				type="button"
				class="bg-primary-500 text-surface-950 absolute right-3 bottom-3 flex size-12 items-center justify-center rounded-full shadow-lg"
				aria-label={m.breeding_controls()}
				onclick={() => (controlsOpen = true)}
			>
				<Icon icon="tabler:adjustments" size={22} />
			</button>
		{/if}
	</div>
	{#if !layout.phone}
		<div class="{sidePanelCollapsed ? 'w-10' : panelWidth} shrink-0 transition-all duration-200">
			<div
				class="border-surface-700/20 bg-surface-900/90 h-full overflow-hidden rounded-md border shadow-xl backdrop-blur-sm"
			>
				{@render panel(false)}
			</div>
		</div>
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
		{@render panel(true)}
	</BottomSheet>
{/if}
