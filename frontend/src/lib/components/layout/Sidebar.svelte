<script lang="ts">
	import Icon from '$lib/components/ui/icons/Icon.svelte';
	import * as m from '$i18n/messages';
	import { persistedState } from 'svelte-persisted-state';
	import { createNavModel } from './navModel.svelte';
	import { navItems, type NavAction, type NavItem } from './navItems';

	let expanded = persistedState('navbar.expanded', false);
	const nav = createNavModel({ expanded: () => expanded.current });
	const ctx = $derived(nav.ctx);
	const activeTile = $derived(nav.activeTile);
	const menuItem = navItems.find((item) => item.id === 'menu')!;
	const actionItems = $derived(nav.actionItems());

	function runAction(action: NavAction): void {
		if (action === 'toggle-expanded') expanded.current = !expanded.current;
		else nav.runAction(action);
	}

	function handleNavigate(item: NavItem): void {
		if (item.action) runAction(item.action);
		else nav.onNavigate(item);
	}
</script>

{#snippet actionButton(item: NavItem)}
	<button
		class="nav-link nav-link-inactive w-full text-left"
		data-testid="nav-action-{item.id}"
		title={(item.title ?? item.label)?.()}
		aria-label={(item.title ?? item.label)?.()}
		onclick={() => runAction(item.action!)}
	>
		<Icon icon={item.icon(ctx)} class="h-4 w-4 flex-shrink-0" />
		<span class="sidebar-label truncate">{item.label?.()}</span>
	</button>
{/snippet}

<aside class="sidebar flex flex-col" class:collapsed={!expanded.current}>
	<nav class="flex-1 overflow-y-auto py-2">
		{#each nav.groups as group (group.id)}
			{@const tiles = nav.tilesForGroup(group.id)}
			{#if tiles.length > 0}
				<div class="nav-group-label">{group.label()}</div>
				{#each tiles as item (item.id)}
					{@const badge = item.badge?.(ctx) ?? null}
					<a
						href={nav.hrefFor(item)}
						class="nav-link nav-link-{item.id === activeTile ? 'active' : 'inactive'}"
						title={(item.title ?? item.label)?.()}
						onclick={() => handleNavigate(item)}
					>
						<span class="relative shrink-0">
							<Icon icon={item.icon(ctx)} class="h-4 w-4" />
							{#if badge}
								<span
									class="absolute -top-0.5 -right-0.5 h-1.5 w-1.5 rounded-full {badge === 'remote'
										? 'bg-secondary-400'
										: 'bg-success-400'}"
									title={badge === 'remote'
										? m.signal_remote_mode_chip()
										: badge === 'connected'
											? m.signal_connected_heading()
											: m.signal_nav_armed_indicator_title()}
								></span>
							{/if}
						</span>
						<span class="sidebar-label truncate">{item.label?.()}</span>
					</a>
				{/each}
			{/if}
		{/each}
	</nav>

	<div class="border-surface-700/30 border-t py-2">
		<div class="flex justify-center">
			{@render actionButton(menuItem)}
		</div>
		{#each actionItems as item (item.id)}
			<div class="flex justify-center">
				{@render actionButton(item)}
			</div>
		{/each}
	</div>
</aside>
