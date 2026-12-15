// Changing the canvas resolution mid-gesture without cancelling the gesture.
//
// MapLibre's public `setPixelRatio()` calls `resize()`, and `resize()` calls `stop()`
// whenever no camera *animation* is running. A mouse drag is not an animation, so the
// motion-resolution drop that the drag's own `movestart` triggers used to cancel that
// very drag: at 75 % / 50 % every pan needed two drags. This sets the same ratio and
// resizes the canvas through the internals `resize()` itself uses, minus the `stop()`
// and the synthetic move events. If a MapLibre update removes those internals, it falls
// back to the public call (the old behaviour) rather than breaking.

export interface PixelRatioMap {
	setPixelRatio(ratio: number): unknown;
	triggerRepaint(): void;
}

interface MapInternals {
	_overridePixelRatio?: number | null;
	_resizeInternal?: (constrainTransform?: boolean) => void;
	_lostContextStyle?: { style: unknown };
}

export function setPixelRatioQuietly(map: PixelRatioMap, ratio: number): void {
	const internals = map as unknown as MapInternals;
	if (typeof internals._resizeInternal !== 'function' || !('_overridePixelRatio' in internals)) {
		map.setPixelRatio(ratio);
		return;
	}
	// Same early-out as `resize()`: resizing a lost context blanks the map.
	if (internals._lostContextStyle?.style != null) return;
	internals._overridePixelRatio = ratio;
	internals._resizeInternal();
	map.triggerRepaint();
}
