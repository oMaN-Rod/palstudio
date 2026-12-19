import type { ItemContainerSlot } from '$types';
import { deepCopy } from './deep-copy';

export function copyItemToSlot(source: ItemContainerSlot, target: ItemContainerSlot): void {
	if (source === target) return;

	const dynamicItem = source.dynamic_item ? deepCopy(source.dynamic_item) : undefined;
	if (dynamicItem) {
		dynamicItem.local_id = '00000000-0000-0000-0000-000000000000';
		if (dynamicItem.type === 'egg') dynamicItem.modified = true;
	}

	target.static_id = source.static_id;
	target.count = source.count;
	target.dynamic_item = dynamicItem;
}
