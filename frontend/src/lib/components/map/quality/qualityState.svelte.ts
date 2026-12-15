import { persistedState } from 'svelte-persisted-state';
import {
	DEFAULT_IMAGE_QUALITY,
	DEFAULT_QUALITY_TIER,
	isImageQuality,
	isMotionScale,
	isQualityTier,
	type ImageQuality,
	type MotionScale,
	type QualityTier
} from './mapQuality';

export type MapQualitySettings = {
	// Culling quality: the tier the user picked; with `auto` on, the ceiling
	// auto-quality works under.
	tier: QualityTier;
	// Image quality: render resolution and anti-aliasing.
	image: ImageQuality;
	// Hold the canvas at native resolution so icons and labels stay crisp, so
	// image quality only changes anti-aliasing.
	sharpIcons: boolean;
	gameScale: boolean;
	// Share of the normal resolution drawn while the camera moves (1 = off).
	motionScale: MotionScale;
	// Haze over the far distance (terrain and scenery), hiding the draw-distance edge.
	fog: boolean;
	// Tilt-shift blur over the far band of a tilted view.
	distanceBlur: boolean;
	// Step the tier down when frames drop and back up when they recover.
	auto: boolean;
	showFps: boolean;
};

const DEFAULTS: MapQualitySettings = {
	tier: DEFAULT_QUALITY_TIER,
	image: DEFAULT_IMAGE_QUALITY,
	sharpIcons: false,
	gameScale: false,
	motionScale: 1,
	fog: true,
	distanceBlur: true,
	auto: false,
	showFps: false
};

const stored = persistedState<MapQualitySettings>('map.quality', DEFAULTS, {
	// A stored value from an older build (or a hand-edited one) may be missing a
	// field or name a tier that no longer exists; fill and repair it on read.
	beforeRead: (value) => {
		const merged = { ...DEFAULTS, ...(value ?? {}) };
		merged.gameScale = merged.gameScale === true;
		if (!isQualityTier(merged.tier)) merged.tier = DEFAULT_QUALITY_TIER;
		if (!isImageQuality(merged.image)) merged.image = DEFAULT_IMAGE_QUALITY;
		// Dropped setting from an earlier build.
		delete (merged as Record<string, unknown>).frameGen;
		if (!isMotionScale(merged.motionScale)) merged.motionScale = 1;
		return merged;
	}
});

export const mapQuality = {
	get settings(): MapQualitySettings {
		return stored.current;
	},
	set<K extends keyof MapQualitySettings>(key: K, value: MapQualitySettings[K]) {
		stored.current = { ...stored.current, [key]: value };
	},
	reset() {
		stored.current = { ...DEFAULTS };
	}
};
