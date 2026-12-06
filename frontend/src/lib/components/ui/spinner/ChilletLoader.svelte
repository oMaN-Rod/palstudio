<script lang="ts">
	// The site-wide loading indicator: Chillet's head, cut live from the game
	// model and rendered as a hologram that fills in solid and drains away again,
	// swaying gently. Colors come only from the theme (see the probes below), so
	// it follows every theme, tone and `currentColor`.
	//
	// The renderer (chilletHead.ts, three.js) is imported on first mount. Until it
	// has drawn a frame, or for good if WebGL or the model is unavailable (tests,
	// old GPUs), the loader is a CSS-only ring in the same colors.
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
		import('./chilletHead')
			.then(({ attachChilletHead }) => attachChilletHead(target, probes, () => (ready = true)))
			.then((release) => {
				if (gone) release();
				else detach = release;
			})
			.catch(() => {
				// No WebGL or no model: the CSS ring stays.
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
	<span class="clh-ring" aria-hidden="true"></span>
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

	/* Shown until the head has drawn its first frame, and kept as the whole
	   loader when WebGL is unavailable. */
	.clh-ring {
		position: absolute;
		inset: 14%;
		border-radius: 50%;
		background: conic-gradient(
			from 0deg,
			transparent 0 15%,
			var(--clh-mid) 60%,
			var(--clh-light) 100%
		);
		mask: radial-gradient(
			farthest-side,
			transparent calc(100% - max(2px, 9cqw)),
			#000 calc(100% - max(2px, 9cqw) + 1px)
		);
		animation: clh-spin 0.9s linear infinite;
		transition: opacity 0.3s ease;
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

	.chillet-loader[data-ready] .clh-ring {
		opacity: 0;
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
		.clh-head {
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

	@keyframes clh-spin {
		to {
			transform: rotate(360deg);
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.clh-halo {
			animation: none;
		}
		.clh-ring {
			animation-duration: 3s;
		}
	}
</style>
