<script lang="ts">
	import Spinner from '$lib/components/ui/spinner/Spinner.svelte';
	import type { Player, PlayerSummary } from '$types';
	import { Combobox, Stopwatch } from '$components/ui';
	import { getAppState, getNavigationState } from '$states';
	import * as m from '$i18n/messages';
	import { c } from '$lib/utils/commonTranslations';

	const appState = getAppState();
	const nav = getNavigationState();

	let stopwatchSeconds = $state(0);
	let stopwatchInterval: ReturnType<typeof setInterval> | null = null;

	let {
		selected,
		onselect,
		redirect = true,
		...rest
	}: {
		selected?: string;
		onselect?: (player: Player) => void;
		redirect?: boolean;
		[key: string]: any;
	} = $props();

	const selectOptions = $derived.by(() => {
		return Object.entries(appState.playerSummaries as Record<string, PlayerSummary>).map(
			([uid, summary]) => ({
				value: uid,
				label: summary.loaded
					? `\u25A0 ${summary.nickname || `Player ${uid.slice(0, 8)}`} (${summary.pal_count} pals)`
					: `\u25A1 ${summary.nickname || `Player ${uid.slice(0, 8)}`} (${summary.pal_count} pals)`
			})
		);
	});

	function handleSelect(playerId: string) {
		if (appState.players[playerId]) {
			onselect?.(appState.players[playerId]);
			appState.selectedPlayer = appState.players[playerId];
			if (redirect) nav.saveAndNavigate('/edit/player');
		} else {
			appState.selectPlayerLazy(playerId, redirect ? 'edit' : 'map');
		}
	}

	$effect(() => {
		const playerCount = Object.keys(appState.playerSummaries).length;

		if (!selected && playerCount === 1) {
			const singlePlayerId = Object.keys(appState.playerSummaries)[0];
			selected = singlePlayerId;
			handleSelect(singlePlayerId);
		}
	});

	$effect(() => {
		if (appState.selectedPlayer && !appState.loadingPlayer) {
			if (selected === appState.selectedPlayer.uid) {
				onselect?.(appState.selectedPlayer);
			}
		}
	});

	$effect(() => {
		if (appState.loadingPlayer) {
			stopwatchSeconds = 0;
			stopwatchInterval = setInterval(() => {
				stopwatchSeconds++;
			}, 1000);
		} else {
			if (stopwatchInterval) {
				clearInterval(stopwatchInterval);
				stopwatchInterval = null;
			}
		}

		return () => {
			if (stopwatchInterval) {
				clearInterval(stopwatchInterval);
				stopwatchInterval = null;
			}
		};
	});
</script>

<div id="player-list" class="w-full" {...rest}>
	{#if appState.loadingPlayer}
		<div class="text-surface-400 my-2 flex items-center gap-2 px-3 py-2 text-sm">
			<Spinner size="size-4" tone="current" />
			{m.loading_entity({ entity: c.player })}...
			<Stopwatch bind:seconds={stopwatchSeconds} class="text-sm" />
		</div>
	{:else}
		<Combobox
			value={selected}
			options={selectOptions}
			placeholder={m.select_entity({ entity: c.player })}
			onChange={(value) => handleSelect(value as string)}
			selectClass="w-full"
		/>
	{/if}
</div>
