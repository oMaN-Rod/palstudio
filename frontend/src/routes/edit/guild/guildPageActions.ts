// Synchronous clipboard/heal operations and the per-pal action builder,
// moved verbatim from `+page.svelte`'s script. None of these awaits state:
// every guild/selection value arrives at call time, matching the page's own
// same-tick reads. Handlers that await a modal stayed in `+page.svelte`.
import type { ActionDescriptor } from '$components/ui/actions';
import { itemsData } from '$lib/data/items.svelte';
import { palsData } from '$lib/data/pals.svelte';
import { getAppState, getToastState } from '$states';
import { send } from '$lib/utils/websocketUtils';
import { MessageType, type Base, type Guild, type ItemContainerSlot, type Pal } from '$types';
import * as m from '$i18n/messages';
import { c, p } from '$lib/utils/commonTranslations';
import type { SvelteSet } from 'svelte/reactivity';

import { clearItem, isRealPal, type PalWithBaseId } from './guildPageHelpers';

export async function copyItem(slot: ItemContainerSlot) {
	const appState = getAppState();
	const toast = getToastState();

	if (slot.static_id !== 'None') {
		appState.clipboardItem = slot;
		let itemName = slot.static_id;
		const itemData = itemsData.getByKey(slot.static_id);
		if (itemData) {
			itemName = itemData.info.localized_name;
		}
		toast.add(m.item_copied({ name: itemName }));
	} else {
		appState.clipboardItem = null;
		toast.add(m.clipboard_cleared());
	}
}

export function pasteItem(slot: ItemContainerSlot) {
	const appState = getAppState();

	if (appState.clipboardItem) {
		slot.static_id = appState.clipboardItem.static_id;
		slot.count = appState.clipboardItem.count;
		slot.dynamic_item = appState.clipboardItem.dynamic_item;
		if (slot.dynamic_item) {
			slot.dynamic_item.local_id = '00000000-0000-0000-0000-000000000000';
		}
	} else {
		clearItem(slot);
	}
}

export async function copyPasteItem(event: MouseEvent, slot: ItemContainerSlot, canPaste = true) {
	const toast = getToastState();

	if (event.button === 0) return;
	event.preventDefault();
	if (event.ctrlKey && event.button === 2 && canPaste) {
		pasteItem(slot);
	} else if (event.ctrlKey && event.button === 1) {
		clearItem(slot);
	} else if (!event.ctrlKey && event.button === 2) {
		await copyItem(slot);
	} else {
		toast.add(m.cannot_paste_here(), undefined, 'warning');
	}
}

export async function healSelectedBasePals(
	guildBases: Record<string, Base> | undefined,
	selectedIds: SvelteSet<string>,
	selectedIdList: string[]
) {
	if (!guildBases || selectedIds.size === 0) return;
	send(MessageType.HEAL_PALS, selectedIdList);

	Object.values(guildBases).forEach((base) => {
		Object.values(base.pals).forEach((pal) => {
			if (selectedIds.has(pal.instance_id)) {
				pal.hp = pal.max_hp;
				pal.sanity = 100;
				const palData = palsData.getByKey(pal.character_key);
				if (palData) {
					pal.stomach = palData.max_full_stomach;
				}
			}
		});
	});

	selectedIds.clear();
}

export function healAllBasePals(
	guildBases: Record<string, Base> | undefined,
	playerGuild: Guild | undefined,
	currentBase: [string, Base] | null
) {
	if (!guildBases || !playerGuild || !currentBase) return;
	send(MessageType.HEAL_ALL_PALS, {
		guild_id: playerGuild.id,
		base_id: currentBase[0]
	});
	Object.values(guildBases).forEach((base) => {
		Object.values(base.pals).forEach((pal) => {
			pal.hp = pal.max_hp;
			pal.sanity = 100;
			pal.is_sick = false;
			const palData = palsData.getByKey(pal.character_key);
			if (palData) {
				pal.stomach = palData.max_full_stomach;
			}
		});
	});
}

export type GuildPalActionHandlers = {
	onAdd: (baseId: string, slot?: number) => void;
	onClone: (item: PalWithBaseId) => void;
	onDelete: (baseId: string, pal: Pal) => void;
};

// The base comes off the item: a search result may live outside `currentBase`.
export function guildPalActions(
	item: PalWithBaseId,
	handlers: GuildPalActionHandlers
): ActionDescriptor[] {
	if (!isRealPal(item)) {
		return [
			{
				id: 'guild-pal-add',
				label: m.add_new_pal(p.pal),
				icon: 'tabler:plus',
				run: () => handlers.onAdd(item.baseId, item.pal.storage_slot)
			}
		];
	}

	return [
		{
			id: 'guild-pal-clone',
			label: m.clone_selected_pal(p.pal),
			icon: 'tabler:copy',
			run: () => handlers.onClone(item)
		},
		{
			id: 'guild-pal-delete',
			label: m.delete_entity({ entity: c.pal }),
			icon: 'tabler:trash',
			run: () => handlers.onDelete(item.baseId, item.pal),
			danger: true
		}
	];
}
