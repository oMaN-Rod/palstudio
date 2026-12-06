// Pure helpers moved verbatim from `+page.svelte`'s script: no component
// state, no modals. Callers pass the values the page deriveds used to close
// over, so every read stays at its original point in time.
import type { SvelteSet } from 'svelte/reactivity';

import { itemsData } from '$lib/data/items.svelte';
import type { Base, ItemContainer, ItemContainerSlot, Pal } from '$types';
import { IGNORED_CONTAINER_KEYS, type GuildInventoryItem } from './guildStorage';

export interface PalWithBaseId {
	pal: Pal;
	baseId: string;
}

export function isRealPal(item: PalWithBaseId): boolean {
	return item.pal.character_id !== 'None';
}

export function nicknameOf(item: PalWithBaseId): string {
	return item.pal.nickname || item.pal.name || item.pal.character_id;
}

/** `+page.svelte`'s `clearItem`, verbatim: mutates the slot it is given. */
export function clearItem(slot: ItemContainerSlot) {
	slot.static_id = 'None';
	slot.count = 0;
	slot.dynamic_item = undefined;
}

/** `+page.svelte`'s `currentBaseStorageContainers` body, verbatim. */
export function filterBaseStorageContainers(
	base: Base,
	selectedInventoryItem: string,
	inventorySearchQuery: string
) {
	return Object.values(base.storage_containers)
		.filter(
			(container) =>
				container.slot_num !== 0 &&
				!IGNORED_CONTAINER_KEYS.some((key) => container.key.includes(key))
		)
		.filter(
			(container) =>
				(container.slots.some((s) => {
					const itemData = itemsData.getByKey(s.static_id);
					return (
						s.static_id.toLowerCase().includes(selectedInventoryItem.toLowerCase()) ||
						(itemData &&
							itemData.info.localized_name
								.toLowerCase()
								.includes(selectedInventoryItem.toLowerCase()))
					);
				}) &&
					container.slots.some((s) => {
						const itemData = itemsData.getByKey(s.static_id);
						return (
							s.static_id.toLowerCase().includes(inventorySearchQuery.toLowerCase()) ||
							(itemData &&
								itemData.info.localized_name
									.toLowerCase()
									.includes(inventorySearchQuery.toLowerCase()))
						);
					})) ||
				container.slots.every((s) => s.static_id === 'None')
		)
		.sort((a, b) => a.key.localeCompare(b.key));
}

/** `+page.svelte`'s `currentBaseInventory` body, verbatim. */
export function aggregateBaseInventory(
	currentBase: [string, Base] | null,
	storageContainers: (ItemContainer & { slots: ItemContainerSlot[] })[] | null,
	inventorySearchQuery: string
) {
	if (!currentBase) return { current: [] };
	const [_, base] = currentBase;
	let inventoryItems: Record<string, Omit<GuildInventoryItem, 'static_id'>> = {};
	for (const container of Object.values(storageContainers || {})) {
		for (const slot of container.slots) {
			if (slot.static_id !== 'None') {
				if (!inventoryItems[slot.static_id]) {
					inventoryItems[slot.static_id] = {
						containers: {},
						total_count: 0
					};
				}
				inventoryItems[slot.static_id].containers[container.key] =
					(inventoryItems[slot.static_id].containers[container.key] || 0) + slot.count;
				inventoryItems[slot.static_id].total_count += slot.count;
			}
		}
	}
	const items = Object.entries(inventoryItems)
		.filter(([static_id, _]) => {
			const itemData = itemsData.getByKey(static_id);
			return (
				static_id.toLowerCase().includes(inventorySearchQuery.toLowerCase()) ||
				(itemData &&
					itemData.info.localized_name.toLowerCase().includes(inventorySearchQuery.toLowerCase()))
			);
		})
		.map(([static_id, info]) => ({
			static_id,
			containers: info.containers,
			total_count: info.total_count
		}))
		.sort((a, b) => {
			const itemA = itemsData.getByKey(a.static_id);
			const itemB = itemsData.getByKey(b.static_id);
			if (itemA && itemB) {
				return itemA.info.localized_name.localeCompare(itemB.info.localized_name);
			}
			return a.static_id.localeCompare(b.static_id);
		});
	return {
		current: items
	};
}

/** `+page.svelte`'s `matchingPals` body, verbatim. */
export function matchingBasePals(
	guildBases: Record<string, Base> | undefined,
	palSearchQuery: string
): PalWithBaseId[] {
	if (!guildBases || !palSearchQuery) return [];
	const query = palSearchQuery.toLowerCase();
	return Object.entries(guildBases).flatMap(([baseId, base]) =>
		Object.values(base.pals)
			.filter(
				(pal) =>
					pal.character_id !== 'None' &&
					(pal.name.toLowerCase().includes(query) ||
						pal.nickname?.toLowerCase().includes(query) ||
						pal.character_id.toLowerCase().includes(query))
			)
			.map((pal) => ({ pal, baseId }))
	);
}

/** `+page.svelte`'s `displayPals` body, verbatim. */
export function displayBasePals(
	guildBases: Record<string, Base> | undefined,
	currentBase: [string, Base] | null,
	palSearchQuery: string
): PalWithBaseId[] {
	if (palSearchQuery) return matchingBasePals(guildBases, palSearchQuery);
	if (!currentBase) return [];
	const [baseId, base] = currentBase;

	const palsBySlot = new Map<number, (typeof base.pals)[string]>();
	for (const pal of Object.values(base.pals)) {
		if (!palsBySlot.has(pal.storage_slot)) palsBySlot.set(pal.storage_slot, pal);
	}

	return Array(base.slot_count)
		.fill(undefined)
		.map((_, index) => {
			const existingPal = palsBySlot.get(index);
			if (existingPal) {
				return {
					pal: existingPal,
					baseId: baseId
				};
			}
			return {
				pal: {
					character_id: 'None',
					character_key: 'None',
					storage_slot: index,
					instance_id: `empty-${index}`,
					storage_id: base.container_id
				},
				baseId: baseId
			} as PalWithBaseId;
		});
}

/** `+page.svelte`'s `handleSelectStorageContainer` slot padding, verbatim. */
export function paddedStorageSlots(container: ItemContainer): ItemContainerSlot[] {
	let containerSlots = [];
	for (let i = 0; i < container.slot_num; i++) {
		const slot = container.slots.find((slot: ItemContainerSlot) => slot.slot_index === i);
		if (!slot) {
			const emptySlot = {
				static_id: 'None',
				slot_index: i,
				count: 0,
				dynamic_item: undefined
			};
			containerSlots.push(emptySlot);
		} else {
			containerSlots.push(slot);
		}
	}
	return containerSlots;
}

/** `+page.svelte`'s `handleSelectGuildChest` slot padding, verbatim. */
export function paddedGuildChestSlots(chest: ItemContainer): ItemContainerSlot[] {
	let chestSlots = [];
	for (let i = 0; i < chest.slot_num; i++) {
		const slot = chest.slots.find((slot) => slot.slot_index === i);
		if (!slot) {
			const emptySlot = {
				static_id: 'None',
				slot_index: i,
				count: 0,
				dynamic_item: undefined
			};
			chestSlots.push(emptySlot);
		} else {
			chestSlots.push(slot);
		}
	}
	return chestSlots;
}

/** `+page.svelte`'s `handleSelectAll` body, verbatim. */
export function selectAllBasePals(
	currentBase: [string, Base] | null,
	selectedIds: SvelteSet<string>
): void {
	if (!currentBase) return;
	const [, base] = currentBase;

	const basePalIds = Object.values(base.pals).map((pal) => pal.instance_id);
	// A count comparison, not a subset test, so a second press clears.
	const wasComplete = selectedIds.size === basePalIds.length;

	selectedIds.clear();
	if (wasComplete) return;
	for (const id of basePalIds) selectedIds.add(id);
}
