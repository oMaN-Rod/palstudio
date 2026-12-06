// Main-thread side of the Chillet loader. ChilletLoader imports this; it
// picks where the head is drawn and keeps that renderer fed:
//
// - In a worker (chilletWorker.ts) whenever the browser can hand a canvas to
//   one (OffscreenCanvas). Loaders show while the page is busy, and the main thread
//   is then blocked for seconds at a time; a worker keeps the head moving. The
//   choice is made up front, with no round trip, because a worker's messages
//   are delivered on the main thread too: waiting for "ready" would wait out
//   the very stall the worker is there to survive. The canvas is handed over
//   at once and the worker shows Chillet's silhouette until its model is ready.
// - Otherwise on the main thread, with the same ChilletRenderer.
//
// Either way this side measures each loader, reads its theme colors and
// watches visibility, the preview clock and reduced motion.
//
// Every color comes from the theme. The loader exposes its tone as three probe
// elements (`--clh-dark`, `--clh-mid`, `--clh-light` in ChilletLoader.svelte),
// read here through computed style, so switching theme, tone or `currentColor`
// recolors the head within half a second.
import { chilletClock, onChilletClock } from './chilletClock';
import type { ChilletRenderer, Rgb, Target } from './chilletRenderer';
import type { FromWorker, ToWorker } from './chilletWorker';

const COLOR_REFRESH_MS = 500;
const MAX_PX = 512;

type Colors = [Rgb, Rgb, Rgb];
type Patch = { px?: number; colors?: Colors; visible?: boolean };

interface Instance {
	probes: [HTMLElement, HTMLElement, HTMLElement];
	colorKey: string;
	apply: (patch: Patch) => void;
}

let worker: Worker | null = null;
let workerBroken = false;
let localRenderer: Promise<ChilletRenderer> | null = null;
let nextId = 1;
let colorTimer: ReturnType<typeof setInterval> | undefined;
const instances = new Set<Instance>();
const reducedMotion =
	typeof matchMedia === 'function' ? matchMedia('(prefers-reduced-motion: reduce)') : null;

// --- Theme colors --------------------------------------------------------------

// Computed `color` is always a concrete color, whatever the theme wrote
// (var(), color-mix(), oklch()), and a 2D canvas turns any of them into sRGB.
let swatch: CanvasRenderingContext2D | null = null;
function readColors(probes: Instance['probes']): { colors: Colors; key: string } {
	swatch ??= document.createElement('canvas').getContext('2d', { willReadFrequently: true });
	const colors = probes.map((probe): Rgb => {
		if (!swatch) return [0, 0, 0];
		swatch.clearRect(0, 0, 1, 1);
		swatch.fillStyle = '#000';
		swatch.fillStyle = getComputedStyle(probe).color;
		swatch.fillRect(0, 0, 1, 1);
		const d = swatch.getImageData(0, 0, 1, 1).data;
		return [d[0], d[1], d[2]].map((v) => Math.pow(v / 255, 2.2)) as Rgb;
	}) as Colors;
	return { colors, key: colors.flat().join(',') };
}

function refreshColors(): void {
	for (const inst of instances) {
		const { colors, key } = readColors(inst.probes);
		if (key === inst.colorKey) continue;
		inst.colorKey = key;
		inst.apply({ colors });
	}
}

// --- Where to draw -------------------------------------------------------------

/** Backing-store pixels for a loader `css` px wide. */
function pixelsFor(css: number): number {
	// Supersample small loaders: a 16px head rendered at 16px is mush.
	const scale = Math.max(window.devicePixelRatio || 1, css < 64 ? 2.5 : 1.25);
	return Math.min(MAX_PX, Math.round(css * scale));
}

/**
 * Whether loaders can be handed to a worker. Deliberately not probed further:
 * creating a test WebGL context costs the main thread up to a second at boot.
 * A worker that turns out to have no WebGL2 keeps drawing the silhouette,
 * which is still a proper loader, and later loaders fall back to the main
 * thread.
 */
function canUseWorker(): boolean {
	return (
		typeof Worker !== 'undefined' &&
		typeof OffscreenCanvas !== 'undefined' &&
		'transferControlToOffscreen' in HTMLCanvasElement.prototype
	);
}

function send(message: ToWorker, transfer: Transferable[] = []): void {
	worker?.postMessage(message, transfer);
}

function getWorker(): Worker | null {
	if (worker) return worker;
	if (workerBroken || !canUseWorker()) return null;
	try {
		worker = new Worker(new URL('./chilletWorker.ts', import.meta.url), { type: 'module' });
	} catch {
		workerBroken = true;
		return null;
	}
	// A worker that can't draw the head still shows the silhouette in the canvases it
	// already holds; later loaders draw on the main thread instead.
	const broken = () => {
		workerBroken = true;
		worker = null;
	};
	worker.onerror = broken;
	worker.onmessage = (event: MessageEvent<FromWorker>) => {
		if (event.data.t === 'fail') broken();
	};
	const setMotion = () => send({ t: 'motion', reduced: reducedMotion?.matches ?? false });
	send({ t: 'clock', frozenAt: chilletClock.frozenAt });
	setMotion();
	onChilletClock((frozenAt) => send({ t: 'clock', frozenAt }));
	reducedMotion?.addEventListener('change', setMotion);
	return worker;
}

function getLocalRenderer(): Promise<ChilletRenderer> {
	localRenderer ??= Promise.all([import('./chilletModel'), import('./chilletRenderer')]).then(
		async ([{ loadChilletHead }, { ChilletRenderer }]) => {
			const renderer = new ChilletRenderer(await loadChilletHead());
			const setMotion = () => (renderer.reducedMotion = reducedMotion?.matches ?? false);
			renderer.frozenAt = chilletClock.frozenAt;
			setMotion();
			onChilletClock((frozenAt) => (renderer.frozenAt = frozenAt));
			reducedMotion?.addEventListener('change', setMotion);
			return renderer;
		}
	);
	return localRenderer;
}

/**
 * Starts loading the renderer and the model ahead of the first loader, so the
 * head is ready by the time a loading screen needs it. ChilletLoader calls this
 * when it is first imported.
 */
export function preloadChilletHead(): void {
	if (!getWorker()) getLocalRenderer().catch(() => {});
}

/**
 * Starts drawing the head into `canvas`. `probes` are the dark, mid and light
 * color probes. `onReady` fires once the canvas shows something: at once in a
 * worker (which draws the silhouette until the head is ready), after the first frame on
 * the main thread. Returns a detach function. Rejects when WebGL or the model
 * is unavailable, so the caller keeps its CSS fallback.
 */
export async function attachChilletHead(
	canvas: HTMLCanvasElement,
	probes: Instance['probes'],
	onReady: () => void
): Promise<() => void> {
	const { colors, key } = readColors(probes);
	// Measured now rather than left to the ResizeObserver: its first callback
	// needs the main thread, which may stay blocked for seconds.
	const px = pixelsFor(canvas.getBoundingClientRect().width);
	let detachRenderer: () => void;
	let apply: Instance['apply'];

	if (getWorker()) {
		const id = nextId++;
		const offscreen = canvas.transferControlToOffscreen();
		send({ t: 'attach', id, canvas: offscreen, px, colors }, [offscreen]);
		apply = (patch) => send({ t: 'set', id, ...patch });
		detachRenderer = () => send({ t: 'detach', id });
		onReady();
	} else {
		const renderer = await getLocalRenderer();
		const ctx = canvas.getContext('2d');
		if (!ctx) throw new Error('no 2d context');
		const target: Target = {
			ctx,
			colors,
			px,
			visible: true,
			startedAt: performance.now(),
			drawn: false,
			dirty: true,
			onDrawn: onReady
		};
		renderer.add(target);
		apply = (patch) => {
			if (patch.px !== undefined) target.px = patch.px;
			if (patch.colors) target.colors = patch.colors;
			if (patch.visible !== undefined) target.visible = patch.visible;
			target.dirty = true;
		};
		detachRenderer = () => renderer.remove(target);
	}

	const inst: Instance = { probes, colorKey: key, apply };
	const resize = new ResizeObserver(([entry]) => {
		apply({ px: pixelsFor(entry.contentRect.width) });
	});
	const intersect = new IntersectionObserver(([entry]) => {
		apply({ visible: entry.isIntersecting });
	});
	resize.observe(canvas);
	intersect.observe(canvas);
	instances.add(inst);
	colorTimer ??= setInterval(refreshColors, COLOR_REFRESH_MS);

	return () => {
		resize.disconnect();
		intersect.disconnect();
		instances.delete(inst);
		detachRenderer();
		if (instances.size === 0 && colorTimer !== undefined) {
			clearInterval(colorTimer);
			colorTimer = undefined;
		}
	};
}
