<script lang="ts">
	// Hidden test bench for the Chillet loading icon (/loadingpreview). Not linked
	// from the navigation, kept out of the sitemap, and marked noindex. Use it to
	// check the loader in every theme, tone and size, and to step through the
	// animation frame by frame.
	import { Seo } from '$lib/components/seo';
	import { Button, Loading } from '$components/ui';
	import Spinner from '$lib/components/ui/spinner/Spinner.svelte';
	import { CHILLET_CYCLE_MS, chilletClock } from '$lib/components/ui/spinner/chilletClock';
	import { loaderStyle } from '$lib/states/loaderStyleState.svelte';
	import { themeOptions } from '$lib/states/themeState.svelte';

	type Tone = 'primary' | 'secondary' | 'tertiary' | 'current';

	const sizes = ['size-4', 'size-6', 'size-8', 'size-12', 'size-16', 'size-24', 'size-32'];
	const tones: Tone[] = ['primary', 'secondary', 'tertiary', 'current'];

	// '' previews in the app's own current theme.
	let previewTheme = $state('');
	let tone = $state<Tone>('primary');
	let customSize = $state(160);
	let paused = $state(false);
	let scrubMs = $state(0);
	let showOverlay = $state(true);
	let stage: HTMLElement | undefined = $state();

	// Pausing freezes every loader at the scrubbed point of the cycle: the head
	// through its shared clock, the CSS halo through the Web Animations API.
	$effect(() => {
		chilletClock.frozenAt = paused ? scrubMs : null;
		return () => (chilletClock.frozenAt = null);
	});
	$effect(() => {
		if (!stage) return;
		const animations = stage.getAnimations({ subtree: true });
		for (const animation of animations) {
			if (paused) {
				animation.pause();
				animation.currentTime = scrubMs;
			} else {
				animation.play();
			}
		}
	});
</script>

<Seo
	pathname="/loadingpreview"
	title="Loading icon preview"
	description="Test bench for the PalStudio loading icon."
	noindex
/>

<div class="flex h-full w-full flex-col gap-4 overflow-y-auto p-4">
	<header class="flex flex-wrap items-end gap-4">
		<div class="mr-auto">
			<h1 class="h3">Loading icon preview</h1>
			<p class="text-surface-400 text-sm">
				Hidden test page for the Chillet loader (head rendered live from the game model).
			</p>
		</div>

		<label class="flex flex-col gap-1 text-xs">
			Theme
			<select class="select w-40" bind:value={previewTheme}>
				<option value="">Current app theme</option>
				{#each themeOptions as option (option.value)}
					<option value={option.value}>{option.label}</option>
				{/each}
			</select>
		</label>

		<label class="flex flex-col gap-1 text-xs">
			Tone
			<select class="select w-32" bind:value={tone}>
				{#each tones as t (t)}<option value={t}>{t}</option>{/each}
			</select>
		</label>

		<label class="flex flex-col gap-1 text-xs">
			Size: {customSize}px
			<input type="range" min="12" max="320" bind:value={customSize} class="w-40" />
		</label>

		<label class="flex items-center gap-2 text-xs">
			<input type="checkbox" class="checkbox" bind:checked={paused} />
			Pause
		</label>

		<label class="flex flex-col gap-1 text-xs">
			Frame: {(scrubMs / 1000).toFixed(2)}s
			<input
				type="range"
				min="0"
				max={CHILLET_CYCLE_MS}
				step="20"
				bind:value={scrubMs}
				oninput={() => (paused = true)}
				class="w-48"
			/>
		</label>

		<label class="flex items-center gap-2 text-xs">
			<input
				type="checkbox"
				class="checkbox"
				checked={loaderStyle.current === 'spinner'}
				onchange={(e) => (loaderStyle.current = e.currentTarget.checked ? 'spinner' : 'chillet')}
			/>
			Spinning icon
		</label>

		<label class="flex items-center gap-2 text-xs">
			<input type="checkbox" class="checkbox" bind:checked={showOverlay} />
			Overlay
		</label>
	</header>

	<div
		bind:this={stage}
		data-theme={previewTheme || undefined}
		class="bg-surface-950 text-surface-50 flex flex-col gap-6 rounded-lg p-6"
	>
		<section class="flex min-h-80 items-center justify-center">
			<Spinner size="" {tone} style="width: {customSize}px; height: {customSize}px;" />
		</section>

		<section class="flex flex-col gap-2">
			<h2 class="text-surface-400 text-xs tracking-widest uppercase">Every size</h2>
			<div class="flex flex-wrap items-end gap-6">
				{#each sizes as size (size)}
					<div class="flex flex-col items-center gap-2">
						<Spinner {size} {tone} />
						<code class="text-surface-500 text-[10px]">{size}</code>
					</div>
				{/each}
			</div>
		</section>

		<section class="flex flex-col gap-2">
			<h2 class="text-surface-400 text-xs tracking-widest uppercase">Every tone</h2>
			<div class="flex flex-wrap items-end gap-6">
				{#each tones as t (t)}
					<div class="text-primary-300 flex flex-col items-center gap-2">
						<Spinner size="size-16" tone={t} />
						<code class="text-surface-500 text-[10px]">{t}</code>
					</div>
				{/each}
			</div>
		</section>

		<section class="flex flex-col gap-2">
			<h2 class="text-surface-400 text-xs tracking-widest uppercase">In buttons</h2>
			<div class="flex flex-wrap gap-3">
				<Button loading variant="primary">Saving</Button>
				<Button loading variant="secondary">Loading</Button>
				<Button loading>Working</Button>
			</div>
		</section>

		{#if showOverlay}
			<section class="flex flex-col gap-2">
				<h2 class="text-surface-400 text-xs tracking-widest uppercase">Full-screen overlay</h2>
				<div class="border-surface-800 relative h-96 overflow-hidden rounded-lg border">
					<Loading label="Loading map" icon="tabler:map" iconSize={22} />
				</div>
			</section>
		{/if}
	</div>
</div>
