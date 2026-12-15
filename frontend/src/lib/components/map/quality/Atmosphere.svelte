<script lang="ts">
	import type { Map } from 'maplibre-gl';
	import { QUALITY_PRESETS, distanceBlurBand, type QualityTier } from './mapQuality';
	import { SCENERY_FOG_COLOR } from '../scene/scenery/sceneryMaterial';
	let {
		map,
		show3d,
		fog,
		blur,
		effectiveTier,
		pitch
	}: {
		map?: Map | null;
		show3d: boolean;
		fog: boolean;
		blur: boolean;
		effectiveTier: QualityTier;
		pitch: number;
	} = $props();
	// Terrain fog, matched to the scenery shader's so both fade into one haze.
	// Only with 3D on: a flat map has no distance to fog.
	const FOG_COLOR = `#${SCENERY_FOG_COLOR.toString(16).padStart(6, '0')}`;
	$effect(() => {
		const instance = map;
		if (!instance) return;
		const fogOn = show3d && fog;
		const groundBlend = QUALITY_PRESETS[effectiveTier].terrainFog;
		const apply = () => {
			if (!instance.isStyleLoaded()) return false;
			instance.setSky(
				fogOn
					? {
							'sky-color': '#456f97',
							'horizon-color': FOG_COLOR,
							'fog-color': FOG_COLOR,
							'fog-ground-blend': groundBlend,
							'horizon-fog-blend': 0.6,
							'sky-horizon-blend': 0.7,
							'atmosphere-blend': 0
						}
					: // What MapLibre itself uses for "no sky": transparent, fog at the horizon.
						{
							'sky-color': 'transparent',
							'horizon-color': 'transparent',
							'fog-color': 'transparent',
							'fog-ground-blend': 1,
							'atmosphere-blend': 0
						}
			);
			return true;
		};
		if (apply()) return;
		const onStyle = () => {
			instance.off('idle', onStyle);
			apply();
		};
		instance.on('idle', onStyle);
		return () => instance.off('idle', onStyle);
	});

	// Far-distance blur: a tilt-shift band over the top of a tilted view, placed
	// in MapLibre's canvas container right after the canvas so it softens the
	// far terrain and models but never the controls, markers or popups above it.
	const blurBand = $derived(show3d && blur ? distanceBlurBand(effectiveTier, pitch) : null);
	let blurElement = $state.raw<HTMLDivElement | null>(null);
	$effect(() => {
		const instance = map;
		if (!instance) return;
		const el = document.createElement('div');
		el.className = 'map-distance-blur';
		el.setAttribute('aria-hidden', 'true');
		const canvas = instance.getCanvas();
		canvas.parentElement?.insertBefore(el, canvas.nextSibling);
		blurElement = el;
		return () => {
			el.remove();
			blurElement = null;
		};
	});
	$effect(() => {
		const band = blurBand;
		const el = blurElement;
		if (!el) return;
		if (!band) {
			el.style.display = 'none';
			return;
		}
		const fadeEnd = band.coverage * 100;
		el.style.height = `${fadeEnd}%`;
		// Tall islands and mountains extend into the sky band. Limit
		// screen-space blur so their foreground silhouettes stay legible.
		const mask = 'linear-gradient(to bottom, #000 0%, #000a 24%, #0003 58%, transparent 100%)';
		el.style.display = 'block';
		el.style.backdropFilter = `blur(${(band.blurPx * 0.65).toFixed(2)}px)`;
		el.style.setProperty('-webkit-backdrop-filter', `blur(${(band.blurPx * 0.65).toFixed(2)}px)`);
		el.style.maskImage = mask;
		el.style.setProperty('-webkit-mask-image', mask);
	});
</script>
