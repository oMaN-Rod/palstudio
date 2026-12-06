<script lang="ts">
	import { SvelteSet } from 'svelte/reactivity';

	import { palsData } from '$lib/data/pals.svelte';
import { presetsData } from '$lib/data/presets.svelte';
	import { getAppState, getModalState, getPalEditorState, getToastState } from '$states';
	import { Input, Spinner } from '$components/ui';
	import { ActionGroup, type ActionDescriptor } from '$components/ui/actions';
	import {
		type ItemContainer,
		type Pal,
		type ItemContainerSlot,
		MessageType,
		EntryState
	} from '$types';
	import { PalBadge } from '$components/pal';
	import { PalContainerView } from '$components/pal/container';
	import LabResearch from '$components/guilds/LabResearch.svelte';
	import {
		PalSelectModal,
		NumberInputModal,
		PalPresetSelectModal,
		NumberSliderModal,
		TextInputModal
	} from '$components/modals';
	import { deepCopy, formatBossCharacterId, formatNickname } from '$utils';
	import { cn } from '$theme';
	import { staticIcons } from '$types/icons';
	import type { PalContainerSelection } from '$states/palContainer.svelte';
	import { send } from '$lib/utils/websocketUtils';
	import { goto } from '$app/navigation';
	import { LabResearchControls } from '$components/guilds';
	import * as m from '$i18n/messages';
	import { c } from '$lib/utils/commonTranslations';

	import GuildBasePager from './components/GuildBasePager.svelte';
	import GuildHeader from './components/GuildHeader.svelte';
	import GuildInventoryPanel from './components/GuildInventoryPanel.svelte';
	import GuildChest from './components/GuildChest.svelte';
	import GuildStorage from './components/GuildStorage.svelte';
	import { buildGuildActions } from './guildActions';
	import {
		aggregateBaseInventory,
		displayBasePals,
		filterBaseStorageContainers,
		isRealPal,
		nicknameOf,
		paddedGuildChestSlots,
		paddedStorageSlots,
		selectAllBasePals,
		type PalWithBaseId
	} from './guildPageHelpers';
	import {
		copyPasteItem,
		guildPalActions,
		healAllBasePals,
		healSelectedBasePals
	} from './guildPageActions';

	const appState = getAppState();
	const modal = getModalState();
	const toast = getToastState();
	const palEditor = getPalEditorState();

	// SvelteSet: the view re-reads the selection on mutation, not replacement.
	const selectedIds = new SvelteSet<string>();
	const selectedIdList = $derived([...selectedIds]);

	let palSearchQuery = $state('');
	let baseNumber = $state(1);
	let activeTab: 'pals' | 'storage' | 'guildChest' | 'lab' = $state('pals');
	let currentStorageContainer: (ItemContainer & { slots: ItemContainerSlot[] }) | undefined =
		$state(undefined);
	let selectedInventoryItem: string = $state('');
	let inventorySearchQuery: string = $state('');
	let selectedCategory: string = $state('Handcraft');
	let labResearchComponent: any = $state(null);

	const playerGuild = $derived.by(() => {
		if (appState.selectedPlayer?.guild_id) {
			return appState.guilds[appState.selectedPlayer.guild_id];
		}
	});

	const guildBases = $derived.by(() => {
		if (playerGuild) {
			return playerGuild.bases;
		}
	});

	const baseCount = $derived(Object.keys(guildBases || {}).length);

	const currentBase = $derived.by(() => {
		if (!guildBases) return null;
		const baseEntries = Object.entries(guildBases);
		return baseEntries[baseNumber - 1] || null;
	});

	const currentBaseStorageContainers = $derived.by(() => {
		if (!currentBase) return null;
		const [_, base] = currentBase;
		return filterBaseStorageContainers(base, selectedInventoryItem, inventorySearchQuery);
	});

	const currentBaseInventory = $derived(
		aggregateBaseInventory(currentBase, currentBaseStorageContainers, inventorySearchQuery)
	);

	// A search spans every base, so empty slots (which belong to one base) are dropped.
	const displayPals = $derived(displayBasePals(guildBases, currentBase, palSearchQuery));

	// An empty slot has no record, so no bulk operation could resolve its id.
	const selectablePals = $derived(
		new Map(displayPals.filter(isRealPal).map((item) => [item.pal.instance_id, item]))
	);

	const selection: PalContainerSelection<string> = {
		get ids() {
			return selectedIds;
		},
		onToggle: (id: string) => toggleSelected(id)
	};

	const guildActions = $derived(
		buildGuildActions({
			selectionCount: selectedIds.size,
			baseId: currentBase?.[0] ?? '',
			addPal: handleAddPal,
			selectAll: handleSelectAll,
			healAll: handleHealAll,
			applyPreset: handleSelectPreset,
			healSelected: healSelectedPals,
			deleteSelected: deleteSelectedPals,
			clearSelection: () => selectedIds.clear()
		})
	);

	function handleKeydown(event: KeyboardEvent) {
		if (event.target instanceof HTMLInputElement) return;

		if (event.key === 'ArrowLeft' || event.key === 'q' || event.key === 'Q') {
			previousBase();
		} else if (event.key === 'ArrowRight' || event.key === 'e' || event.key === 'E') {
			nextBase();
		}
	}

	function selectBase(base: number) {
		baseNumber = base;
	}

	function clearBaseStorageView() {
		currentStorageContainer = undefined;
		inventorySearchQuery = '';
		selectedInventoryItem = '';
	}

	function previousBase() {
		selectBase(baseNumber > 1 ? baseNumber - 1 : baseCount);
		clearBaseStorageView();
	}

	function nextBase() {
		selectBase(baseNumber < baseCount ? baseNumber + 1 : 1);
		clearBaseStorageView();
	}

	function toggleSelected(id: string): void {
		if (!selectablePals.has(id)) return;
		if (selectedIds.has(id)) {
			selectedIds.delete(id);
		} else {
			selectedIds.add(id);
		}
	}

	function handleOpenPal(item: PalWithBaseId): void {
		if (!isRealPal(item)) {
			handleAddPal(item.baseId, item.pal.storage_slot);
			return;
		}
		palEditor.open(item.pal);
	}

	function palActions(item: PalWithBaseId): ActionDescriptor[] {
		return guildPalActions(item, {
			onAdd: handleAddPal,
			onClone: handleClonePal,
			onDelete: handleDeletePal
		});
	}

	async function handleAddPal(baseId: string, index?: number) {
		if (!appState.selectedPlayer || !guildBases) return;
		const base = guildBases[baseId];
		if (!base) return;

		// @ts-ignore
		const result = await modal.showModal<[string, string] | undefined>(PalSelectModal, {
			title: m.add_pal_to_base({ pal: c.pal, base: baseNumber })
		});
		if (!result) return;

		const [selectedPal, nickname] = result;
		const palData = palsData.getByKey(selectedPal);

		send(MessageType.ADD_PAL, {
			guild_id: playerGuild?.id,
			base_id: baseId,
			character_id: selectedPal,
			nickname:
				nickname ||
				formatNickname(palData?.localized_name ?? selectedPal, appState.settings.new_pal_prefix),
			container_id: base.container_id,
			storage_slot: index
		});
	}

	async function handleClonePal(item: PalWithBaseId) {
		if (!guildBases) return;
		const base = guildBases[item.baseId];
		if (!base) return;

		const maxClones = base.slot_count - Object.keys(base.pals).length;
		if (maxClones === 0) {
			toast.add(m.no_slots_available_in_entity({ entity: c.base }), m.error(), 'error');
			return;
		}

		// @ts-ignore
		const result = await modal.showModal<number>(NumberInputModal, {
			title: m.how_many_clones(),
			message: m.slots_available_in_entity({ count: maxClones, entity: c.base }),
			value: 1,
			min: 0,
			max: maxClones
		});
		if (!result) return;

		for (let i = 0; i < result; i++) {
			const clonedPal = deepCopy(item.pal);
			clonedPal.nickname = formatNickname(
				clonedPal.nickname || clonedPal.name || clonedPal.character_id,
				appState.settings.clone_prefix
			);

			send(MessageType.CLONE_PAL, {
				guild_id: playerGuild!.id,
				base_id: item.baseId,
				pal: clonedPal
			});
		}
	}

	async function deleteSelectedPals() {
		if (selectedIds.size === 0) return;

		const count = selectedIds.size;
		const confirmed = await modal.showConfirmModal({
			title: m.delete_entity({ entity: m.pal({ count }) }),
			message: m.delete_count_entities_confirm({
				count,
				entity: m.pal({ count })
			}),
			confirmText: m.delete(),
			cancelText: m.cancel()
		});

		if (confirmed) {
			const baseId = currentBase ? currentBase[0] : '';
			send(MessageType.DELETE_PALS, {
				guild_id: playerGuild?.id,
				base_id: baseId,
				pal_ids: selectedIdList
			});

			playerGuild!.bases[baseId].pals = Object.fromEntries(
				Object.entries(playerGuild!.bases[baseId].pals).filter(([id]) => !selectedIds.has(id))
			);
		}

		selectedIds.clear();
	}

	async function handleDeletePal(baseId: string, pal: Pal) {
		const confirmed = await modal.showConfirmModal({
			title: m.delete_entity({ entity: c.pal }),
			message: m.delete_entity_by_name_confirm({ name: pal.nickname || pal.name }),
			confirmText: m.delete(),
			cancelText: m.cancel()
		});

		if (appState.selectedPlayer && confirmed) {
			send(MessageType.DELETE_PALS, {
				guild_id: playerGuild?.id,
				base_id: baseId,
				pal_ids: [pal.instance_id]
			});
		}
		playerGuild!.bases[baseId].pals = Object.fromEntries(
			Object.entries(playerGuild!.bases[baseId].pals).filter(
				([_, p]) => p.instance_id !== pal.instance_id
			)
		);
	}

	function handleSelectAll() {
		selectAllBasePals(currentBase, selectedIds);
	}

	async function healSelectedPals() {
		await healSelectedBasePals(guildBases, selectedIds, selectedIdList);
	}

	function handleHealAll() {
		healAllBasePals(guildBases, playerGuild, currentBase);
	}

	function handleSelectStorageContainer(container: ItemContainer): void {
		container.slots = paddedStorageSlots(container);
		currentStorageContainer = container;
	}

	async function handleSelectPreset() {
		const selectedPalsData = selectedIdList.map((id) => {
			const pal = Object.values(currentBase![1].pals).find((p) => p.instance_id === id);
			return {
				character_id: pal?.character_id,
				character_key: pal?.character_key
			};
		});
		// @ts-ignore
		const result = await modal.showModal<string>(PalPresetSelectModal, {
			title: m.select_entity({ entity: c.preset }),
			selectedPals: selectedPalsData
		});
		if (!result) return;

		const presetProfile = presetsData.presetProfiles[result];

		selectedIdList.forEach((id) => {
			const pal = Object.values(currentBase![1].pals).find((p) => p.instance_id === id);
			if (pal) {
				for (const [key, value] of Object.entries(presetProfile.pal_preset!)) {
					if (key === 'character_id') continue;
					if (key === 'lock' && value) {
						pal.character_id = presetProfile.pal_preset?.character_id as string;
					} else if (value) {
						(pal as Record<string, any>)[key] = value;
					}
				}
				formatBossCharacterId(pal);
				pal.state = EntryState.MODIFIED;
			}
		});
	}

	function handleSelectGuildChest() {
		if (playerGuild?.guild_chest) {
			playerGuild.guild_chest.slots = paddedGuildChestSlots(playerGuild.guild_chest);
		}
		activeTab = 'guildChest';
	}

	async function handleEditBaseName() {
		if (!currentBase) return;
		// @ts-ignore
		const result = await modal.showModal<string>(TextInputModal, {
			title: m.edit_entity({ entity: m.base_name() }),
			value: currentBase[1].name || ''
		});
		if (!result) return;
		currentBase[1].name = result;
		playerGuild!.state = EntryState.MODIFIED;
	}

	async function handleEditGuildName() {
		// @ts-ignore
		const result = await modal.showModal<string>(TextInputModal, {
			title: m.edit_entity({ entity: m.guild_name() }),
			value: playerGuild!.name
		});
		if (!result) return;
		playerGuild!.name = result;
		playerGuild!.state = EntryState.MODIFIED;
	}

	async function handleEditBasecampLevel() {
		// @ts-ignore
		const result = await modal.showModal<number>(NumberSliderModal, {
			title: m.edit_entity({ entity: m.basecamp_level() }),
			value: playerGuild!.base_camp_level || 1,
			min: 1,
			max: 30,
			markers: [5, 10, 15, 20, 25, 30]
		});
		if (!result) return;
		playerGuild!.base_camp_level = result;
		playerGuild!.state = EntryState.MODIFIED;
	}

	async function handleDeleteGuild() {
		const confirmed = await modal.showConfirmModal({
			title: m.delete_entity({ entity: c.guild }),
			message: m.delete_entity_by_name_confirm({ name: playerGuild!.name }),
			confirmText: m.delete(),
			cancelText: m.cancel()
		});
		if (confirmed) {
			send(MessageType.DELETE_GUILD, {
				guild_id: playerGuild?.id,
				origin: 'edit'
			});
			goto('/loading');
		}
	}

	$effect(() => {
		window.addEventListener('keydown', handleKeydown);
		return () => {
			window.removeEventListener('keydown', handleKeydown);
		};
	});

	$effect(() => {
		if (baseNumber > baseCount && baseCount > 0) {
			baseNumber = baseCount;
		}
	});

	$effect(() => {
		if (inventorySearchQuery !== '') {
			selectedInventoryItem = '';
		}
	});
</script>

<!-- The page's own search box: its filtering spans every base, which `matches` can't express. -->
{#snippet filters()}
	<div id="guild-pal-filters" class="flex flex-col gap-4">
		<Input
			type="text"
			inputClass="w-full"
			placeholder={m.search_by_name_nickname()}
			bind:value={palSearchQuery}
		/>
	</div>
{/snippet}

{#snippet portrait(item: PalWithBaseId)}
	<PalBadge
		pal={item.pal}
		selected={selectedIdList}
		onDelete={() => handleDeletePal(item.baseId, item.pal)}
		onAdd={() => handleAddPal(item.baseId, item.pal.storage_slot)}
		onClone={() => handleClonePal(item)}
	/>
{/snippet}

{#snippet columns(item: PalWithBaseId)}
	{#if isRealPal(item)}
		<div class="flex flex-col gap-0.5">
			<span class="truncate text-sm font-bold">{nicknameOf(item)}</span>
			<span class="text-surface-400 text-xs">
				{m.level()}
				{item.pal.level ?? 0}
			</span>
		</div>
	{:else}
		<span class="text-surface-500 text-sm">{m.empty()} · {item.pal.storage_slot + 1}</span>
	{/if}
{/snippet}

{#snippet detail(item: PalWithBaseId)}
	<dl class="grid grid-cols-2 gap-x-4 gap-y-1 text-sm">
		<dt class="text-surface-400">{m.nickname()}</dt>
		<dd>{nicknameOf(item)}</dd>
		<dt class="text-surface-400">{m.level()}</dt>
		<dd>{item.pal.level ?? 0}</dd>
		<dt class="text-surface-400">{m.hp()}</dt>
		<dd>{item.pal.hp ?? 0} / {item.pal.max_hp ?? 0}</dd>
	</dl>
{/snippet}

{#if appState.selectedPlayer}
	{#if appState.loadingGuild}
		<div class="flex h-full w-full items-center justify-center">
			<div class="flex flex-col items-center gap-4">
				<Spinner size="size-16" />
				<p class="text-surface-400">{m.loaded_entity({ entity: c.guild })}</p>
			</div>
		</div>
	{:else if !playerGuild}
		<div class="flex w-full items-center justify-center">
			<h2 class="h2">{m.no_guild_found()}</h2>
		</div>
	{:else if !guildBases || Object.values(guildBases).length === 0}
		<div class="flex w-full items-center justify-center space-x-4">
			<h2 class="h2">{m.no_guild_bases_found()}</h2>
			<img src={staticIcons.sadIcon} alt="Sad" class="h-18 w-18" />
		</div>
	{:else}
		<div
			id="guild-shell"
			class="flex h-full w-full flex-col md:grid md:grid-cols-[minmax(200px,25%)_1fr] xl:grid-cols-[25%_1fr]"
		>
			<div class="shrink-0 space-y-2 p-2 md:p-4">
				<GuildHeader
					guild={playerGuild}
					base={currentBase?.[1] ?? null}
					{baseNumber}
					debugMode={appState.settings.debug_mode}
					onEditGuildName={handleEditGuildName}
					onEditBasecampLevel={handleEditBasecampLevel}
					onDeleteGuild={handleDeleteGuild}
					onEditBaseName={handleEditBaseName}
				/>

				<nav
					id="guild-tabs"
					class="btn-group preset-outlined-surface-200-800 flex w-full flex-row overflow-x-auto rounded-sm p-2"
				>
					<button
						id="guild-tab-pals"
						class={cn(
							'btn hover:bg-secondary-500/50 min-h-11 min-w-fit flex-1 rounded-sm whitespace-nowrap',
							activeTab == 'pals' ? 'bg-secondary-800 text-white' : ''
						)}
						onclick={() => {
							activeTab = 'pals';
							inventorySearchQuery = '';
							selectedInventoryItem = '';
						}}
					>
						<span>{c.pals}</span>
					</button>
					<button
						id="guild-tab-storage"
						class={cn(
							'btn hover:bg-secondary-500/50 min-h-11 min-w-fit flex-1 rounded-sm whitespace-nowrap',
							activeTab == 'storage' ? 'bg-secondary-800 text-white' : ''
						)}
						onclick={() => {
							activeTab = 'storage';
							inventorySearchQuery = '';
							selectedInventoryItem = '';
						}}
					>
						<span>{m.storage()}</span>
					</button>
					<button
						id="guild-tab-chest"
						class={cn(
							'btn hover:bg-secondary-500/50 min-h-11 min-w-fit flex-1 rounded-sm whitespace-nowrap',
							activeTab == 'guildChest' ? 'bg-secondary-800 text-white' : ''
						)}
						onclick={() => {
							inventorySearchQuery = '';
							selectedInventoryItem = '';
							handleSelectGuildChest();
						}}
					>
						<span>{m.chest()}</span>
					</button>
					<button
						id="guild-tab-lab"
						class={cn(
							'btn hover:bg-secondary-500/50 min-h-11 min-w-fit flex-1 rounded-sm whitespace-nowrap',
							activeTab == 'lab' ? 'bg-secondary-800 text-white' : ''
						)}
						onclick={() => {
							inventorySearchQuery = '';
							selectedInventoryItem = '';
							activeTab = 'lab';
						}}
					>
						<span>{m.lab()}</span>
					</button>
				</nav>
				{#if activeTab === 'pals' && selectedIds.size === 0}
					<!-- The view's own toolbar carries these rows once something is selected. -->
					<ActionGroup id="guild-pals-actions" actions={guildActions} title={m.quick_actions()} />
				{/if}
				{#if activeTab == 'storage'}
					<GuildInventoryPanel
						items={currentBaseInventory.current}
						bind:searchQuery={inventorySearchQuery}
						onSelect={(staticId) => {
							selectedInventoryItem = staticId;
							inventorySearchQuery = '';
						}}
						onReset={() => {
							inventorySearchQuery = '';
							selectedInventoryItem = '';
						}}
					/>
				{/if}
				{#if activeTab === 'lab'}
					<LabResearchControls
						bind:selectedCategory
						guild={playerGuild}
						unlockAllForCategory={labResearchComponent?.unlockAllForCategory}
					/>
				{/if}
			</div>

			<div>
				{#if activeTab !== 'lab'}
					<GuildBasePager
						total={baseCount}
						current={baseNumber}
						onSelect={selectBase}
						onPrevious={previousBase}
						onNext={nextBase}
					/>
				{/if}
				{#if activeTab == 'pals'}
					<!-- `pageSize={0}` disables paging: guild pages bases, not pals. -->
					<div class="min-h-0">
						<PalContainerView
							pals={displayPals}
							idOf={(item) => item.pal.instance_id}
							{nicknameOf}
							storageKey="guild"
							title={c.pals}
							pageSize={0}
							actions={guildActions}
							{selection}
							{filters}
							{portrait}
							{columns}
							{detail}
							{palActions}
							onOpenPal={handleOpenPal}
						/>
					</div>
				{:else if activeTab == 'storage'}
					<GuildStorage
						containers={currentBaseStorageContainers ?? []}
						selected={currentStorageContainer}
						onSelect={handleSelectStorageContainer}
						onUpdate={() => {
							currentStorageContainer!.state = EntryState.MODIFIED;
						}}
						onCopyPaste={(event, slot) => {
							copyPasteItem(event, slot, true);
							currentStorageContainer!.state = EntryState.MODIFIED;
						}}
					/>
				{:else if activeTab == 'guildChest' && playerGuild?.guild_chest}
					<GuildChest
						chest={playerGuild.guild_chest as ItemContainer & { slots: ItemContainerSlot[] }}
						onUpdate={() => {
							playerGuild.guild_chest!.state = EntryState.MODIFIED;
						}}
						onCopyPaste={(event, slot) => {
							copyPasteItem(event, slot, true);
							playerGuild.guild_chest!.state = EntryState.MODIFIED;
						}}
					/>
				{:else if activeTab == 'lab'}
					<div id="guild-lab-content" class="h-full w-full">
						<LabResearch
							bind:this={labResearchComponent}
							guild={playerGuild}
							bind:selectedCategory
						/>
					</div>
				{/if}
			</div>
		</div>
	{/if}
{:else}
	<div class="flex w-full items-center justify-center">
		<h2 class="h2">{m.select_player_view_entity({ entity: c.guild })}</h2>
	</div>
{/if}
