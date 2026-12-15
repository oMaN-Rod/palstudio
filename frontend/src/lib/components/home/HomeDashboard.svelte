<!--
	`/` on every build except the public web landing: where the app opens.
	It shows the loaded save (with the actions people reach for first) or the
	way to open one, then every page this build offers, grouped as in the
	sidebar, so nothing is ever only reachable through an upload step. The
	page list comes from the same nav model as the sidebar, so the two cannot
	disagree about what exists.
-->
<script lang="ts">
	import Icon from '$lib/components/ui/icons/Icon.svelte';
	import { Button } from '$components/ui';
	import { createNavModel } from '$components/layout/navModel.svelte';
	import { createNavActions } from '$components/layout/navActions.svelte';
	import { PUBLIC_DESKTOP_MODE } from '$env/static/public';
	import { getAppState, getModalState } from '$states';
	import { navPrefs } from '$states/navPrefs.svelte';
	import { getRemoteMode } from '$lib/signal/remoteMode.svelte';
	import { isWebBuild } from '$lib/utils/platform';
	import { showBusy } from '$lib/utils/busyNavigation';
	import { send, pushProgressMessage } from '$lib/utils/websocketUtils';
	import { MessageType } from '$types';
	import { c } from '$lib/utils/commonTranslations';
	import * as m from '$i18n/messages';
	import { formatAppVersion } from '$utils/appVersion';
	import SaveSourcePicker from './SaveSourcePicker.svelte';
	import CustomizeNavModal from './CustomizeNavModal.svelte';

	const appState = getAppState();
	const modal = getModalState();
	const remoteMode = getRemoteMode();
	const nav = createNavModel();
	const actions = createNavActions();
	const desktop = PUBLIC_DESKTOP_MODE === 'true';

	const mode = $derived.by(() => {
		if (remoteMode.active) return { label: m.home_mode_remote(), icon: 'tabler:broadcast' };
		if (desktop) return { label: m.home_mode_desktop(), icon: 'tabler:device-desktop' };
		if (isWebBuild) return { label: m.home_mode_browser(), icon: 'tabler:world-www' };
		return { label: m.home_mode_server(), icon: 'tabler:server' };
	});

	const save = $derived(appState.saveFile);
	const canSaveInPlace = $derived(desktop || remoteMode.active);
	const playerCount = $derived(appState.playerSummariesArray.length);
	const guildCount = $derived(appState.guildSummariesArray.length);
	const tiles = $derived(nav.allTiles().filter((item) => item.id !== 'home'));

	function formatBytes(bytes?: number): string {
		if (!bytes) return '';
		const units = ['B', 'KB', 'MB', 'GB'];
		const index = Math.min(units.length - 1, Math.floor(Math.log(bytes) / Math.log(1024)));
		return `${(bytes / 1024 ** index).toFixed(index === 0 ? 0 : 1)} ${units[index]}`;
	}

	async function download() {
		send(MessageType.DOWNLOAD_SAVE_FILE);
		await showBusy();
		pushProgressMessage(m.upload_starting_to_cook());
	}

	async function customize() {
		// @ts-ignore -- showModal's component typing predates Svelte 5 props
		await modal.showModal(CustomizeNavModal, {});
	}
</script>

<div class="animate-fade-in mx-auto flex w-full max-w-6xl flex-col gap-6 px-4 py-5 sm:px-6 lg:py-8">
	<header class="flex flex-wrap items-center justify-between gap-3">
		<div class="flex min-w-0 items-center gap-3">
			<img src="/ps.png" alt="" class="size-10 shrink-0 rounded-lg object-contain" />
			<div class="flex min-w-0 flex-col">
				<h1 class="heading-gradient text-2xl font-extrabold tracking-tight sm:text-3xl">
					PalStudio
				</h1>
				<p class="text-surface-400 truncate text-sm">
					{save ? m.home_subtitle_loaded() : m.home_subtitle_empty()}
				</p>
			</div>
		</div>
		<div class="flex flex-wrap items-center gap-2">
			<span class="home-chip" title={m.home_mode_title()}>
				<Icon icon={mode.icon} size={14} />
				{mode.label}
				{#if appState.version}
					<span class="text-surface-500">· {formatAppVersion(appState.version)}</span>
				{/if}
			</span>
			<Button variant="outline" size="sm" onclick={customize}>
				<Icon icon="tabler:adjustments-horizontal" size={14} />
				{m.home_customize()}
			</Button>
		</div>
	</header>

	{#if save}
		<section class="glass-panel flex flex-col gap-4 p-4 sm:p-5" aria-labelledby="home-save-title">
			<div class="flex flex-wrap items-start justify-between gap-3">
				<div class="flex min-w-0 flex-col gap-1">
					<span class="text-surface-400 text-xs font-semibold tracking-wider uppercase">
						{m.current_save_file()}
					</span>
					<h2 id="home-save-title" class="text-surface-50 truncate text-xl font-bold sm:text-2xl">
						{save.world_name || save.name}
					</h2>
					<span class="text-surface-400 text-xs">
						{save.type === 'gamepass' ? m.xbox_game_pass() : m.steam()}
						{#if save.size}· {formatBytes(save.size)}{/if}
						· {playerCount}
						{c.players} · {guildCount}
						{c.guilds}
					</span>
				</div>
				<div class="flex flex-wrap items-center gap-2">
					{#if canSaveInPlace}
						<Button variant="outline" size="sm" onclick={() => actions.save()}>
							<Icon icon="tabler:device-floppy" size={14} />
							{c.save}
						</Button>
					{:else}
						<Button variant="outline" size="sm" onclick={download}>
							<Icon icon="tabler:download" size={14} />
							{m.download()}
						</Button>
					{/if}
					<Button variant="ghost" size="sm" onclick={() => actions.eject()}>
						<Icon icon="tabler:circle-x" size={14} />
						{m.eject()}
					</Button>
				</div>
			</div>
			<div class="grid grid-cols-2 gap-2 sm:grid-cols-4">
				<a class="home-action is-primary" href="/overview">
					<Icon icon="tabler:layout-grid" size={18} />
					{m.overview()}
				</a>
				<a class="home-action" href="/edit">
					<Icon icon="tabler:pencil" size={18} />
					{m.home_edit_players()}
				</a>
				<a class="home-action" href="/registry">
					<Icon icon="tabler:stack-2" size={18} />
					{m.entity_registry()}
				</a>
				<a class="home-action" href="/map">
					<Icon icon="tabler:map" size={18} />
					{m.map()}
				</a>
			</div>
		</section>
	{:else}
		<section class="glass-panel flex flex-col gap-4 p-4 sm:p-5" aria-labelledby="home-open-title">
			<div class="flex flex-col gap-1">
				<h2 id="home-open-title" class="text-surface-50 text-lg font-bold">{m.home_open_save()}</h2>
				<p class="text-surface-400 text-sm">{m.home_open_save_hint()}</p>
			</div>
			<SaveSourcePicker compact />
		</section>
	{/if}

	<section class="flex flex-col gap-5" aria-label={m.home_all_pages()}>
		{#each nav.groups as group (group.id)}
			{@const items = tiles.filter((item) => item.group === group.id)}
			{#if items.length > 0}
				<div class="flex flex-col gap-2">
					<h2 class="text-surface-400 text-xs font-semibold tracking-wider uppercase">
						{group.label()}
					</h2>
					<div class="grid grid-cols-1 gap-2 sm:grid-cols-2 lg:grid-cols-3">
						{#each items as item (item.id)}
							{@const locked = item.needsSave && !save}
							<a
								href={nav.hrefFor(item)}
								class="home-tile"
								class:is-locked={locked}
								onclick={() => nav.onNavigate(item)}
							>
								<span class="home-tile-icon">
									<Icon icon={item.icon(nav.ctx)} size={18} />
								</span>
								<span class="flex min-w-0 flex-1 flex-col">
									<span class="flex items-center gap-2">
										<span class="text-surface-100 truncate text-sm font-semibold">
											{item.label?.()}
										</span>
										{#if locked}
											<span class="home-tile-tag">{m.home_needs_save()}</span>
										{/if}
										{#if navPrefs.isHidden(item.id)}
											<Icon
												icon="tabler:eye-off"
												size={12}
												class="text-surface-500 shrink-0"
												title={m.home_hidden_in_sidebar()}
											/>
										{/if}
									</span>
									{#if item.description}
										<span class="text-surface-400 line-clamp-2 text-xs">{item.description()}</span>
									{/if}
								</span>
							</a>
						{/each}
					</div>
				</div>
			{/if}
		{/each}
	</section>
</div>

<style>
	.home-chip {
		display: inline-flex;
		align-items: center;
		gap: 0.375rem;
		padding: 0.25rem 0.625rem;
		border-radius: 9999px;
		font-size: 0.75rem;
		font-weight: 600;
		color: var(--color-surface-200);
		border: 1px solid color-mix(in srgb, var(--color-surface-600) 60%, transparent);
		background: color-mix(in srgb, var(--color-surface-800) 70%, transparent);
	}

	.home-action {
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 0.5rem;
		min-height: 2.75rem;
		padding: 0.5rem 0.75rem;
		border-radius: 0.5rem;
		font-size: 0.875rem;
		font-weight: 600;
		color: var(--color-surface-100);
		border: 1px solid color-mix(in srgb, var(--color-surface-600) 50%, transparent);
		background: color-mix(in srgb, var(--color-surface-800) 60%, transparent);
		transition:
			border-color 150ms ease,
			background-color 150ms ease;
	}
	.home-action:hover,
	.home-action:focus-visible {
		border-color: var(--color-primary-500);
	}
	.home-action.is-primary {
		border-color: color-mix(in srgb, var(--color-primary-500) 70%, transparent);
		background: color-mix(in srgb, var(--color-primary-500) 18%, transparent);
	}

	.home-tile {
		display: flex;
		align-items: flex-start;
		gap: 0.75rem;
		min-width: 0;
		padding: 0.75rem;
		border-radius: 0.5rem;
		border: 1px solid color-mix(in srgb, var(--color-surface-700) 50%, transparent);
		background: color-mix(in srgb, var(--color-surface-900) 55%, transparent);
		transition:
			border-color 150ms ease,
			background-color 150ms ease;
	}
	.home-tile:hover,
	.home-tile:focus-visible {
		border-color: color-mix(in srgb, var(--color-primary-500) 70%, transparent);
		background: color-mix(in srgb, var(--color-surface-800) 70%, transparent);
	}
	.home-tile.is-locked .home-tile-icon {
		opacity: 0.6;
	}
	.home-tile-icon {
		display: flex;
		flex-shrink: 0;
		align-items: center;
		justify-content: center;
		width: 2.25rem;
		height: 2.25rem;
		border-radius: 0.5rem;
		color: var(--color-primary-300);
		background: color-mix(in srgb, var(--color-primary-500) 12%, transparent);
	}
	.home-tile-tag {
		flex-shrink: 0;
		padding: 0 0.375rem;
		border-radius: 9999px;
		font-size: 0.625rem;
		font-weight: 600;
		line-height: 1.125rem;
		color: var(--color-warning-300);
		background: color-mix(in srgb, var(--color-warning-500) 15%, transparent);
	}
</style>
