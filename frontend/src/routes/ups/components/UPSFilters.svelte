<script lang="ts">
	import { Accordion } from '@skeletonlabs/skeleton-svelte';

	import Icon from '$lib/components/ui/icons/Icon.svelte';
	import { Input, Tooltip, TooltipButton } from '$components/ui';
	import { elementsData } from '$lib/data/elements.svelte';
	import { ASSET_DATA_PATH } from '$lib/constants';
	import { assetLoader } from '$utils';
	import { staticIcons } from '$types/icons';
	import type { UPSFilters, UPSSortBy } from '$types';
	import * as m from '$i18n/messages';
	import { c } from '$lib/utils/commonTranslations';
	import { cn } from '$theme';

	interface Props {
		/** Two-way bound with the page, which owns the debounced search. */
		searchInput: string;
		/** Live `upsState.filters` reference, so reads here stay reactive. */
		filters: UPSFilters;
		activeFilters: boolean;
		onSearchInput: () => void;
		onElementFilter: (elementType: string) => void;
		onPalTypeFilter: (palType: string) => void;
		onClearElementFilters: () => void;
		onClearPalFilters: () => void;
		onSort: (sortBy: UPSSortBy) => void;
		onClearFilters: () => void;
	}

	let {
		searchInput = $bindable(''),
		filters,
		activeFilters,
		onSearchInput,
		onElementFilter,
		onPalTypeFilter,
		onClearElementFilters,
		onClearPalFilters,
		onSort,
		onClearFilters
	}: Props = $props();

	const elementTypes = $derived(Object.keys(elementsData.elements));
	const elementIcons = $derived.by(() => {
		let elementIcons: Record<string, string> = {};
		for (const element of elementTypes) {
			const elementData = elementsData.elements[element];
			if (elementData) {
				elementIcons[element] = assetLoader.loadImage(
					`${ASSET_DATA_PATH}/img/${elementData.icon}.webp`
				) as string;
			}
		}
		return elementIcons;
	});

	function getSortIcon(sortBy: UPSSortBy) {
		if (filters.sortBy !== sortBy) {
			return 'tabler:arrows-sort';
		}
		return filters.sortOrder === 'asc'
			? 'tabler:sort-ascending-numbers'
			: 'tabler:sort-descending-numbers';
	}

	function getElementButtonClass(element: string) {
		return cn('btn', filters.elementTypes.includes(element) ? 'bg-secondary-500/25' : '');
	}

	function getPalTypeButtonClass(palType: string) {
		return cn('btn', filters.palTypes.includes(palType) ? 'bg-secondary-500/25' : '');
	}
</script>

<!-- The page's own search box: UPS searches on the server, so no `matches` predicate. -->
<div id="ups-filters" class="flex flex-col gap-4">
	<Input
		bind:value={searchInput}
		oninput={onSearchInput}
		placeholder={m.search_entity({ entity: c.pals })}
	/>

	<Accordion base="w-full" collapsible>
		<Accordion.Item
			value="filters"
			base="rounded-sm bg-surface-900"
			controlHover="hover:bg-secondary-500/25"
		>
			{#snippet control()}
				<div class="flex items-center gap-2">
					<Icon icon="tabler:filter" class="h-4 w-4" />
					<span class="font-bold">{m.filter_and_sort()}</span>
					{#if activeFilters}
						<span class="bg-secondary-500/25 text-secondary-300 rounded-full px-2 py-0.5 text-xs"
							>{m.active()}</span
						>
					{/if}
				</div>
			{/snippet}
			{#snippet panel()}
				<div class="flex flex-col gap-4">
					<div class="space-y-4">
						<legend class="font-bold">{m.element_and_type()}</legend>
						<div class="space-y-3">
							<div>
								<div class="mb-1 flex items-center justify-between">
									<span class="text-surface-400 text-xs font-medium">
										{m.element_types()}
									</span>
									{#if filters.elementTypes.length > 0}
										<button
											class="text-primary-400 hover:text-primary-300 text-xs"
											onclick={onClearElementFilters}
										>
											{m.clear()} ({filters.elementTypes.length})
										</button>
									{/if}
								</div>
								<div class="grid grid-cols-3 gap-1 sm:grid-cols-4 md:grid-cols-5">
									{#each elementTypes as element}
										{@const elementData = elementsData.getByKey(element)}
										{@const localizedName = elementData?.localized_name || element}
										<Tooltip label={localizedName}>
											<button
												class={getElementButtonClass(element)}
												onclick={() => onElementFilter(element)}
												aria-label={localizedName}
											>
												<img
													src={elementIcons[element]}
													alt={localizedName}
													class="pal-element-badge"
												/>
											</button>
										</Tooltip>
									{/each}
								</div>
							</div>

							<div>
								<div class="mb-1 flex items-center justify-between">
									<span class="text-surface-400 text-xs font-medium">
										{m.pal_types()}
									</span>
									{#if filters.palTypes.length > 0}
										<button
											class="text-primary-400 hover:text-primary-300 text-xs"
											onclick={onClearPalFilters}
										>
											{m.clear()} ({filters.palTypes.length})
										</button>
									{/if}
								</div>
								<div class="grid grid-cols-3 gap-1 sm:grid-cols-4 md:grid-cols-6">
									<TooltipButton
										popupLabel={m.alpha_pal({ pals: c.pals })}
										onclick={() => onPalTypeFilter('alpha')}
										buttonClass={getPalTypeButtonClass('alpha')}
									>
										<img src={staticIcons.alphaIcon} alt="Alpha" class="pal-element-badge" />
									</TooltipButton>
									<TooltipButton
										popupLabel={m.lucky_pals({ pals: c.pals })}
										onclick={() => onPalTypeFilter('lucky')}
										buttonClass={getPalTypeButtonClass('lucky')}
									>
										<img src={staticIcons.luckyIcon} alt="Lucky" class="pal-element-badge" />
									</TooltipButton>
									<TooltipButton
										popupLabel={m.awakened()}
										onclick={() => onPalTypeFilter('awakened')}
										buttonClass={getPalTypeButtonClass('awakened')}
									>
										<img
											src={staticIcons.awakeningIcon}
											alt="Awakened"
											class="pal-element-badge"
										/>
									</TooltipButton>
									<TooltipButton
										popupLabel={m.imported()}
										onclick={() => onPalTypeFilter('imported')}
										buttonClass={getPalTypeButtonClass('imported')}
									>
										<img
											src={staticIcons.importedIcon}
											alt="Imported"
											class="pal-element-badge"
										/>
									</TooltipButton>
									<TooltipButton
										popupLabel={m.human({ count: 2 })}
										buttonClass={getPalTypeButtonClass('human')}
										onclick={() => onPalTypeFilter('human')}
									>
										<Icon icon="tabler:user" />
									</TooltipButton>
									<TooltipButton
										popupLabel={m.predator_pals({ pals: c.pals })}
										buttonClass={getPalTypeButtonClass('predator')}
										onclick={() => onPalTypeFilter('predator')}
									>
										<img
											src={staticIcons.predatorIcon}
											alt="Predator"
											class="pal-element-badge"
										/>
									</TooltipButton>
									<TooltipButton
										popupLabel={m.oil_rig_pals({ pals: c.pals })}
										buttonClass={getPalTypeButtonClass('oilrig')}
										onclick={() => onPalTypeFilter('oilrig')}
									>
										<img src={staticIcons.oilrigIcon} alt="Oil Rig" class="pal-element-badge" />
									</TooltipButton>
									<TooltipButton
										popupLabel={m.summoned_pals({ pals: c.pals })}
										buttonClass={getPalTypeButtonClass('summon')}
										onclick={() => onPalTypeFilter('summon')}
									>
										<img src={staticIcons.altarIcon} alt="Summoned" class="pal-element-badge" />
									</TooltipButton>
								</div>
							</div>
						</div>
					</div>

					<div>
						<legend class="mb-2 font-bold">{m.sort_by()}</legend>
						<div class="flex flex-wrap gap-2">
							{#each [{ key: 'created_at', label: m.created() }, { key: 'updated_at', label: m.modified() }, { key: 'character_id', label: m.character() }, { key: 'nickname', label: m.name() }, { key: 'level', label: m.level() }, { key: 'transfer_count', label: m.transfer( { count: 2 } ) }, { key: 'clone_count', label: m.clones() }] as sortOption}
								{@const sortIcon = getSortIcon(sortOption.key as UPSSortBy)}
								<button
									class={cn(
										'btn btn-sm',
										filters.sortBy === sortOption.key ? 'bg-secondary-500/25' : ''
									)}
									onclick={() => onSort(sortOption.key as UPSSortBy)}
								>
									{sortOption.label}
									<Icon icon={sortIcon} class="h-3 w-3" />
								</button>
							{/each}
						</div>
					</div>

					{#if activeFilters}
						<div class="border-surface-700/60 border-t pt-2">
							<button
								onclick={onClearFilters}
								class="text-primary-400 hover:text-primary-300 flex items-center gap-1 text-sm"
							>
								<Icon icon="tabler:x" class="h-3 w-3" />
								{m.clear_all_entity({ entity: m.filter({ count: 2 }) })}
							</button>
						</div>
					{/if}
				</div>
			{/snippet}
		</Accordion.Item>
	</Accordion>
</div>

<style>
	.pal-element-badge {
		width: 24px;
		height: 24px;
	}
</style>
