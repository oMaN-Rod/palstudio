<!--
	Rendered by the root layout in place of a save-only page while no save is
	loaded. It never navigates: the address bar keeps the page the user asked
	for, and a save opened here comes straight back to it (busyNavigation).
	While a stored session is being reattached after a refresh it shows a
	spinner instead, so the picker never flashes before the save returns.
-->
<script lang="ts">
	import Icon from '$lib/components/ui/icons/Icon.svelte';
	import { Button, Spinner } from '$components/ui';
	import { sessionRestore } from '$states/sessionRestore.svelte';
	import { page } from '$app/state';
	import { navItems } from '$components/layout/navItems';
	import { activeNavId } from '$components/layout/navItems';
	import { getAppState } from '$states';
	import SaveSourcePicker from './SaveSourcePicker.svelte';
	import * as m from '$i18n/messages';

	const appState = getAppState();

	// The page's own nav entry names it ("Registry", "Overview", ...).
	const pageItem = $derived.by(() => {
		const id = activeNavId(page.url.pathname, {
			appState,
			desktop: false,
			expanded: true,
			titleBar: false
		});
		return navItems.find((item) => item.id === id);
	});
	const pageName = $derived(pageItem?.label?.() ?? m.nav_this_page());
</script>

{#if sessionRestore.pending}
	<div class="flex h-full w-full flex-col items-center justify-center gap-4 p-6">
		<Spinner size="size-10" />
		<p class="text-surface-300 text-sm">{m.gate_restoring()}</p>
	</div>
{:else}
	<div class="animate-fade-in flex min-h-full w-full items-start justify-center p-4 sm:items-center sm:p-6">
		<section class="glass-panel flex w-full max-w-2xl flex-col gap-5 p-5 sm:p-7" aria-labelledby="save-gate-title">
			<header class="flex items-start gap-3">
				<span class="bg-primary-500/15 text-primary-300 flex size-10 shrink-0 items-center justify-center rounded-lg">
					<Icon icon={pageItem?.icon({ appState, desktop: false, expanded: true, titleBar: false }) ?? 'tabler:file'} size={20} />
				</span>
				<div class="flex min-w-0 flex-col gap-1">
					<h1 id="save-gate-title" class="text-surface-50 text-lg font-bold sm:text-xl">
						{m.gate_title({ page: pageName })}
					</h1>
					<p class="text-surface-400 text-sm">{m.gate_body()}</p>
				</div>
			</header>

			<SaveSourcePicker />

			<footer class="border-surface-700/40 flex justify-center border-t pt-4">
				<Button variant="ghost" size="sm" href="/">
					<Icon icon="tabler:home" size={14} />
					{m.gate_back_home()}
				</Button>
			</footer>
		</section>
	</div>
{/if}
