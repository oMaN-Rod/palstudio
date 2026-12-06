<script lang="ts">
	// The site-wide loading indicator. Every caller keeps the long-standing
	// `size` API (`<Spinner size="size-8" />`); the Appearance setting picks what
	// it draws: the 3D Chillet head (ChilletLoader) or the classic spinning icon.
	import { cn } from '$theme';
	import { staticIcons } from '$types/icons';
	import { loaderStyle } from '$states/loaderStyleState.svelte';
	import ChilletLoader from './ChilletLoader.svelte';

	let {
		size = 'size-10',
		tone = 'primary',
		label = 'Loading',
		class: className = '',
		...additionalProps
	}: {
		size?: string;
		class?: string;
		label?: string;
		tone?: 'primary' | 'secondary' | 'tertiary' | 'current';
		[key: string]: unknown;
	} = $props();
</script>

{#if loaderStyle.current === 'spinner'}
	<span
		class={cn('spin-loader', size, className)}
		data-tone={tone}
		role="status"
		aria-label={label}
		{...additionalProps}
	>
		<img src={staticIcons.lamball} alt="" />
	</span>
{:else}
	<ChilletLoader class={cn(size, className)} {tone} {label} {...additionalProps} />
{/if}

<style>
	.spin-loader {
		--spin-glow: var(--color-primary-300);
		display: inline-grid;
		place-items: center;
		flex-shrink: 0;
		aspect-ratio: 1;
		border-radius: 9999px;
		filter: drop-shadow(0 0 8px color-mix(in srgb, var(--spin-glow) 30%, transparent));
		animation: spin-loader 2s linear infinite;
	}
	.spin-loader[data-tone='secondary'] {
		--spin-glow: var(--color-secondary-300);
	}
	.spin-loader[data-tone='tertiary'] {
		--spin-glow: var(--color-tertiary-300);
	}
	.spin-loader[data-tone='current'] {
		--spin-glow: currentColor;
	}
	.spin-loader img {
		width: 100%;
		height: 100%;
		object-fit: contain;
	}

	@keyframes spin-loader {
		to {
			transform: rotate(360deg);
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.spin-loader {
			animation-duration: 6s;
		}
	}
</style>
