<!--
	The render controls at the top of the map's options panel: image quality
	(how sharp each frame is), culling quality (how much 3D work each frame
	does), resolution while moving, and the switches that shape them. Shown in 2D as
	well, where image quality still sets the map's resolution.
-->
<script lang="ts">
	import { Switch } from '@skeletonlabs/skeleton-svelte';
	import * as m from '$i18n/messages';
	import {
		IMAGE_PRESETS,
		IMAGE_QUALITIES,
		MOTION_SCALES,
		type MotionScale,
		QUALITY_TIERS,
		type ImageQuality,
		type QualityTier
	} from './mapQuality';
	import {
		imageQualityDescription,
		imageQualityLabel,
		qualityDescription,
		qualityLabel
	} from './qualityLabels';
	import { mapQuality, type MapQualitySettings } from './qualityState.svelte';

	let { show3d, effectiveTier }: { show3d: boolean; effectiveTier: QualityTier } = $props();

	const settings = $derived(mapQuality.settings);
	// Anti-aliasing is fixed when the map is created; say so when the pick differs.
	const createdWithAntialias = IMAGE_PRESETS[mapQuality.settings.image].antialias;
	const antialiasPending = $derived(
		IMAGE_PRESETS[settings.image].antialias !== createdWithAntialias
	);

	type Option = string | number;

	type Toggle = {
		key: keyof MapQualitySettings;
		label: () => string;
		hint: () => string;
		only3d: boolean;
	};
	const toggles: Toggle[] = [
		{
			key: 'sharpIcons',
			label: m.map_quality_sharp_icons,
			hint: m.map_quality_sharp_icons_hint,
			only3d: false
		},
		{ key: 'fog', label: m.map_quality_fog, hint: m.map_quality_fog_hint, only3d: true },
		{ key: 'distanceBlur', label: m.map_quality_blur, hint: m.map_quality_blur_hint, only3d: true },
		{ key: 'auto', label: m.map_quality_auto, hint: m.map_quality_auto_hint, only3d: true },
		{
			key: 'showFps',
			label: m.map_quality_show_fps,
			hint: m.map_quality_show_fps_hint,
			only3d: false
		}
	];
</script>

{#snippet picker(
	label: string,
	options: readonly Option[],
	current: Option,
	name: (option: Option) => string,
	choose: (option: Option) => void,
	columns: number
)}
	<div
		class="grid gap-1"
		style="grid-template-columns: repeat({columns}, minmax(0, 1fr));"
		role="radiogroup"
		aria-label={label}
	>
		{#each options as option (option)}
			<button
				type="button"
				role="radio"
				aria-checked={current === option}
				class="quality-option"
				class:is-active={current === option}
				onclick={() => choose(option)}
			>
				{name(option)}
			</button>
		{/each}
	</div>
{/snippet}

<section class="border-surface-800 flex flex-col gap-2 border-b pb-2" aria-label={m.map_quality()}>
	<div class="flex flex-col gap-1">
		<span class="text-xs font-semibold">{m.map_image_quality()}</span>
		{@render picker(
			m.map_image_quality(),
			IMAGE_QUALITIES,
			settings.image,
			(option) => imageQualityLabel(option as ImageQuality),
			(option) => mapQuality.set('image', option as ImageQuality),
			3
		)}
		<p class="text-surface-400 text-[11px] leading-snug">
			{imageQualityDescription(settings.image)}
		</p>
		{#if antialiasPending}
			<p class="text-surface-500 text-[11px] leading-snug">{m.map_quality_antialias_pending()}</p>
		{/if}
	</div>

	{#if show3d}
		<div class="flex flex-col gap-1">
			<div class="flex items-baseline justify-between gap-2 text-xs">
				<span class="font-semibold">{m.map_culling_quality()}</span>
				{#if settings.auto && effectiveTier !== settings.tier}
					<span class="text-warning-300 text-[11px]">
						{m.map_quality_auto_now({ tier: qualityLabel(effectiveTier) })}
					</span>
				{/if}
			</div>
			{@render picker(
				m.map_culling_quality(),
				QUALITY_TIERS,
				settings.tier,
				(option) => qualityLabel(option as QualityTier),
				(option) => mapQuality.set('tier', option as QualityTier),
				3
			)}
			<p class="text-surface-400 text-[11px] leading-snug">{qualityDescription(settings.tier)}</p>
		</div>
	{/if}

	<div class="flex flex-col gap-1">
		<span class="text-xs font-semibold">{m.map_motion_resolution()}</span>
		{@render picker(
			m.map_motion_resolution(),
			MOTION_SCALES,
			settings.motionScale,
			(option) =>
				option === 1 ? m.map_motion_resolution_full() : `${Math.round(Number(option) * 100)}%`,
			(option) => mapQuality.set('motionScale', option as MotionScale),
			3
		)}
		<p class="text-surface-400 text-[11px] leading-snug">
			{settings.motionScale === 1 ? m.map_motion_resolution_off() : m.map_motion_resolution_hint()}
		</p>
	</div>

	{#each toggles as toggle (toggle.key)}
		{#if !toggle.only3d || show3d}
			<label class="flex items-center justify-between gap-1.5 py-0.5 text-xs" title={toggle.hint()}>
				<span class="flex min-w-0 flex-col">
					<span>{toggle.label()}</span>
					<span class="text-surface-500 text-[10px] leading-tight whitespace-normal"
						>{toggle.hint()}</span
					>
				</span>
				<Switch
					checked={settings[toggle.key] as boolean}
					onCheckedChange={(e: { checked: boolean }) =>
						mapQuality.set(toggle.key, e.checked as never)}
				/>
			</label>
		{/if}
	{/each}
</section>

<style>
	.quality-option {
		width: 100%;
		text-align: center;
		padding: 0.3rem 0.25rem;
		border-radius: 0.25rem;
		font-size: 0.7rem;
		font-weight: 600;
		border: 1px solid color-mix(in srgb, var(--color-surface-600) 60%, transparent);
		background: color-mix(in srgb, var(--color-surface-800) 70%, transparent);
		color: var(--color-surface-200);
		transition:
			border-color 120ms ease,
			background-color 120ms ease;
	}
	.quality-option:hover,
	.quality-option:focus-visible {
		border-color: var(--color-primary-500);
	}
	.quality-option.is-active {
		border-color: var(--color-primary-500);
		background: color-mix(in srgb, var(--color-primary-500) 25%, transparent);
		color: var(--color-surface-50);
	}
</style>
