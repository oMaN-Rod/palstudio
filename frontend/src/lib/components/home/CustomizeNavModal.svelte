<!--
	The user's control over the navigation: which pages the sidebar (and phone
	drawer) list, and which page the app opens on. Changes apply as they are
	made; hidden pages stay reachable from Home's page list and by their URL.
-->
<script lang="ts">
	import Icon from '$lib/components/ui/icons/Icon.svelte';
	import { Button, Card, Checkbox, Select } from '$components/ui';
	import { createNavModel } from '$components/layout/navModel.svelte';
	import { ALWAYS_SHOWN_NAV_IDS, navPrefs } from '$states/navPrefs.svelte';
	import { onMount } from 'svelte';
	import { focusModal } from '$utils/modalUtils';
	import * as m from '$i18n/messages';

	let { closeModal }: { closeModal: (value: unknown) => void } = $props();

	const nav = createNavModel();
	let modalContainer: HTMLDivElement;

	const tiles = $derived(nav.allTiles());
	const startOptions = $derived(
		tiles
			.filter((item) => typeof item.href === 'string')
			.map((item) => ({
				label: item.id === 'home' ? m.nav_home() : (item.label?.() ?? item.id),
				value: nav.hrefFor(item) ?? '/'
			}))
	);

	function canHide(id: string): boolean {
		return !(ALWAYS_SHOWN_NAV_IDS as readonly string[]).includes(id);
	}

	onMount(() => focusModal(modalContainer));
</script>

<div bind:this={modalContainer}>
	<Card class="modal-panel flex w-[min(40rem,calc(100vw-2rem))] flex-col gap-5">
		<header class="flex items-start justify-between gap-3">
			<div class="flex flex-col gap-1">
				<h3 class="h3">{m.customize_title()}</h3>
				<p class="text-surface-400 text-sm">{m.customize_hint()}</p>
			</div>
			<Button variant="ghost" size="icon" onclick={() => closeModal(null)} aria-label={m.close()}>
				<Icon icon="tabler:x" />
			</Button>
		</header>

		<section class="flex flex-col gap-2">
			<Select
				label={m.customize_start_page()}
				options={startOptions}
				value={navPrefs.startPage}
				onChange={(value: string | number) => (navPrefs.startPage = String(value))}
			/>
			<p class="text-surface-500 text-xs">{m.customize_start_page_hint()}</p>
		</section>

		<section class="flex flex-col gap-3">
			<h4 class="text-surface-300 text-xs font-semibold tracking-wider uppercase">
				{m.customize_show_in_sidebar()}
			</h4>
			<div class="flex max-h-[45vh] flex-col gap-4 overflow-y-auto pr-1">
				{#each nav.groups as group (group.id)}
					{@const items = tiles.filter((item) => item.group === group.id)}
					{#if items.length > 0}
						<div class="flex flex-col gap-1">
							<span class="text-surface-500 text-[11px] font-semibold tracking-wider uppercase">
								{group.label()}
							</span>
							<div class="grid grid-cols-1 gap-x-4 gap-y-1 sm:grid-cols-2">
								{#each items as item (item.id)}
									<Checkbox
										checked={!navPrefs.isHidden(item.id)}
										disabled={!canHide(item.id)}
										label={item.label?.() ?? item.id}
										onchange={(event: Event) =>
											navPrefs.setHidden(item.id, !(event.target as HTMLInputElement).checked)}
									/>
								{/each}
							</div>
						</div>
					{/if}
				{/each}
			</div>
		</section>

		<footer class="border-surface-700/40 flex flex-wrap items-center justify-between gap-2 border-t pt-4">
			<Button variant="ghost" size="sm" onclick={() => navPrefs.reset()}>
				<Icon icon="tabler:restore" size={14} />
				{m.customize_reset()}
			</Button>
			<Button variant="primary" size="sm" onclick={() => closeModal(true)} data-modal-primary>
				{m.done()}
			</Button>
		</footer>
	</Card>
</div>
