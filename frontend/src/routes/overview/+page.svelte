<script lang="ts">
	import Icon from '$lib/components/ui/icons/Icon.svelte';
	import { PUBLIC_DESKTOP_MODE } from '$env/static/public';
	import { getAppState, getModalState, getOverviewState, overviewViewMode } from '$states';
	import { Button, Spinner } from '$components/ui';
	import { TextInputModal } from '$components/modals';
	import { openWorldOptionModal } from '$components/worldoption';
	import { send, pushProgressMessage } from '$lib/utils/websocketUtils';
	import { showBusy } from '$lib/utils/busyNavigation';
	import { getRemoteMode } from '$lib/signal/remoteMode.svelte';
	import { MessageType } from '$types';
	import { untrack } from 'svelte';
	import { cn } from '$theme';
	import * as m from '$i18n/messages';
	import { c } from '$lib/utils/commonTranslations';
	import OverviewTile from './components/OverviewTile.svelte';
	import NeedsReviewCard from './components/NeedsReviewCard.svelte';
	import DpsScanNotice from './components/DpsScanNotice.svelte';
	import TraitsCard from './components/TraitsCard.svelte';
	import CompositionCard from './components/CompositionCard.svelte';
	import FunCard from './components/FunCard.svelte';
	import TopSpeciesCard from './components/TopSpeciesCard.svelte';
	import TopPlayersCard from './components/TopPlayersCard.svelte';

	const appState = getAppState();
	const modal = getModalState();
	const overviewState = getOverviewState();
	const remoteMode = getRemoteMode();
	const isDesktopMode = PUBLIC_DESKTOP_MODE === 'true';

	const viewMode = overviewViewMode;

	function formatBytes(bytes?: number): string {
		if (!bytes) return '—';
		const units = ['B', 'KB', 'MB', 'GB'];
		const index = Math.min(units.length - 1, Math.floor(Math.log(bytes) / Math.log(1024)));
		return `${(bytes / 1024 ** index).toFixed(index === 0 ? 0 : 1)} ${units[index]}`;
	}

	async function handleEditWorldName() {
		// @ts-ignore
		const result = await modal.showModal<string>(TextInputModal, {
			title: m.edit_entity({ entity: m.world_name() }),
			value: appState.saveFile!.world_name
		});
		if (!result) return;
		appState.saveFile!.world_name = result;
		send(MessageType.RENAME_WORLD, result);
	}

	// The backend owns the write: on desktop it picks a path and saves the file
	// itself, because the webview ignores <a download>. Web mode still gets a
	// browser download, just routed through the same export frame.
	function exportJson() {
		if (!overviewState.stats) return;
		const world = appState.saveFile?.world_name ?? 'world';
		const stamp = new Date().toISOString().replace(/[:.]/g, '-');
		send(MessageType.EXPORT_OVERVIEW_STATS, { file_name: `overview_${world}_${stamp}.json` });
	}

	async function handleDownloadSaveFile() {
		send(MessageType.DOWNLOAD_SAVE_FILE);
		await showBusy();
		pushProgressMessage(m.upload_starting_to_cook());
	}

	// The stats are computed on demand and cached per session; fetch whenever a
	// save is present so the minimal view's tiles carry real numbers (the
	// expanded dashboard renders instantly when toggled). Drop the cache once
	// the save goes away (eject / session loss). untrack keeps the effect
	// keyed on the saveFile reference alone — the stats writes inside load()
	// must not re-trigger it, or every response refetches in a loop.
	$effect(() => {
		if (appState.saveFile) {
			untrack(() => overviewState.load());
		} else if (overviewState.stats || overviewState.error) {
			overviewState.reset();
		}
	});

	// Same sub-tab treatment as the breeding/tools pages so the toggle reads as
	// one control family across the app.
	function tabPill(active: boolean) {
		return cn(
			'rounded-sm px-3.5 py-1.5 text-xs font-medium transition-all',
			active
				? 'bg-surface-800 text-surface-50 border-surface-600/60 border shadow-sm'
				: 'text-surface-400 hover:bg-surface-800/60 hover:text-surface-200 border border-transparent'
		);
	}

	const stats = $derived(overviewState.stats);
</script>

<div class="animate-fade-in min-h-[calc(100vh-var(--titlebar-h))] w-full">
	<div class="mx-auto flex w-full max-w-6xl flex-col gap-6 px-4 py-6 sm:px-6 lg:py-8">
		{#if appState.saveFile}
			<!-- ── Loaded save: the overview dashboard ── -->
			<header class="glass-panel flex flex-wrap items-center justify-between gap-4 p-4">
				<div class="flex min-w-0 flex-col items-start gap-1">
					<h1 class="heading-gradient text-2xl font-extrabold tracking-tight sm:text-3xl">
						{m.overview()}
					</h1>
					<button
						type="button"
						class="text-surface-100 hover:text-secondary-400 max-w-full truncate text-left text-sm font-semibold transition-colors"
						onclick={handleEditWorldName}
						title={m.edit_entity({ entity: m.world_name() })}
					>
						{appState.saveFile.world_name}
					</button>
					<span class="text-surface-500 text-xs">
						{appState.saveFile.type === 'gamepass' ? m.xbox_game_pass() : m.steam()}
						· {formatBytes(appState.saveFile.size)}
					</span>
				</div>
				<div class="flex flex-col items-end gap-2">
					<!-- Action row, top right -->
					<div class="flex flex-wrap items-center justify-end gap-2">
						{#if appState.saveFile.world_option_present}
							<Button variant="outline" size="sm" onclick={openWorldOptionModal}>
								<Icon icon="tabler:adjustments" size={14} />
								{m.overview_edit_world_options()}
							</Button>
						{/if}
						{#if isDesktopMode}
							<Button
								variant="outline"
								size="sm"
								onclick={() =>
									appState.writeSave().catch((error) => {
										console.error('Error writing save:', error);
									})}
							>
								<Icon icon="tabler:device-floppy" size={14} />
								{c.save}
							</Button>
						{:else}
							<Button
								variant="outline"
								size="sm"
								onclick={handleDownloadSaveFile}
								disabled={remoteMode.active}
								title={remoteMode.active ? m.signal_remote_mode_hint() : undefined}
							>
								<Icon icon="tabler:download" size={14} />
								{m.download()}
							</Button>
						{/if}
						<Button variant="outline" size="sm" onclick={exportJson} disabled={!stats}>
							<Icon icon="tabler:braces" size={14} />
							{m.overview_export_json()}
						</Button>
						<Button
							variant="outline"
							size="sm"
							onclick={() => overviewState.load(true)}
							disabled={overviewState.loading}
						>
							{#if overviewState.loading}
								<Spinner size="size-3.5" tone="current" />
							{:else}
								<Icon icon="tabler:refresh" size={14} />
							{/if}
							{m.overview_refresh()}
						</Button>
					</div>
					<!-- View-mode slider, beneath the actions -->
					<div
						class="border-surface-700/60 bg-surface-900/60 flex items-center gap-0.5 rounded-md border p-1"
						role="group"
						aria-label={m.overview()}
					>
						<button
							type="button"
							class={tabPill(viewMode.current === 'minimal')}
							onclick={() => (viewMode.current = 'minimal')}
						>
							{m.overview_view_minimal()}
						</button>
						<button
							type="button"
							class={tabPill(viewMode.current === 'expanded')}
							onclick={() => (viewMode.current = 'expanded')}
						>
							{m.overview_view_expanded()}
						</button>
					</div>
				</div>
			</header>

			{#if viewMode.current === 'minimal'}
				<!-- ── Minimal view: summary tiles + highlights, PalSavTools-style ── -->
				{#if overviewState.loading && !stats}
					<div class="flex h-64 items-center justify-center">
						<Spinner size="size-12" />
					</div>
				{:else if overviewState.error && !stats}
					<div
						class="border-error-500/40 bg-error-500/10 text-error-300 rounded-md border p-4 text-sm"
					>
						{overviewState.error}
					</div>
				{:else if stats}
					<section aria-label={m.overview_world_summary()}>
						<div class="grid grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-5">
							<OverviewTile
								label={c.guilds}
								value={stats.totals.guilds}
								icon="tabler:building-community"
							/>
							<OverviewTile label={c.players} value={stats.totals.players} icon="tabler:users" />
							<OverviewTile label={c.bases} value={stats.totals.bases} icon="tabler:map-pin" />
							<OverviewTile
								label={m.overview_containers()}
								value={stats.totals.containers}
								icon="tabler:box"
							/>
							<OverviewTile
								label={c.pals}
								value={stats.totals.pals}
								icon="tabler:sparkles"
								accent="text-secondary-400"
							/>
						</div>
					</section>

					<!-- Highlights: traits & conditions at a glance -->
					<section aria-label={m.overview_traits()} class="flex flex-col gap-3">
						<h2 class="text-surface-400 text-xs font-semibold tracking-wider uppercase">
							{m.overview_traits()} & {m.overview_conditions()}
						</h2>
						<TraitsCard traits={stats.traits} condition={stats.condition} />
					</section>

					<FunCard {stats} />

					<!-- Top species & players -->
					<div class="grid grid-cols-1 gap-6 lg:grid-cols-2">
						<TopSpeciesCard species={stats.top_species} />
						<TopPlayersCard players={stats.top_players} />
					</div>
				{:else}
					<div class="flex h-64 items-center justify-center">
						<Spinner size="size-12" />
					</div>
				{/if}
			{:else if overviewState.loading && !stats}
				<div class="flex h-64 items-center justify-center">
					<Spinner size="size-12" />
				</div>
			{:else if overviewState.error && !stats}
				<div
					class="border-error-500/40 bg-error-500/10 text-error-300 rounded-md border p-4 text-sm"
				>
					{overviewState.error}
				</div>
			{:else if stats}
				<!-- ── Expanded view: the full dashboard ── -->

				<!-- World summary + extended totals -->
				<section aria-label={m.overview_world_summary()} class="flex flex-col gap-3">
					<h2 class="text-surface-400 text-xs font-semibold tracking-wider uppercase">
						{m.overview_world_summary()}
					</h2>
					<div class="grid grid-cols-2 gap-3 sm:grid-cols-4">
						<OverviewTile
							label={c.guilds}
							value={stats.totals.guilds}
							icon="tabler:building-community"
						/>
						<OverviewTile label={c.players} value={stats.totals.players} icon="tabler:users" />
						<OverviewTile label={c.bases} value={stats.totals.bases} icon="tabler:map-pin" />
						<OverviewTile
							label={m.overview_containers()}
							value={stats.totals.containers}
							icon="tabler:box"
						/>
						<OverviewTile
							label={c.pals}
							value={stats.totals.pals}
							icon="tabler:sparkles"
							accent="text-secondary-400"
						/>
						<OverviewTile
							label={m.overview_creature_pals()}
							value={stats.totals.creature_pals}
							icon="tabler:sparkles"
						/>
						<OverviewTile
							label={m.overview_human_npcs()}
							value={stats.totals.human_npcs}
							icon="tabler:users"
							accent="text-tertiary-400"
						/>
						<OverviewTile
							label={m.overview_species()}
							value={stats.totals.species}
							icon="tabler:diamond"
							accent="text-tertiary-400"
						/>
					</div>
				</section>

				<!-- Pals needing review -->
				{#if stats.anomalies.pal_count > 0}
					<NeedsReviewCard anomalies={stats.anomalies} players={stats.top_players} />
				{/if}
				{#if stats.dps_pending_players > 0}
					<DpsScanNotice pending={stats.dps_pending_players} />
				{/if}

				<!-- Traits & conditions -->
				<section aria-label={m.overview_traits()} class="flex flex-col gap-3">
					<h2 class="text-surface-400 text-xs font-semibold tracking-wider uppercase">
						{m.overview_traits()} & {m.overview_conditions()}
					</h2>
					<TraitsCard traits={stats.traits} condition={stats.condition} />
				</section>

				<!-- Pal composition -->
				<CompositionCard composition={stats.composition} />

				<FunCard {stats} />
				<!-- Top species & players -->
				<div class="grid grid-cols-1 gap-6 lg:grid-cols-2">
					<TopSpeciesCard species={stats.top_species} />
					<TopPlayersCard players={stats.top_players} />
				</div>

				{#if stats.anomalies.pal_count === 0}
					<div
						class="border-success-500/40 bg-success-500/10 text-success-300 flex items-center justify-center gap-2 rounded-md border px-4 py-4 text-sm font-medium"
					>
						<Icon icon="tabler:shield-check" size={18} />
						{m.overview_no_flagged()}
					</div>
				{/if}
			{:else}
				<div class="flex h-64 items-center justify-center">
					<Spinner size="size-12" />
				</div>
			{/if}
		{/if}
	</div>
</div>
