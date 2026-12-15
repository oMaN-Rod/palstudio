<script lang="ts">
	// Owns the map's right-click menu: builds the entries for whatever was clicked
	// (`contextMenuModel.ts`) and carries out the actions that need no page state.
	// Page-owned flows (edit/export/delete base, panning) come in as callbacks.
	import { getAppState, getModalState, getNavigationState, getToastState } from '$states';
	import { blueprintsData, type BlueprintFormat } from '$lib/data/blueprints.svelte';
	import { placementState } from '$lib/data/placement.svelte';
	import { baseStructuresData } from '$lib/data/baseStructures.svelte';
	import { captureOptionsForPreset } from '$lib/utils/blueprintOptions';
	import { send, sendAndWait } from '$utils/websocketUtils';
	import { MessageType } from '$types';
	import type { Base, Player } from '$types';
	import { worldToMap } from '../geo/utils';
	import MapContextMenu from './MapContextMenu.svelte';
	import {
		buildContextMenu,
		type GuildChoice,
		type MapContextTarget,
		type MenuActions,
		type WorldPoint
	} from './contextMenuModel';

	let {
		target,
		saveLoaded,
		onClose,
		onFocus,
		onEditBase,
		onExportBase,
		onDeleteBase,
		onPlayerSelected
	}: {
		target: MapContextTarget | null;
		saveLoaded: boolean;
		onClose: () => void;
		onFocus: (world: WorldPoint) => void;
		onEditBase?: (base: Base) => void;
		onExportBase?: (base: Base) => void;
		onDeleteBase?: (base: Base) => void;
		onPlayerSelected?: (player: Player) => void;
	} = $props();

	const appState = getAppState();
	const modal = getModalState();
	const toast = getToastState();
	const nav = getNavigationState();

	// The library feeds "Place blueprint here"; fetch it the first time the ground is clicked.
	let listed = false;
	$effect(() => {
		if (target?.kind === 'ground' && saveLoaded && !listed) {
			listed = true;
			blueprintsData.list().catch(() => (listed = false));
		}
	});

	const guilds = $derived<GuildChoice[]>(
		Object.values(appState.guildSummaries ?? {})
			.map((g) => ({ id: g.id, name: g.name }))
			.sort((a, b) => a.name.localeCompare(b.name))
	);

	function errorText(e: unknown): string {
		return e instanceof Error ? e.message : String(e);
	}

	async function copy(text: string, what: string) {
		try {
			await navigator.clipboard.writeText(text);
			toast.add(text, `${what} copied`, 'success');
		} catch (e) {
			toast.add(errorText(e), 'Copy failed', 'error');
		}
	}

	function gameCoords(world: WorldPoint) {
		const g = worldToMap(world.x, world.y);
		return { x: Math.round(g.x), y: Math.round(g.y) };
	}

	/** Re-reads guilds whose bases changed; the summaries' counts are patched in place. */
	function refreshGuilds(ids: string[]) {
		for (const id of ids) {
			delete appState.guilds[id];
			send(MessageType.REQUEST_GUILD_DETAILS, id);
		}
		baseStructuresData.reset();
	}

	async function moveBase(base: Base, guild: GuildChoice) {
		const baseName = base.name || 'Unnamed base';
		const ok = await modal.showConfirmModal({
			title: `Move "${baseName}" to ${guild.name}?`,
			message:
				"The base, its structures, chests and worker pals change hands. The guild's admin becomes the owner.",
			confirmText: 'Move',
			cancelText: 'Cancel'
		});
		if (!ok) return;
		type MoveResponse = {
			error?: string;
			source_guild_id?: string;
			target_guild_id?: string;
			structures_moved?: number;
			pals_moved?: number;
		};
		let res: MoveResponse;
		try {
			res = await sendAndWait<MoveResponse>(MessageType.MOVE_BASE_TO_GUILD, {
				base_id: base.id,
				target_guild_id: guild.id
			});
		} catch (e) {
			toast.add(errorText(e), 'Move failed', 'error');
			return;
		}
		if (res.error || !res.source_guild_id || !res.target_guild_id) {
			toast.add(res.error ?? 'No answer from the server', 'Move failed', 'error');
			return;
		}
		const summaries = appState.guildSummaries ?? {};
		if (summaries[res.source_guild_id]) summaries[res.source_guild_id].base_count -= 1;
		if (summaries[res.target_guild_id]) summaries[res.target_guild_id].base_count += 1;
		refreshGuilds([res.source_guild_id, res.target_guild_id]);
		toast.add(
			`${res.structures_moved ?? 0} structures and ${res.pals_moved ?? 0} pals now belong to ${guild.name}. Save to keep it.`,
			'Base moved',
			'success'
		);
	}

	async function cloneBase(base: Base) {
		try {
			const name = `${base.name || 'Base'} (copy)`;
			const res = await blueprintsData.capture(base.id, captureOptionsForPreset('configured'), name);
			placementState.enter(res.handle, res.header);
			toast.add('Drag the ghost, pick a guild, then Place.', 'Placing a copy', 'info');
		} catch (e) {
			toast.add(errorText(e), 'Clone failed', 'error');
		}
	}

	function editPlayer(player: Player) {
		appState.selectedPlayer = player;
		appState.selectedPlayerUid = player.uid;
		nav.saveAndNavigate('/edit');
	}

	function selectPlayer(player: Player) {
		appState.selectedPlayer = player;
		appState.selectedPlayerUid = player.uid;
		onPlayerSelected?.(player);
		toast.add(`Map clicks now unlock for ${player.nickname}.`, 'Player selected', 'info');
	}

	async function deletePlayer(player: Player) {
		const ok = await modal.showConfirmModal({
			title: `Delete player "${player.nickname}"?`,
			message: 'Removes the player and their pals. A guild admin cannot be deleted this way.',
			confirmText: 'Delete',
			cancelText: 'Cancel'
		});
		if (ok) send(MessageType.DELETE_PLAYER, { player_id: player.uid, origin: 'map' });
	}

	async function placeBlueprintAt(id: string, world: WorldPoint) {
		try {
			const res = await blueprintsData.loadFromId(id);
			placementState.enter(res.handle, res.header, world);
		} catch (e) {
			toast.add(errorText(e), 'Failed to load blueprint', 'error');
		}
	}

	function readBase64(file: File): Promise<string> {
		return new Promise((resolve, reject) => {
			const reader = new FileReader();
			reader.onload = () => {
				const result = reader.result as string;
				resolve(result.slice(result.indexOf(',') + 1));
			};
			reader.onerror = () => reject(reader.error);
			reader.readAsDataURL(file);
		});
	}

	function importBlueprintAt(world: WorldPoint) {
		const input = document.createElement('input');
		input.type = 'file';
		input.accept = '.psp,.psbp,.json,.pst,.gz,.zst,application/json,application/octet-stream';
		input.onchange = async () => {
			const file = input.files?.[0];
			if (!file) return;
			// A hint only: the server sniffs the bytes for the real format (PST included).
			const format: BlueprintFormat = file.name.toLowerCase().endsWith('.json') ? 'json' : 'psbp';
			try {
				const res = await blueprintsData.loadFromContent(await readBase64(file), format, file.name);
				placementState.enter(res.handle, res.header, world);
				const notes = blueprintsData.lastImportFindings.length;
				toast.add(
					notes > 0 ? `${notes} import note(s); see the Blueprints page.` : res.header.name,
					'Blueprint imported',
					notes > 0 ? 'warning' : 'success'
				);
			} catch (e) {
				toast.add(errorText(e), 'Import failed', 'error');
			}
		};
		input.click();
	}

	function moveGhostTo(world: WorldPoint) {
		placementState.setAnchor({ ...placementState.anchor, x: world.x, y: world.y });
	}

	const actions = $derived<MenuActions>({
		saveLoaded,
		placing: placementState.active,
		guilds,
		blueprints: blueprintsData.rows.map((row) => ({
			id: row.id,
			name: row.name,
			structures: row.structure_count
		})),
		focus: onFocus,
		copy,
		gameCoords,
		editBase: saveLoaded ? onEditBase : undefined,
		exportBase: saveLoaded ? onExportBase : undefined,
		cloneBase: saveLoaded ? cloneBase : undefined,
		moveBase: saveLoaded ? moveBase : undefined,
		deleteBase: saveLoaded ? onDeleteBase : undefined,
		editPlayer: saveLoaded ? editPlayer : undefined,
		selectPlayer: saveLoaded ? selectPlayer : undefined,
		deletePlayer: saveLoaded ? deletePlayer : undefined,
		placeBlueprintAt: saveLoaded ? placeBlueprintAt : undefined,
		importBlueprintAt: saveLoaded ? importBlueprintAt : undefined,
		moveGhostTo
	});

	const sections = $derived(target ? buildContextMenu(target, actions) : []);
</script>

{#if target && sections.length > 0}
	{#key target}
		<MapContextMenu {sections} x={target.point.x} y={target.point.y} {onClose} />
	{/key}
{/if}
