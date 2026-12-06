<!--
	The one way to open a save, used by the home dashboard, the "open a save"
	gate on save-only pages, and /upload. Each build offers what it can:
	desktop picks a Steam or Game Pass save natively (and still accepts a
	dropped folder), the server/Docker UI and the browser build take a
	dropped folder or .zip (the browser build also resumes its last save),
	and a remote session points at Signal, where the desktop's saves are.
-->
<script lang="ts">
	import Icon from '$lib/components/ui/icons/Icon.svelte';
	import { Button } from '$components/ui';
	import { SaveDropzone } from '$components/upload';
	import { GamepassBrowser } from '$components/gamepass';
	import { PUBLIC_DESKTOP_MODE } from '$env/static/public';
	import { getAppState, getToastState } from '$states';
	import { getRemoteMode } from '$lib/signal/remoteMode.svelte';
	import { isWebBuild } from '$lib/utils/platform';
	import { showBusy, leaveBusy } from '$lib/utils/busyNavigation';
	import { send, sendBytes, pushProgressMessage } from '$lib/utils/websocketUtils';
	import { startSaveLoad } from '$lib/data/loadSave';
	import { hasRecent, restoreMostRecent } from '$lib/fs';
	import { ASSET_DATA_PATH } from '$lib/constants';
	import { assetLoader } from '$utils';
	import { MessageType, type GamepassSave } from '$types';
	import * as m from '$i18n/messages';

	let { compact = false }: { compact?: boolean } = $props();

	const appState = getAppState();
	const toast = getToastState();
	const remoteMode = getRemoteMode();
	const desktop = PUBLIC_DESKTOP_MODE === 'true';

	const steamIcon = assetLoader.loadSvg(`${ASSET_DATA_PATH}/img/app/steam.svg`);
	const xboxIcon = assetLoader.loadSvg(`${ASSET_DATA_PATH}/img/app/xbox.svg`);

	let recentName = $state<string | null>(null);
	let showDropzone = $state(false);

	$effect(() => {
		if (isWebBuild && !remoteMode.active) {
			hasRecent().then((recent) => (recentName = recent?.worldName ?? null));
		}
	});

	const gamepassSaves = $derived(
		appState.gamepassSaves && Object.keys(appState.gamepassSaves).length > 0
			? appState.gamepassSaves
			: null
	);

	async function selectPlatform(type: 'steam' | 'gamepass') {
		await showBusy();
		send(MessageType.SELECT_SAVE, { type, local: desktop });
	}

	async function selectGamepassSave(save: GamepassSave) {
		await showBusy();
		send(MessageType.SELECT_GAMEPASS_SAVE, save.save_id);
	}

	async function resume() {
		await showBusy();
		appState.resetState();
		pushProgressMessage(m.upload_restoring());
		const result = await restoreMostRecent((bytes) => sendBytes(MessageType.LOAD_ZIP_FILE, bytes));
		if (!result.restored) {
			await leaveBusy('/');
			toast.add(
				result.needsPermission ? m.upload_reconnect_folder() : m.upload_restore_failed(),
				m.toast_heads_up(),
				'warning'
			);
		}
	}
</script>

{#if remoteMode.active}
	<div class="flex flex-col items-center gap-3 text-center">
		<p class="text-surface-300 max-w-md text-sm">{m.signal_remote_mode_hint()}</p>
		<Button variant="secondary" href="/signal">
			<Icon icon="tabler:broadcast" size={16} />
			{m.signal()}
		</Button>
	</div>
{:else if desktop}
	<div class="flex w-full flex-col gap-4">
		<div class="grid w-full grid-cols-1 gap-3 sm:grid-cols-2">
			{#each [{ type: 'steam' as const, title: m.steam(), icon: steamIcon, description: m.steam_description() }, { type: 'gamepass' as const, title: m.xbox_game_pass(), icon: xboxIcon, description: m.xbox_game_pass_description() }] as option (option.type)}
				<button
					type="button"
					class="save-source group card-hover"
					class:compact
					onclick={() => selectPlatform(option.type)}
				>
					<span class="save-source-icon" aria-hidden="true">{@html option.icon}</span>
					<span class="flex min-w-0 flex-col items-start text-left">
						<span class="text-surface-50 font-semibold">{option.title}</span>
						<span class="text-surface-400 text-xs">{option.description}</span>
					</span>
				</button>
			{/each}
		</div>

		{#if gamepassSaves}
			<GamepassBrowser saves={gamepassSaves} selectable={true} onselect={selectGamepassSave} />
		{/if}

		{#if showDropzone}
			<SaveDropzone onLoad={startSaveLoad} />
		{:else}
			<button
				type="button"
				class="text-surface-400 hover:text-surface-200 self-center text-xs underline-offset-2 hover:underline"
				onclick={() => (showDropzone = true)}
			>
				{m.picker_or_drop()}
			</button>
		{/if}
	</div>
{:else}
	<div class="flex w-full flex-col items-center gap-3">
		{#if recentName}
			<Button variant="secondary" onclick={resume}>
				<Icon icon="tabler:history" size={16} />
				{m.upload_resume({ name: recentName })}
			</Button>
		{/if}
		<SaveDropzone onLoad={startSaveLoad} />
		{#if !compact}
			<p class="text-surface-500 max-w-md text-center text-xs">{m.upload_path_hint()}</p>
		{/if}
	</div>
{/if}

<style>
	.save-source {
		display: flex;
		align-items: center;
		gap: 0.875rem;
		width: 100%;
		min-width: 0;
		padding: 1rem;
		border-radius: 0.5rem;
		border: 1px solid color-mix(in srgb, var(--color-surface-600) 60%, transparent);
		background: color-mix(in srgb, var(--color-surface-800) 70%, transparent);
		cursor: pointer;
		transition:
			border-color 150ms ease,
			background-color 150ms ease;
	}
	.save-source:hover,
	.save-source:focus-visible {
		border-color: var(--color-primary-500);
		background: color-mix(in srgb, var(--color-surface-800) 90%, transparent);
	}
	.save-source.compact {
		padding: 0.75rem;
	}
	.save-source-icon {
		display: flex;
		flex-shrink: 0;
		align-items: center;
		justify-content: center;
		width: 3rem;
		height: 3rem;
		padding: 0.6rem;
		border-radius: 9999px;
		background: color-mix(in srgb, var(--color-surface-900) 70%, transparent);
	}
	.save-source-icon :global(svg) {
		width: 100%;
		height: 100%;
	}
</style>
