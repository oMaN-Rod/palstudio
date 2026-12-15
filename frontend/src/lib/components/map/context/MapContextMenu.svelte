<script lang="ts">
	import Icon from '$lib/components/ui/icons/Icon.svelte';
	import { onMount } from 'svelte';
	import type { MenuEntry, MenuSection } from './contextMenuModel';

	let {
		sections,
		x,
		y,
		onClose
	}: {
		sections: MenuSection[];
		x: number;
		y: number;
		onClose: () => void;
	} = $props();

	let menuEl: HTMLDivElement | null = $state(null);
	let left = $state(0);
	let top = $state(0);
	let openSubmenu = $state<string | null>(null);
	let submenuLeft = $state(false);

	// Clamped inside the map container so a click near an edge never opens off-screen.
	$effect(() => {
		const el = menuEl;
		if (!el) return;
		const parent = el.offsetParent as HTMLElement | null;
		const maxW = parent?.clientWidth ?? window.innerWidth;
		const maxH = parent?.clientHeight ?? window.innerHeight;
		left = Math.max(4, Math.min(x, maxW - el.offsetWidth - 4));
		top = Math.max(4, Math.min(y, maxH - el.offsetHeight - 4));
		submenuLeft = left + el.offsetWidth + 240 > maxW;
	});

	function activate(entry: MenuEntry) {
		if (entry.disabled) return;
		if (entry.children) {
			openSubmenu = openSubmenu === entry.id ? null : entry.id;
			return;
		}
		onClose();
		entry.run?.();
	}

	onMount(() => {
		const onPointer = (e: PointerEvent) => {
			if (menuEl && !menuEl.contains(e.target as Node)) onClose();
		};
		const onKey = (e: KeyboardEvent) => {
			if (e.key === 'Escape') onClose();
		};
		// Next tick: the pointerdown that opened the menu must not also close it.
		const timer = setTimeout(() => window.addEventListener('pointerdown', onPointer, true));
		window.addEventListener('keydown', onKey);
		return () => {
			clearTimeout(timer);
			window.removeEventListener('pointerdown', onPointer, true);
			window.removeEventListener('keydown', onKey);
		};
	});
</script>

{#snippet entryButton(entry: MenuEntry)}
	<button
		type="button"
		role="menuitem"
		disabled={entry.disabled}
		aria-haspopup={entry.children ? 'menu' : undefined}
		aria-expanded={entry.children ? openSubmenu === entry.id : undefined}
		class="flex w-full items-center gap-2.5 px-3 py-1.5 text-left text-sm transition-colors
			disabled:cursor-not-allowed disabled:opacity-40
			{entry.danger
			? 'text-error-400 hover:bg-error-500/15'
			: 'text-surface-100 hover:bg-primary-500/15'}"
		onclick={() => activate(entry)}
		onpointerenter={() => {
			if (entry.children && !entry.disabled) openSubmenu = entry.id;
		}}
	>
		<span class="flex h-4 w-4 shrink-0 items-center justify-center">
			{#if entry.icon}<Icon icon={entry.icon} size={15} />{/if}
		</span>
		<span class="flex min-w-0 flex-1 flex-col">
			<span class="truncate">{entry.label}</span>
			{#if entry.hint}
				<span class="text-surface-400 truncate text-[11px] leading-tight">{entry.hint}</span>
			{/if}
		</span>
		{#if entry.children}
			<Icon icon="tabler:chevron-right" size={14} class="text-surface-400" />
		{/if}
	</button>
{/snippet}

<div
	bind:this={menuEl}
	role="menu"
	tabindex="-1"
	class="bg-surface-900/97 border-surface-700 absolute z-[1200] w-60 rounded-lg border py-1 shadow-2xl backdrop-blur"
	style:left="{left}px"
	style:top="{top}px"
	oncontextmenu={(e) => e.preventDefault()}
>
	{#each sections as section, i (i)}
		{#if i > 0}<div class="bg-surface-700/60 mx-2 my-1 h-px"></div>{/if}
		{#if section.title}
			<div class="text-surface-400 truncate px-3 pt-1 pb-0.5 text-[11px] font-semibold uppercase tracking-wide">
				{section.title}
			</div>
		{/if}
		{#each section.entries as entry (entry.id)}
			<div class="relative">
				{@render entryButton(entry)}
				{#if entry.children && openSubmenu === entry.id}
					<div
						role="menu"
						tabindex="-1"
						class="bg-surface-900/97 border-surface-700 absolute top-0 max-h-80 w-56 overflow-y-auto rounded-lg border py-1 shadow-2xl
							{submenuLeft ? 'right-full mr-1' : 'left-full ml-1'}"
					>
						{#each entry.children as child (child.id)}
							{@render entryButton(child)}
						{/each}
					</div>
				{/if}
			</div>
		{/each}
	{/each}
</div>
