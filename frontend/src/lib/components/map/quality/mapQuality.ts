// Render quality for the map, in two independent settings:
//  - culling quality (potato..epic): how much 3D work is done -- draw distance,
//    distance LOD, density, off-screen culling and how soon unused models unload;
//  - image quality (low/medium/high): how sharp each frame is -- canvas
//    resolution and anti-aliasing.
// Culling distances Distances are measured in "view half-widths" -- the ground
// distance from the screen centre to its right edge, at the centre's depth --
// so a tier looks the same at every zoom and only bites when the camera is
// tilted: a flat view never reaches past ~1.2 half-widths (the corner), so no
// tier culls anything a top-down view shows.

export const QUALITY_TIERS = ['potato', 'low', 'medium', 'high', 'max', 'epic'] as const;
export type QualityTier = (typeof QUALITY_TIERS)[number];

export const DEFAULT_QUALITY_TIER: QualityTier = 'high';

export type QualityPreset = {
	// Scenery and map objects past this many view half-widths are not drawn.
	// Infinity keeps everything to the horizon.
	drawDistance: number;
	// Pals and bosses are what people look for, so they reach further.
	palDrawDistance: number;
	// Scenery smaller than this on screen (CSS px, at the view centre) is culled.
	minPixels: number;
	// Distance LOD: past one half-width, the size threshold grows by this much per
	// further half-width, so far-off clutter goes first and big landmarks stay.
	lodFalloff: number;
	// Where scenery starts fading into the fog, as a fraction of the fog distance.
	fogStart: number;
	// MapLibre terrain fog: 0 fogs from the view centre, 1 only at the horizon.
	terrainFog: number;
	// Strength of the far-distance blur band (CSS px). 0 turns it off.
	blurPx: number;
	// Pal models smaller than this on screen (CSS px) are skipped; their portal
	// ring still marks the spot. Zoomed out, hundreds of pals are a pixel wide.
	palMinPixels: number;
	// A scenery model off screen this long is unloaded from the GPU (it reloads
	// from the browser cache when it comes back into view).
	despawnMs: number;
};

export const QUALITY_PRESETS: Record<QualityTier, QualityPreset> = {
	potato: {
		drawDistance: 1.6,
		palDrawDistance: 2.5,
		minPixels: 40,
		lodFalloff: 1.5,
		fogStart: 0.45,
		terrainFog: 0.35,
		blurPx: 0,
		palMinPixels: 12,
		despawnMs: 20_000
	},
	low: {
		drawDistance: 2.2,
		palDrawDistance: 3.5,
		minPixels: 24,
		lodFalloff: 1,
		fogStart: 0.55,
		terrainFog: 0.45,
		blurPx: 2,
		palMinPixels: 8,
		despawnMs: 30_000
	},
	medium: {
		drawDistance: 3,
		palDrawDistance: 5,
		minPixels: 14,
		lodFalloff: 0.6,
		fogStart: 0.6,
		terrainFog: 0.55,
		blurPx: 3,
		palMinPixels: 5,
		despawnMs: 60_000
	},
	high: {
		drawDistance: 4.5,
		palDrawDistance: 7,
		minPixels: 10,
		lodFalloff: 0.35,
		fogStart: 0.65,
		terrainFog: 0.65,
		blurPx: 3.5,
		palMinPixels: 3,
		despawnMs: 120_000
	},
	max: {
		drawDistance: 7,
		palDrawDistance: 11,
		minPixels: 6,
		lodFalloff: 0.15,
		fogStart: 0.7,
		terrainFog: 0.75,
		blurPx: 4,
		palMinPixels: 2,
		despawnMs: 300_000
	},
	epic: {
		drawDistance: Infinity,
		palDrawDistance: Infinity,
		minPixels: 3,
		lodFalloff: 0,
		fogStart: 0.8,
		terrainFog: 0.85,
		blurPx: 4,
		palMinPixels: 0,
		despawnMs: Infinity
	}
};

// Fog needs a finite distance to fade over even when nothing is culled.
export const UNLIMITED_FOG_DISTANCE = 10;

export function isQualityTier(value: unknown): value is QualityTier {
	return typeof value === 'string' && (QUALITY_TIERS as readonly string[]).includes(value);
}

export function stepTier(tier: QualityTier, delta: number): QualityTier {
	const index = QUALITY_TIERS.indexOf(tier) + delta;
	return QUALITY_TIERS[Math.max(0, Math.min(QUALITY_TIERS.length - 1, index))];
}

export function tierRank(tier: QualityTier): number {
	return QUALITY_TIERS.indexOf(tier);
}

// ── Image quality ────────────────────────────────────────────────────────────
export const IMAGE_QUALITIES = ['low', 'medium', 'high'] as const;
export type ImageQuality = (typeof IMAGE_QUALITIES)[number];
export const DEFAULT_IMAGE_QUALITY: ImageQuality = 'high';

export type ImagePreset = {
	// Multiplier on the screen's devicePixelRatio for the map canvas. Below 1
	// renders fewer pixels and upscales: the big win on a weak or high-DPI GPU.
	renderScale: number;
	// Multisampled edges. A WebGL context attribute, so it applies when the map
	// is next created.
	antialias: boolean;
};

export const IMAGE_PRESETS: Record<ImageQuality, ImagePreset> = {
	low: { renderScale: 0.6, antialias: false },
	medium: { renderScale: 0.8, antialias: false },
	high: { renderScale: 1, antialias: true }
};

export function isImageQuality(value: unknown): value is ImageQuality {
	return typeof value === 'string' && (IMAGE_QUALITIES as readonly string[]).includes(value);
}

export const MIN_PIXEL_RATIO = 0.5;
export const MAX_PIXEL_RATIO = 3;

/**
 * The map canvas's pixel ratio. Icons, labels and terrain share that canvas
 * with the 3D models (they are drawn into one WebGL context so hills can hide
 * models), so "keep icons sharp" can only hold the canvas at the screen's
 * native resolution; image quality then changes anti-aliasing alone.
 */
export function resolvePixelRatio(
	image: ImageQuality,
	sharpIcons: boolean,
	devicePixelRatio: number
): number {
	const dpr = Number.isFinite(devicePixelRatio) && devicePixelRatio > 0 ? devicePixelRatio : 1;
	let scale = IMAGE_PRESETS[image].renderScale;
	if (sharpIcons) scale = Math.max(1, scale);
	return Math.min(MAX_PIXEL_RATIO, Math.max(MIN_PIXEL_RATIO, dpr * scale));
}

// ── Resolution while moving ─────────────────────────────────────────────────
// Dynamic resolution: while the camera moves the canvas renders at this share of
// its normal resolution, and snaps back the moment it stops. Motion hides the
// softness, every frame is still a real one (nothing wobbles), and fewer pixels
// is the biggest saving a weak GPU can get.
export const MOTION_SCALES = [1, 0.75, 0.5] as const;
export type MotionScale = (typeof MOTION_SCALES)[number];

export function isMotionScale(value: unknown): value is MotionScale {
	return (MOTION_SCALES as readonly unknown[]).includes(value);
}

export function motionPixelRatio(base: number, scale: number, moving: boolean): number {
	if (!moving || !(scale > 0) || scale >= 1) return base;
	return Math.max(MIN_PIXEL_RATIO, base * scale);
}

/**
 * The scenery size threshold for an instance `distance` half-widths from the
 * view centre: the preset's floor inside the first half-width, growing by
 * `lodFalloff` per half-width beyond it.
 */
export function lodMinPixels(preset: QualityPreset, distanceHalfWidths: number): number {
	const beyond = Math.max(0, distanceHalfWidths - 1);
	return preset.minPixels * (1 + preset.lodFalloff * beyond);
}

/** The distance scenery fog fades over, in half-widths. */
export function fogDistance(preset: QualityPreset): number {
	return Number.isFinite(preset.drawDistance) ? preset.drawDistance : UNLIMITED_FOG_DISTANCE;
}

/**
 * The 3D-relevant slice of a preset, as the scenery, pal and map-object layers
 * take it. `fog: false` keeps the draw distance but drops the fade.
 */
export type LayerQuality = {
	drawDistance: number;
	palDrawDistance: number;
	minPixels: number;
	lodFalloff: number;
	palMinPixels: number;
	despawnMs: number;
	fog: { start: number; distance: number } | null;
};

export function layerQuality(tier: QualityTier, fog: boolean): LayerQuality {
	const preset = QUALITY_PRESETS[tier];
	return {
		drawDistance: preset.drawDistance,
		palDrawDistance: preset.palDrawDistance,
		minPixels: preset.minPixels,
		lodFalloff: preset.lodFalloff,
		palMinPixels: preset.palMinPixels,
		despawnMs: preset.despawnMs,
		fog: fog ? { start: preset.fogStart, distance: fogDistance(preset) } : null
	};
}

export const DEFAULT_LAYER_QUALITY: LayerQuality = layerQuality(DEFAULT_QUALITY_TIER, true);

/**
 * The tilt-shift band over the far part of a tilted view: how much of the
 * screen it covers from the top (0..1) and how strong it is. Nothing below a
 * 25 degree tilt, where the top of the screen is not yet "far away".
 */
export function distanceBlurBand(
	tier: QualityTier,
	pitchDegrees: number
): { coverage: number; blurPx: number } | null {
	const blurPx = QUALITY_PRESETS[tier].blurPx;
	if (blurPx <= 0 || pitchDegrees <= 25) return null;
	const t = Math.min(1, (pitchDegrees - 25) / 50);
	// Smoothstep removes the visible half-strength jump at the pitch threshold.
	const fade = t * t * (3 - 2 * t);
	return { coverage: 0.18 + 0.27 * fade, blurPx: blurPx * fade };
}
