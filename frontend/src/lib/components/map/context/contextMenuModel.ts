// What a right-click on the map is about, and the menu each kind of target gets.
// Pure data in, pure data out: `MapContextMenuHost.svelte` supplies the actions, so
// which entries appear (and when they are disabled) is testable without a map.

import type { Base, Player } from '$types';

export interface WorldPoint {
	x: number;
	y: number;
}

/** `point` is the right-click position in the map container's CSS pixels. */
export type MapContextTarget =
	| { kind: 'base'; point: WorldPoint; world: WorldPoint; base: Base; guildId?: string; guildName?: string }
	| { kind: 'player'; point: WorldPoint; world: WorldPoint; player: Player }
	| { kind: 'ground'; point: WorldPoint; world: WorldPoint };

export interface MenuEntry {
	id: string;
	label: string;
	icon?: string;
	danger?: boolean;
	disabled?: boolean;
	/** Shown greyed under the label, e.g. why an entry is disabled. */
	hint?: string;
	children?: MenuEntry[];
	run?: () => void;
}

export interface MenuSection {
	title?: string;
	entries: MenuEntry[];
}

export interface GuildChoice {
	id: string;
	name: string;
}

export interface BlueprintChoice {
	id: string;
	name: string;
	structures: number;
}

/** Everything the menus can do. An absent action hides its entry. */
export interface MenuActions {
	saveLoaded: boolean;
	placing: boolean;
	guilds: GuildChoice[];
	blueprints: BlueprintChoice[];
	focus: (world: WorldPoint) => void;
	copy: (text: string, what: string) => void;
	gameCoords: (world: WorldPoint) => { x: number; y: number };
	editBase?: (base: Base) => void;
	exportBase?: (base: Base) => void;
	cloneBase?: (base: Base) => void;
	moveBase?: (base: Base, guild: GuildChoice) => void;
	deleteBase?: (base: Base) => void;
	editPlayer?: (player: Player) => void;
	selectPlayer?: (player: Player) => void;
	deletePlayer?: (player: Player) => void;
	placeBlueprintAt?: (blueprintId: string, world: WorldPoint) => void;
	importBlueprintAt?: (world: WorldPoint) => void;
	moveGhostTo?: (world: WorldPoint) => void;
}

function coordsLabel(actions: MenuActions, world: WorldPoint): string {
	const g = actions.gameCoords(world);
	return `${g.x}, ${g.y}`;
}

function commonEntries(actions: MenuActions, world: WorldPoint, idText?: [string, string]) {
	const entries: MenuEntry[] = [
		{
			id: 'focus',
			label: 'Zoom here',
			icon: 'tabler:zoom-in',
			run: () => actions.focus(world)
		},
		{
			id: 'copy-coords',
			label: 'Copy coordinates',
			icon: 'tabler:copy',
			hint: coordsLabel(actions, world),
			run: () => actions.copy(coordsLabel(actions, world), 'Coordinates')
		}
	];
	if (idText) {
		entries.push({
			id: 'copy-id',
			label: `Copy ${idText[0]}`,
			icon: 'tabler:id',
			run: () => actions.copy(idText[1], idText[0])
		});
	}
	return entries;
}

function baseMenu(
	target: Extract<MapContextTarget, { kind: 'base' }>,
	actions: MenuActions
): MenuSection[] {
	const { base } = target;
	const manage: MenuEntry[] = [];
	if (actions.editBase)
		manage.push({
			id: 'edit',
			label: 'Rename / resize…',
			icon: 'tabler:pencil',
			run: () => actions.editBase?.(base)
		});
	if (actions.moveBase) {
		const others = actions.guilds.filter((g) => g.id !== target.guildId);
		manage.push({
			id: 'move',
			label: 'Move to guild',
			icon: 'tabler:arrows-exchange',
			disabled: others.length === 0,
			hint: others.length === 0 ? 'No other guild' : undefined,
			children: others.map((guild) => ({
				id: `move:${guild.id}`,
				label: guild.name || guild.id,
				icon: 'tabler:users',
				run: () => actions.moveBase?.(base, guild)
			}))
		});
	}
	const blueprint: MenuEntry[] = [];
	if (actions.exportBase)
		blueprint.push({
			id: 'export',
			label: 'Export as blueprint…',
			icon: 'tabler:file-export',
			run: () => actions.exportBase?.(base)
		});
	if (actions.cloneBase)
		blueprint.push({
			id: 'clone',
			label: 'Clone and place…',
			icon: 'tabler:copy-plus',
			hint: 'Copy the layout to a new spot or guild',
			run: () => actions.cloneBase?.(base)
		});
	const sections: MenuSection[] = [
		{ title: [base.name || 'Base', target.guildName].filter(Boolean).join(' · '), entries: manage },
		{ entries: blueprint },
		{ entries: commonEntries(actions, target.world, ['base ID', base.id]) }
	];
	if (actions.deleteBase)
		sections.push({
			entries: [
				{
					id: 'delete',
					label: 'Delete base…',
					icon: 'tabler:trash',
					danger: true,
					run: () => actions.deleteBase?.(base)
				}
			]
		});
	return sections.filter((s) => s.entries.length > 0);
}

function playerMenu(
	target: Extract<MapContextTarget, { kind: 'player' }>,
	actions: MenuActions
): MenuSection[] {
	const { player } = target;
	const manage: MenuEntry[] = [];
	if (actions.editPlayer)
		manage.push({
			id: 'edit',
			label: 'Open in editor',
			icon: 'tabler:pencil',
			run: () => actions.editPlayer?.(player)
		});
	if (actions.selectPlayer)
		manage.push({
			id: 'select',
			label: 'Use for map unlocks',
			icon: 'tabler:map-pin-check',
			hint: 'Fast travel and relic clicks apply to this player',
			run: () => actions.selectPlayer?.(player)
		});
	const sections: MenuSection[] = [
		{ title: `${player.nickname} · Lv ${player.level}`, entries: manage },
		{ entries: commonEntries(actions, target.world, ['player UID', player.uid]) }
	];
	if (actions.deletePlayer)
		sections.push({
			entries: [
				{
					id: 'delete',
					label: 'Delete player…',
					icon: 'tabler:trash',
					danger: true,
					run: () => actions.deletePlayer?.(player)
				}
			]
		});
	return sections.filter((s) => s.entries.length > 0);
}

function groundMenu(
	target: Extract<MapContextTarget, { kind: 'ground' }>,
	actions: MenuActions
): MenuSection[] {
	const place: MenuEntry[] = [];
	if (actions.placing && actions.moveGhostTo) {
		place.push({
			id: 'move-ghost',
			label: 'Move blueprint here',
			icon: 'tabler:drag-drop',
			run: () => actions.moveGhostTo?.(target.world)
		});
	} else if (actions.saveLoaded) {
		if (actions.placeBlueprintAt) {
			place.push({
				id: 'place',
				label: 'Place blueprint here',
				icon: 'tabler:building-arch',
				disabled: actions.blueprints.length === 0,
				hint: actions.blueprints.length === 0 ? 'Library is empty' : undefined,
				children: actions.blueprints.map((bp) => ({
					id: `place:${bp.id}`,
					label: bp.name,
					hint: `${bp.structures} structures`,
					run: () => actions.placeBlueprintAt?.(bp.id, target.world)
				}))
			});
		}
		if (actions.importBlueprintAt)
			place.push({
				id: 'import',
				label: 'Import blueprint file here…',
				icon: 'tabler:file-import',
				hint: '.psp, .json or a PST export',
				run: () => actions.importBlueprintAt?.(target.world)
			});
	}
	return [
		{ title: `Map · ${coordsLabel(actions, target.world)}`, entries: place },
		{ entries: commonEntries(actions, target.world) }
	].filter((s) => s.entries.length > 0);
}

export function buildContextMenu(target: MapContextTarget, actions: MenuActions): MenuSection[] {
	switch (target.kind) {
		case 'base':
			return baseMenu(target, actions);
		case 'player':
			return playerMenu(target, actions);
		case 'ground':
			return groundMenu(target, actions);
	}
}
