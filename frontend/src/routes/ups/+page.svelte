<script lang="ts">
	import { untrack } from 'svelte';

	import Icon from '$lib/components/ui/icons/Icon.svelte';
	import { Button, Nuke, Spinner, TooltipButton } from '$components/ui';
	import { ActionGroup, type ActionDescriptor } from '$components/ui/actions';
	import { PalContainerView } from '$components/pal/container';
	import DetailPresentation from '$components/layout/DetailPresentation.svelte';
	import { layout } from '$utils/layout.svelte';
	import type {
		PalContainerSelection,
		PalContainerServerPaging
	} from '$states/palContainer.svelte';
	import { getAppState, getUpsState } from '$states';
	import type { UPSPal, UPSSortBy, UPSSortOrder } from '$types';
	import * as m from '$i18n/messages';
	import { c } from '$lib/utils/commonTranslations';

	import UPSPalBadge from './components/UPSPalBadge.svelte';
	import UPSCollectionsPanel from './components/UPSCollectionsPanel.svelte';
	import UPSTagsPanel from './components/UPSTagsPanel.svelte';
	import UPSStatsPanel from './components/UPSStatsPanel.svelte';
	import UPSFilters from './components/UPSFilters.svelte';
	import { buildUpsActions } from './upsActions';
	import {
		deleteSelected,
		handleAddPal,
		handleAddPalToCollection,
		handleBulkAddToCollection,
		handleBulkEditTags,
		handleBulkExport,
		handleClonePal,
		handleDeletePal,
		handleEditPalTags,
		handleExportPal,
		handleImportFromSave,
		handleNukeUps,
		handleOpenPal
	} from './upsPageActions';
	import { formatDate, nicknameOf } from './upsPageHelpers';

	const upsState = getUpsState();
	const appState = getAppState();

	const openPanel = $derived(
		upsState.showCollectionsPanel
			? { title: m.collection({ count: 2 }) }
			: upsState.showTagsPanel
				? { title: c.tags }
				: upsState.showStatsPanel
					? { title: m.statistics() }
					: null
	);

	// The collections panel opens by default, which on a phone covers the grid.
	$effect(() => {
		if (!layout.phone) return;
		untrack(() => upsState.closePanels());
	});

	let searchInput = $state('');
	let searchTimeout: ReturnType<typeof setTimeout> | undefined = undefined;

	function handleSearchInput() {
		if (searchTimeout) {
			clearTimeout(searchTimeout);
		}
		searchTimeout = setTimeout(() => {
			upsState.updateSearch(searchInput);
			upsState.loadPals(true);
		}, 300);
	}

	// `pageSize` must be passed: the view's default of 30 would mismatch server pages.
	// Getters so every read reaches the current `pagination`.
	const serverPaging: PalContainerServerPaging = {
		get page() {
			return upsState.pagination.page;
		},
		get totalCount() {
			return upsState.pagination.totalCount;
		},
		get pageSize() {
			return upsState.pagination.limit;
		},
		onPageChange: (page: number) => {
			upsState.setPage(page);
			upsState.loadPals();
		}
	};

	// Owned by the state object: it spans pages the view has never been handed.
	const selection: PalContainerSelection<number> = {
		get ids() {
			return upsState.selectedPals;
		},
		onToggle: (id: number) => upsState.togglePalSelection(id)
	};

	const upsActions = $derived(
		buildUpsActions({
			selectionCount: upsState.selectedPals.size,
			pageCount: upsState.pals.length,
			totalCount: upsState.pagination.totalCount,
			filtered: hasActiveFilters(),
			selectAllOnPage: () => upsState.selectAllPals(),
			selectAllMatching: () => upsState.selectAllFilteredPals(),
			editTags: handleBulkEditTags,
			addToCollection: handleBulkAddToCollection,
			exportSelected: handleBulkExport,
			deleteSelected,
			clearSelection: () => upsState.clearSelection()
		})
	);

	function handleSort(sortBy: UPSSortBy) {
		const newOrder: UPSSortOrder =
			upsState.filters.sortBy === sortBy && upsState.filters.sortOrder === 'asc' ? 'desc' : 'asc';

		upsState.updateSort(sortBy, newOrder);
		upsState.loadPals(true);
	}

	function clearFilters() {
		searchInput = '';
		upsState.clearFilters();
		upsState.loadPals(true);
	}

	function handleElementTypeFilter(elementType: string) {
		const currentTypes = [...upsState.filters.elementTypes];
		if (currentTypes.includes(elementType)) {
			const newTypes = currentTypes.filter((t) => t !== elementType);
			upsState.updateElementTypesFilter(newTypes);
		} else {
			currentTypes.push(elementType);
			upsState.updateElementTypesFilter(currentTypes);
		}
		upsState.loadPals(true);
	}

	function handlePalTypeFilter(palType: string) {
		const currentTypes = [...upsState.filters.palTypes];
		if (currentTypes.includes(palType)) {
			const newTypes = currentTypes.filter((t) => t !== palType);
			upsState.updatePalTypesFilter(newTypes);
		} else {
			currentTypes.push(palType);
			upsState.updatePalTypesFilter(currentTypes);
		}
		upsState.loadPals(true);
	}

	function clearElementTypeFilters() {
		upsState.updateElementTypesFilter([]);
		upsState.loadPals(true);
	}

	function clearPalTypeFilters() {
		upsState.updatePalTypesFilter([]);
		upsState.loadPals(true);
	}

	// Helper functions for styling
	function tabPill(active: boolean): string {
		return active
			? 'bg-primary-500/15 text-primary-300 border-primary-500/40 border'
			: 'text-surface-300 hover:bg-surface-800 border border-transparent';
	}

	function hasActiveFilters(): boolean {
		return (
			!!upsState.filters.search ||
			!!upsState.filters.collectionId ||
			upsState.filters.tags.length > 0 ||
			upsState.filters.elementTypes.length > 0 ||
			upsState.filters.palTypes.length > 0
		);
	}

	// Mirrors `UPSPalBadge`'s context menu, which touch devices cannot open.
	function palActions(upsPal: UPSPal): ActionDescriptor[] {
		return [
			{
				id: 'ups-pal-clone',
				label: m.clone_selected_pal({ pal: c.pal }),
				icon: 'tabler:copy',
				run: () => handleClonePal(upsPal)
			},
			{
				id: 'ups-pal-export',
				label: m.export_pals({ pals: c.pal, count: 1 }),
				icon: 'tabler:upload',
				run: () => handleExportPal(upsPal)
			},
			{
				id: 'ups-pal-add-to-collection',
				label: m.add_to_collection(),
				icon: 'tabler:folder-plus',
				run: () => handleAddPalToCollection(upsPal)
			},
			{
				id: 'ups-pal-edit-tags',
				label: m.edit_entity({ entity: c.tags }),
				icon: 'tabler:tag',
				run: () => handleEditPalTags(upsPal)
			},
			{
				id: 'ups-pal-delete',
				label: m.delete_entity({ entity: c.pal }),
				icon: 'tabler:trash',
				run: () => handleDeletePal(upsPal),
				danger: true
			}
		];
	}

	$effect(() => {
		searchInput = upsState.filters.search;
	});
</script>

{#snippet filters()}
	<UPSFilters
		bind:searchInput
		filters={upsState.filters}
		activeFilters={hasActiveFilters()}
		onSearchInput={handleSearchInput}
		onElementFilter={handleElementTypeFilter}
		onPalTypeFilter={handlePalTypeFilter}
		onClearElementFilters={clearElementTypeFilters}
		onClearPalFilters={clearPalTypeFilters}
		onSort={handleSort}
		onClearFilters={clearFilters}
	/>
{/snippet}

{#snippet portrait(upsPal: UPSPal)}
	<div class="relative">
		<UPSPalBadge {upsPal} />

		{#if upsPal.tags && upsPal.tags.length > 0}
			<div
				class="bg-surface-950/80 text-surface-100 pointer-events-none absolute right-0 -bottom-1 rounded px-1 py-0.5 text-[10px] leading-none backdrop-blur-sm"
			>
				{upsPal.tags.length}<Icon icon="tabler:tag" size={10} class="ml-0.5 inline" />
			</div>
		{/if}

		{#if upsPal.transfer_count > 0 || upsPal.clone_count > 0}
			<div
				class="bg-surface-950/80 text-surface-100 pointer-events-none absolute -top-1 right-0 space-y-0.5 rounded px-1 py-0.5 text-right text-[10px] leading-none backdrop-blur-sm"
			>
				{#if upsPal.transfer_count > 0}
					<div title={m.transfer({ count: 2 })}>
						<Icon icon="tabler:upload" size={10} class="mr-0.5 inline" />{upsPal.transfer_count}
					</div>
				{/if}
				{#if upsPal.clone_count > 0}
					<div title={m.clones()}>
						<Icon icon="tabler:refresh" size={10} class="mr-0.5 inline" />{upsPal.clone_count}
					</div>
				{/if}
			</div>
		{/if}
	</div>
{/snippet}

{#snippet columns(upsPal: UPSPal)}
	<div class="flex min-w-0 flex-col gap-0.5">
		<div class="flex min-w-0 items-center gap-2">
			<span class="truncate text-sm font-bold">{nicknameOf(upsPal)}</span>
			{#if upsPal.nickname && upsPal.nickname !== upsPal.character_id}
				<span class="text-surface-400 truncate text-xs">({upsPal.character_id})</span>
			{/if}
			<span class="text-surface-300 shrink-0 text-xs">
				{m.level_abbr()}. {upsPal.level}
			</span>
		</div>

		{#if upsPal.tags && upsPal.tags.length > 0}
			<div class="flex flex-wrap gap-1">
				{#each upsPal.tags.slice(0, 3) as tag}
					<span
						class="bg-secondary-500/20 text-secondary-300 inline-flex items-center rounded px-2 py-0.5 text-xs font-medium"
					>
						{tag}
					</span>
				{/each}
				{#if upsPal.tags.length > 3}
					<span class="text-surface-400 text-xs"
						>{m.and_more_count({ count: upsPal.tags.length - 3 })}</span
					>
				{/if}
			</div>
		{/if}

		{#if upsPal.notes}
			<p class="text-surface-400 truncate text-xs">{upsPal.notes}</p>
		{/if}

		<span class="text-surface-500 truncate text-xs">
			{#if upsPal.source_save_file}
				{m.origin_label()}
				{upsPal.source_save_file} ·
			{/if}
			{m.added_label()}
			{formatDate(upsPal.created_at)}
		</span>
	</div>
{/snippet}

{#snippet detail(upsPal: UPSPal)}
	<dl class="grid grid-cols-2 gap-x-4 gap-y-1 text-sm">
		<dt class="text-surface-400">{m.nickname()}</dt>
		<dd class="truncate">{nicknameOf(upsPal)}</dd>
		<dt class="text-surface-400">{m.character()}</dt>
		<dd class="truncate">{upsPal.character_id}</dd>
		<dt class="text-surface-400">{m.level()}</dt>
		<dd>{upsPal.level}</dd>
		<dt class="text-surface-400">{m.transfer({ count: 2 })}</dt>
		<dd>{upsPal.transfer_count}</dd>
		<dt class="text-surface-400">{m.clones()}</dt>
		<dd>{upsPal.clone_count}</dd>
		{#if upsPal.source_save_file}
			<dt class="text-surface-400">{m.origin_label()}</dt>
			<dd class="truncate">{upsPal.source_save_file}</dd>
		{/if}
		<dt class="text-surface-400">{m.added_label()}</dt>
		<dd>{formatDate(upsPal.created_at)}</dd>
		{#if upsPal.updated_at !== upsPal.created_at}
			<dt class="text-surface-400">{m.modified_label()}</dt>
			<dd>{formatDate(upsPal.updated_at)}</dd>
		{/if}
		{#if upsPal.last_accessed_at}
			<dt class="text-surface-400">{m.last_accessed()}</dt>
			<dd>{formatDate(upsPal.last_accessed_at)}</dd>
		{/if}
		{#if upsPal.tags && upsPal.tags.length > 0}
			<dt class="text-surface-400">{c.tags}</dt>
			<dd>{upsPal.tags.join(', ')}</dd>
		{/if}
		{#if upsPal.notes}
			<dt class="text-surface-400">{m.note()}</dt>
			<dd>{upsPal.notes}</dd>
		{/if}
	</dl>
{/snippet}

<div class="animate-fade-in flex h-full flex-col">
	<div id="ups-header" class="flex flex-wrap items-center justify-between gap-3 px-4 pt-4">
		<div class="flex min-w-0 items-center gap-2">
			<Icon icon="tabler:database" size={20} class="text-primary-400" />
			<div class="min-w-0">
				<h1 class="heading-gradient text-xl font-bold">
					{m.universal_pal_storage({ pal: c.pal })}
				</h1>
				<p class="text-surface-400 text-sm">
					{upsState.pagination.totalCount}
					{m.pals_in_storage({ pals: m.pal({ count: upsState.pagination.totalCount }) })}
				</p>
			</div>
		</div>

		<div class="flex flex-wrap items-center gap-2">
			<TooltipButton
				onclick={handleAddPal}
				variant="secondary"
				size="icon"
				popupLabel={m.add_new_pal({ pal: c.pal })}
			>
				<Icon icon="tabler:plus" class="h-4 w-4" />
			</TooltipButton>

			{#if appState.saveFile}
				<TooltipButton
					onclick={handleImportFromSave}
					variant="primary"
					size="icon"
					popupLabel={m.import_from_save()}
				>
					<Icon icon="tabler:upload" class="h-4 w-4" />
				</TooltipButton>
			{/if}

			{#if upsState.pagination.totalCount > 0}
				<TooltipButton popupLabel={m.nuke_ups({ pals: c.pals })}>
					<button
						class="tap-target text-error-500 hover:bg-error-500/20 hover:text-error-400 h-8 w-8 rounded-md p-2 transition-colors"
						onclick={handleNukeUps}
						disabled={upsState.loading}
					>
						<Nuke size={16} />
					</button>
				</TooltipButton>
			{/if}

			{#if upsState.pagination.totalCount > 0 || appState.saveFile}
				<div class="bg-surface-700 h-6 w-px"></div>
			{/if}

			<div class="bg-surface-950/50 border-surface-700/40 flex gap-1 rounded-sm border p-0.5">
				<TooltipButton
					onclick={() => upsState.toggleCollectionsPanel()}
					class="rounded-sm p-2 transition-all {tabPill(upsState.showCollectionsPanel)}"
					popupLabel={m.toggle_entity({ entity: m.collection({ count: 2 }) })}
				>
					<Icon icon="tabler:folder" class="h-4 w-4" />
				</TooltipButton>

				<TooltipButton
					onclick={() => upsState.toggleTagsPanel()}
					class="rounded-sm p-2 transition-all {tabPill(upsState.showTagsPanel)}"
					popupLabel={m.toggle_entity({ entity: c.tags })}
				>
					<Icon icon="tabler:tag" class="h-4 w-4" />
				</TooltipButton>

				<TooltipButton
					onclick={() => upsState.toggleStatsPanel()}
					class="rounded-sm p-2 transition-all {tabPill(upsState.showStatsPanel)}"
					popupLabel={m.toggle_entity({ entity: m.statistics() })}
				>
					<Icon icon="tabler:chart-bar" class="h-4 w-4" />
				</TooltipButton>
			</div>
		</div>
	</div>

	<div class="flex flex-1 overflow-hidden">
		{#if openPanel}
			<DetailPresentation
				class="animate-slide-down flex w-full flex-col gap-2 p-4 sm:w-72 sm:flex-none md:w-80"
				title={openPanel.title}
				onClose={() => upsState.closePanels()}
			>
				<div id="ups-panels" class="flex flex-col gap-2">
					{#if upsState.showCollectionsPanel}
						<UPSCollectionsPanel />
					{/if}
					{#if upsState.showTagsPanel}
						<UPSTagsPanel />
					{/if}
					{#if upsState.showStatsPanel}
						<UPSStatsPanel />
					{/if}
				</div>
			</DetailPresentation>
		{/if}

		<div class="flex min-h-0 min-w-0 flex-1 flex-col p-2">
			{#if upsState.loading}
				<div class="flex h-full flex-col items-center justify-center gap-4">
					<Spinner size="size-16" />
					<p class="text-surface-400">
						{m.loading_entity({ entity: m.universal_pal_storage({ pal: c.pal }) })}
					</p>
				</div>
				<!-- A filter-emptied page keeps the container so its filter button stays reachable. -->
			{:else if upsState.pals.length === 0 && !hasActiveFilters()}
				<div class="flex h-64 flex-col items-center justify-center text-center">
					<Icon icon="tabler:user" class="text-surface-500 mb-4 h-16 w-16" />
					<h3 class="text-surface-300 mb-2 text-lg font-medium">
						{m.no_pals_in_storage({ pals: c.pals })}
					</h3>
					<p class="text-surface-400 mb-4 max-w-md">
						{m.create_pals_or_import({ pals: c.pals })}
					</p>
					<div class="flex flex-wrap justify-center gap-3">
						<Button variant="secondary" onclick={handleAddPal}>
							<Icon icon="tabler:plus" class="h-4 w-4" />
							{m.add_new_pal({ pal: c.pal })}
						</Button>
						{#if appState.saveFile}
							<Button variant="secondary" onclick={handleImportFromSave}>
								<Icon icon="tabler:upload" class="h-4 w-4" />
								{m.import_from_save()}
							</Button>
						{/if}
					</div>
				</div>
			{:else}
				<div class="flex min-h-0 gap-2">
					<!-- With a selection, the view's own toolbar carries these rows. -->
					{#if upsState.selectedPals.size === 0}
						<ActionGroup id="ups-actions" actions={upsActions} title={m.quick_actions()} />
					{/if}

					<div class="min-w-0 flex-1">
						<PalContainerView
							pals={upsState.pals}
							idOf={(upsPal) => upsPal.id}
							{nicknameOf}
							storageKey="ups"
							title={c.pals}
							actions={upsActions}
							{serverPaging}
							{selection}
							{filters}
							{portrait}
							{columns}
							{detail}
							{palActions}
							onOpenPal={handleOpenPal}
						/>
					</div>
				</div>
			{/if}
		</div>
	</div>
</div>
