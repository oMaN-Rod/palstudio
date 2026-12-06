<!--
	`/edit` with no player picked: the players as cards, so the next step is
	one click instead of a hunt for the dropdown. (Without a save the root
	layout shows the "open a save" gate, so this page always has one.)
-->
<script lang="ts">
	import Icon from '$lib/components/ui/icons/Icon.svelte';
	import { Spinner } from '$components/ui';
	import * as m from '$i18n/messages';
	import { c } from '$lib/utils/commonTranslations';
	import { getAppState } from '$states';

	const appState = getAppState();

	let filter = $state('');

	const players = $derived(
		appState.playerSummariesArray
			.filter((player) => player.nickname.toLowerCase().includes(filter.trim().toLowerCase()))
			.sort((a, b) => (b.level ?? 0) - (a.level ?? 0) || a.nickname.localeCompare(b.nickname))
	);
	const guildName = (id?: string) => (id ? appState.guildSummaries?.[id]?.name : undefined);
</script>

<div class="animate-fade-in mx-auto flex w-full max-w-5xl flex-col gap-4 p-4">
	<header class="flex flex-wrap items-center justify-between gap-3">
		<h2 class="text-surface-100 flex items-center gap-2 text-lg font-bold">
			<Icon icon="tabler:users" class="text-secondary-400" size={20} />
			{m.select_entity_to_edit({ entity: c.player })}
		</h2>
		{#if appState.playerSummariesArray.length > 6}
			<input
				type="search"
				class="input w-full sm:w-64"
				placeholder={m.edit_filter_players()}
				aria-label={m.edit_filter_players()}
				bind:value={filter}
			/>
		{/if}
	</header>

	{#if appState.loadingPlayer}
		<div class="flex h-40 items-center justify-center"><Spinner size="size-10" /></div>
	{:else if appState.playerSummariesArray.length === 0}
		<p class="text-surface-400 py-10 text-center text-sm">{m.edit_no_players()}</p>
	{:else}
		<div class="grid grid-cols-1 gap-2 sm:grid-cols-2 lg:grid-cols-3">
			{#each players as player (player.uid)}
				<button
					type="button"
					class="player-card"
					onclick={() => appState.selectPlayerLazy(player.uid, 'edit')}
				>
					<span class="player-level" title={m.level()}>{player.level ?? '–'}</span>
					<span class="flex min-w-0 flex-1 flex-col text-left">
						<span class="text-surface-50 truncate text-sm font-semibold">{player.nickname}</span>
						<span class="text-surface-400 truncate text-xs">
							{player.pal_count}
							{m.pal({ count: player.pal_count })}
							{#if guildName(player.guild_id)}· {guildName(player.guild_id)}{/if}
						</span>
					</span>
					<Icon icon="tabler:chevron-right" size={16} class="text-surface-500 shrink-0" />
				</button>
			{/each}
		</div>
	{/if}
</div>

<style>
	.player-card {
		display: flex;
		align-items: center;
		gap: 0.75rem;
		min-width: 0;
		padding: 0.625rem 0.75rem;
		border-radius: 0.5rem;
		border: 1px solid color-mix(in srgb, var(--color-surface-700) 50%, transparent);
		background: color-mix(in srgb, var(--color-surface-900) 55%, transparent);
		transition: border-color 150ms ease;
	}
	.player-card:hover,
	.player-card:focus-visible {
		border-color: color-mix(in srgb, var(--color-primary-500) 70%, transparent);
	}
	.player-level {
		display: flex;
		flex-shrink: 0;
		align-items: center;
		justify-content: center;
		min-width: 2.25rem;
		height: 2.25rem;
		padding: 0 0.25rem;
		border-radius: 0.5rem;
		font-size: 0.875rem;
		font-weight: 700;
		color: var(--color-primary-200);
		background: color-mix(in srgb, var(--color-primary-500) 15%, transparent);
	}
</style>
