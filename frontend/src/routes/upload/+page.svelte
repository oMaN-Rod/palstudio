<!--
	"Open a save": the full-page version of the home dashboard's save card.
	Nothing sends anyone here any more; it stays for links and bookmarks, and
	for the current save's export actions.
-->
<script lang="ts">
	import Icon from '$lib/components/ui/icons/Icon.svelte';
	import { Card, Tooltip, Button } from '$components/ui';
	import { SaveSourcePicker } from '$components/home';
	import { MessageType } from '$types';
	import { getAppState } from '$states';
	import { send, pushProgressMessage } from '$lib/utils/websocketUtils';
	import { showBusy } from '$lib/utils/busyNavigation';
	import { openWorldOptionModal } from '$components/worldoption';
	import { setSaveTarget, getActiveDirectory } from '$lib/fs';
	import { isWebBuild } from '$lib/utils/platform';
	import { getRemoteMode } from '$lib/signal/remoteMode.svelte';
	import * as m from '$i18n/messages';

	const appState = getAppState();
	const remoteMode = getRemoteMode();

	function saveToFolder() {
		setSaveTarget('folder');
		send(MessageType.DOWNLOAD_SAVE_FILE);
	}

	async function handleDownloadSaveFile() {
		send(MessageType.DOWNLOAD_SAVE_FILE);
		await showBusy();
		pushProgressMessage(m.upload_starting_to_cook());
	}
</script>

<div class="animate-fade-in mx-auto flex min-h-full w-full max-w-2xl flex-col justify-center gap-4 px-4 py-6">
	{#if appState.saveFile}
		<Card class="w-full">
			<div class="flex flex-col gap-3 sm:flex-row">
				<div class="flex min-w-0 grow flex-col">
					<h4 class="h4">{m.current_save_file()}</h4>
					<p class="truncate"><strong>{m.file({ count: 1 })}</strong> {appState.saveFile.name}</p>
					{#if typeof appState.saveFile.size === 'number' && !isNaN(appState.saveFile.size)}
						<p>
							<strong>{m.size()}</strong>
							{(appState.saveFile.size / 1024 / 1024).toFixed(2)} MB
						</p>
					{/if}
				</div>
				<div class="flex flex-row flex-wrap gap-2 sm:flex-col">
					<Tooltip>
						<Button
							variant="primary"
							class="font-bold"
							onclick={handleDownloadSaveFile}
							disabled={remoteMode.active}
						>
							<Icon icon="tabler:download" />
							{m.download()}
						</Button>
						{#snippet popup()}
							<span>{remoteMode.active ? m.signal_remote_mode_hint() : m.download_modified_save()}</span>
						{/snippet}
					</Tooltip>
					{#if isWebBuild && getActiveDirectory().writable && !remoteMode.active}
						<Button variant="secondary" onclick={saveToFolder}>
							<Icon icon="tabler:folder-open" size={16} />
							{m.upload_save_to_folder()}
						</Button>
					{/if}
					{#if appState.saveFile.world_option_present}
						<Button variant="secondary" onclick={openWorldOptionModal}>
							<Icon icon="tabler:adjustments" size={16} />
							{m.overview_edit_world_options()}
						</Button>
					{/if}
				</div>
			</div>
		</Card>
	{/if}
	<section class="glass-panel flex flex-col gap-4 p-4 sm:p-6">
		<h1 class="text-surface-50 text-lg font-bold">{m.home_open_save()}</h1>
		<SaveSourcePicker />
	</section>
</div>
