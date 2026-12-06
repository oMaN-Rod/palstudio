<script lang="ts">
	import { getAppState } from '$states';
	import { browser } from '$app/environment';
	import { isWebBuild } from '$lib/utils/platform';
	import { homeView, isPublicShell } from '$lib/utils/shellRoutes';
	import { getRemoteMode } from '$lib/signal/remoteMode.svelte';
	import {
		Hero,
		MapAdvantage,
		Signal,
		Values,
		Features,
		HowItWorks,
		DesktopApp,
		Faq,
		Cta
	} from '$components/landing';
	import { HomeDashboard } from '$components/home';
	import { hasRecent } from '$lib/fs';
	import { startSaveLoad } from '$lib/data/loadSave';
	import { showBusy, leaveBusy } from '$lib/utils/busyNavigation';
	import { restoreMostRecent } from '$lib/fs';
	import { sendBytes, pushProgressMessage } from '$lib/utils/websocketUtils';
	import { getToastState } from '$states';
	import { MessageType } from '$types';
	import * as m from '$i18n/messages';
	import { Seo, faqPageSchema, webApplicationSchema } from '$lib/components/seo';
	import { faqEntries } from '$components/landing/Faq.svelte';

	const appState = getAppState();
	const toast = getToastState();
	const remoteMode = getRemoteMode();

	// `/` never redirects by itself. The public web build without a save shows
	// the marketing landing (palstudio.app's front door); everything else is
	// the home dashboard.
	const view = $derived(
		homeView(isPublicShell(isWebBuild, appState.saveFile, remoteMode.active))
	);

	let resumeName = $state<string | null>(null);
	$effect(() => {
		if (view === 'landing') hasRecent().then((r) => (resumeName = r?.worldName ?? null));
	});

	async function resume() {
		await showBusy();
		appState.resetState();
		pushProgressMessage(m.upload_restoring());
		const r = await restoreMostRecent((bytes) => sendBytes(MessageType.LOAD_ZIP_FILE, bytes));
		if (!r.restored) {
			await leaveBusy('/');
			toast.add(
				r.needsPermission ? m.upload_reconnect_folder() : m.upload_restore_failed(),
				m.toast_heads_up(),
				'warning'
			);
		}
	}
</script>

<Seo
	pathname="/"
	title={m.landing_meta_title()}
	description={m.landing_meta_description()}
	ogTitle={m.landing_og_title()}
	ogDescription={m.landing_og_description()}
	structuredData={[webApplicationSchema(), faqPageSchema(faqEntries())]}
/>

{#snippet landing()}
	<main class="landing-page animate-fade-in flex w-full flex-col items-center">
		<Hero onLoad={startSaveLoad} onResume={resume} {resumeName} />
		<MapAdvantage />
		<Signal />
		<Values />
		<Features />
		<HowItWorks />
		<DesktopApp />
		<Faq />
		<Cta />
	</main>
{/snippet}

{#if !browser}
	<!-- Prerender: only the web build's front door is baked into HTML. The
	     desktop and server builds render nothing here, so their first paint
	     is not a marketing page that vanishes on hydration. -->
	{#if isWebBuild}
		{@render landing()}
	{/if}
{:else if view === 'landing'}
	{@render landing()}
{:else}
	<HomeDashboard />
{/if}

<style>
	.landing-page {
		position: relative;
		overflow-x: clip;
		background:
			radial-gradient(
				900px 500px at 15% 15%,
				color-mix(in srgb, var(--color-primary-500) 6%, transparent),
				transparent 70%
			),
			radial-gradient(
				800px 500px at 85% 50%,
				color-mix(in srgb, var(--color-secondary-500) 5%, transparent),
				transparent 72%
			),
			radial-gradient(
				700px 400px at 50% 85%,
				color-mix(in srgb, var(--color-tertiary-500) 5%, transparent),
				transparent 70%
			);
		background-attachment: fixed;
	}
</style>
