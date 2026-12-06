<script lang="ts" module>
	import { loaderStyle } from '$states/loaderStyleState.svelte';
	import { attachChilletHead, preloadChilletHead } from './chilletHead';
	// Inlined (?inline) so it paints with the first frame: no request to wait on.
	import silhouette from './chillet-silhouette.webp?inline';

	// The silhouette is set once on the root rather than per loader: it is a
	// ~7 KB data URI, and a page can show dozens of loaders.
	if (typeof document !== 'undefined') {
		document.documentElement.style.setProperty('--clh-silhouette', `url("${silhouette}")`);
	}

	// Runs once, when the app first imports the loader (the root layout does, at
	// boot): start the renderer worker and its model download right away instead
	// of on the first mount, where they would queue behind the page's own
	// imports. chilletHead.ts is small glue; the renderer and the model live in
	// the worker's own chunk.
	if (
		typeof window !== 'undefined' &&
		typeof WebGL2RenderingContext !== 'undefined' &&
		loaderStyle.current === 'chillet'
	) {
		preloadChilletHead();
	}
</script>

<script lang="ts">
	// The site-wide loading indicator: Chillet's head, cut live from the game
	// model and rendered as a hologram that fills in solid and drains away again,
	// swaying gently. Colors come only from the theme (see the probes below), so
	// it follows every theme, tone and `currentColor`.
	//
	// The head is drawn by chilletWorker.ts off the main thread (or on it, by the
	// same renderer, where a canvas can't be handed to a worker). Before that,
	// and for good without WebGL (tests, old GPUs), the loader is Chillet's
	// silhouette in CSS: the same head, baked from the model at its resting pose
	// (chillet-silhouette.webp), tinted with the theme and swept by a fill line.
	// It shows on the very first paint, so even a loader that is up for a moment
	// (a page reload) is a Chillet, never a generic spinner.
	import { onMount } from 'svelte';
	import { cn } from '$theme';

	type Tone = 'primary' | 'secondary' | 'tertiary' | 'current';

	let {
		class: className = 'size-10',
		tone = 'primary',
		label = 'Loading',
		...rest
	}: {
		class?: string;
		tone?: Tone;
		label?: string;
		[key: string]: unknown;
	} = $props();

	let canvas: HTMLCanvasElement | undefined = $state();
	let dark: HTMLElement | undefined = $state();
	let mid: HTMLElement | undefined = $state();
	let light: HTMLElement | undefined = $state();
	let ready = $state(false);

	onMount(() => {
		if (
			typeof WebGL2RenderingContext === 'undefined' ||
			typeof ResizeObserver === 'undefined' ||
			typeof IntersectionObserver === 'undefined' ||
			!canvas ||
			!dark ||
			!mid ||
			!light
		) {
			return;
		}
		const target = canvas;
		const probes: [HTMLElement, HTMLElement, HTMLElement] = [dark, mid, light];
		let detach: (() => void) | undefined;
		let gone = false;
		attachChilletHead(target, probes, () => (ready = true))
			.then((release) => {
				if (gone) release();
				else detach = release;
			})
			.catch(() => {
				// No WebGL or no model: the CSS silhouette stays.
			});
		return () => {
			gone = true;
			detach?.();
		};
	});
</script>

<span
	class={cn('chillet-loader', className)}
	data-tone={tone}
	data-ready={ready || undefined}
	role="status"
	aria-label={label}
	{...rest}
>
	<span class="clh-halo" aria-hidden="true"></span>
	<span class="clh-sil" aria-hidden="true"><span class="clh-sil-fill"></span></span>
	<canvas bind:this={canvas} class="clh-head" aria-hidden="true"></canvas>
	<span bind:this={dark} class="clh-probe clh-dark" aria-hidden="true"></span>
	<span bind:this={mid} class="clh-probe clh-mid" aria-hidden="true"></span>
	<span bind:this={light} class="clh-probe clh-light" aria-hidden="true"></span>
</span>

<style>
	.chillet-loader {
		/* The head is a duotone of these three; the glow uses the fourth. */
		--clh-dark: var(--color-primary-900);
		--clh-mid: var(--color-primary-500);
		--clh-light: var(--color-primary-200);
		--clh-glow: var(--color-primary-400);

		display: inline-block;
		position: relative;
		flex-shrink: 0;
		aspect-ratio: 1;
		container-type: inline-size;
	}

	.chillet-loader[data-tone='secondary'] {
		--clh-dark: var(--color-secondary-900);
		--clh-mid: var(--color-secondary-500);
		--clh-light: var(--color-secondary-200);
		--clh-glow: var(--color-secondary-400);
	}

	.chillet-loader[data-tone='tertiary'] {
		--clh-dark: var(--color-tertiary-900);
		--clh-mid: var(--color-tertiary-500);
		--clh-light: var(--color-tertiary-200);
		--clh-glow: var(--color-tertiary-400);
	}

	/* Follows the text color, for buttons and inline labels. */
	.chillet-loader[data-tone='current'] {
		--clh-dark: color-mix(in oklab, currentColor 40%, black);
		--clh-mid: currentColor;
		--clh-light: color-mix(in oklab, currentColor 45%, white);
		--clh-glow: currentColor;
	}

	/* Read by chilletHead.ts through getComputedStyle; never shown. */
	.clh-probe {
		display: none;
	}
	.clh-dark {
		color: var(--clh-dark);
	}
	.clh-mid {
		color: var(--clh-mid);
	}
	.clh-light {
		color: var(--clh-light);
	}

	.clh-halo {
		position: absolute;
		inset: -8%;
		border-radius: 50%;
		background: radial-gradient(
			circle,
			color-mix(in srgb, var(--clh-glow) 30%, transparent) 0%,
			color-mix(in srgb, var(--clh-glow) 10%, transparent) 40%,
			transparent 68%
		);
		animation: clh-pulse 2.8s ease-in-out infinite;
		pointer-events: none;
	}

	/* Shown until a canvas is attached, and kept as the whole loader when WebGL
	   is unavailable. The glow sits on the wrapper because a mask would clip a
	   filter on the same element. */
	.clh-sil {
		position: absolute;
		inset: 0;
		filter: drop-shadow(0 0 4cqw color-mix(in srgb, var(--clh-glow) 55%, transparent));
		transition: opacity 0.3s ease;
	}
	.clh-sil-fill {
		position: absolute;
		inset: 0;
		mask: var(--clh-silhouette) center / contain no-repeat;
		/* Bottom third solid, a bright fill line, then hologram above it; sliding
		   the 300%-tall background moves the line up the head and back. */
		background: linear-gradient(
			to top,
			var(--clh-light) 0%,
			var(--clh-mid) 30%,
			color-mix(in oklab, var(--clh-light) 70%, white) 33.3%,
			color-mix(in srgb, var(--clh-mid) 55%, transparent) 36.5%,
			color-mix(in srgb, var(--clh-mid) 40%, transparent) 100%
		);
		background-size: 100% 300%;
		animation: clh-fill 2.8s ease-in-out infinite;
	}

	.clh-head {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		opacity: 0;
		filter: drop-shadow(0 0 4cqw color-mix(in srgb, var(--clh-glow) 55%, transparent));
		transition: opacity 0.4s ease;
	}

	.chillet-loader[data-ready] .clh-sil {
		opacity: 0;
	}
	.chillet-loader[data-ready] .clh-sil-fill {
		animation: none;
	}
	.chillet-loader[data-ready] .clh-head {
		opacity: 1;
	}

	/* At button size a blurred glow and halo turn to mud. */
	@container (max-width: 24px) {
		.clh-halo {
			display: none;
		}
		.clh-head,
		.clh-sil {
			filter: none;
		}
	}

	@keyframes clh-pulse {
		0%,
		100% {
			opacity: 0.55;
			transform: scale(0.94);
		}
		50% {
			opacity: 1;
			transform: scale(1.04);
		}
	}

	@keyframes clh-fill {
		0% {
			background-position: 0 0%;
		}
		55%,
		80% {
			background-position: 0 100%;
		}
		100% {
			background-position: 0 0%;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.clh-halo {
			animation: none;
		}
		.clh-sil-fill {
			animation: none;
			background-position: 0 100%;
		}
	}
</style>
