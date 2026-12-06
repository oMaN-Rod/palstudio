<script lang="ts">
	// The site-wide loading indicator: every caller keeps the long-standing
	// `size` API (`<Spinner size="size-8" />`) and gets the Chillet loader.
	import { cn } from '$theme';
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

<ChilletLoader class={cn(size, className)} {tone} {label} {...additionalProps} />
