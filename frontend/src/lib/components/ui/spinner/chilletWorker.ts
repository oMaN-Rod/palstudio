// Draws the Chillet loader off the main thread. Loaders are on screen exactly
// when the page is busy (parsing a save, building the map), and anything that
// needs the main thread freezes then: a renderer there, and even messages from
// a worker, which are delivered on the main thread. So once a loader's canvas
// is handed over (transferControlToOffscreen) this worker owns everything it
// shows: Chillet's silhouette (the same one ChilletLoader paints in CSS before
// the hand-over) until the model is ready, then the head. The main thread (chilletHead.ts) only forwards sizes, theme colors,
// visibility and the preview clock, whenever it gets a moment.
import silhouetteUrl from './chillet-silhouette.webp?inline';
import { loadChilletHead } from './chilletModel';
import { ChilletRenderer, nextFrame, type Rgb, type Target } from './chilletRenderer';

export type ToWorker =
	| { t: 'attach'; id: number; canvas: OffscreenCanvas; px: number; colors: [Rgb, Rgb, Rgb] }
	| { t: 'set'; id: number; px?: number; colors?: [Rgb, Rgb, Rgb]; visible?: boolean }
	| { t: 'detach'; id: number }
	| { t: 'clock'; frozenAt: number | null }
	| { t: 'motion'; reduced: boolean };

export type FromWorker = { t: 'ok' } | { t: 'fail'; error: string };

const post = (message: FromWorker) => self.postMessage(message);

let renderer: ChilletRenderer | null = null;
let frozenAt: number | null = null;
let reducedMotion = false;
const targets = new Map<number, Target>();
/** Attached before the renderer was ready; drawn as silhouettes meanwhile. */
const waiting = new Set<Target>();

loadChilletHead()
	.then((head) => {
		renderer = new ChilletRenderer(head);
		renderer.frozenAt = frozenAt;
		renderer.reducedMotion = reducedMotion;
		for (const target of waiting) renderer.add(target);
		waiting.clear();
		post({ t: 'ok' });
	})
	.catch((err: unknown) => post({ t: 'fail', error: String(err) }));

let silhouette: ImageBitmap | null = null;
fetch(silhouetteUrl)
	.then((response) => response.blob())
	.then((blob) => createImageBitmap(blob))
	.then((bitmap) => (silhouette = bitmap))
	.catch(() => {});

const css = (c: Rgb, alpha = 1) =>
	`rgb(${c.map((v) => Math.round(Math.pow(v, 1 / 2.2) * 255)).join(' ')} / ${alpha})`;
const ease = (x: number) => x * x * (3 - 2 * x);
const clamp01 = (x: number) => Math.min(1, Math.max(0, x));

// Mirrors ChilletLoader's CSS silhouette (.clh-sil-fill and its clh-fill
// keyframes), so handing the canvas over changes nothing on screen: the fill
// line rises over 55% of the cycle, holds, then sweeps back down.
function drawSilhouettes(now: number): void {
	if (waiting.size === 0) return;
	nextFrame(drawSilhouettes);
	if (!silhouette) return;
	const phase = (now % 2800) / 2800;
	const rise = phase < 0.55 ? ease(phase / 0.55) : phase < 0.8 ? 1 : 1 - ease((phase - 0.8) / 0.2);
	const line = rise * 1.2 - 0.1;
	for (const t of waiting) {
		if (!t.visible || t.px === 0) continue;
		const { ctx, px } = t;
		if (ctx.canvas.width !== px) {
			ctx.canvas.width = px;
			ctx.canvas.height = px;
		}
		const [, mid, light] = t.colors;
		const glint: Rgb = light.map((v) => v * 0.6 + 0.4) as Rgb;
		const fill = ctx.createLinearGradient(0, px, 0, 0);
		fill.addColorStop(0, css(light));
		fill.addColorStop(clamp01(line - 0.09), css(mid));
		fill.addColorStop(clamp01(line), css(glint));
		fill.addColorStop(clamp01(line + 0.095), css(mid, 0.55));
		fill.addColorStop(1, css(mid, 0.4));

		ctx.globalCompositeOperation = 'source-over';
		ctx.clearRect(0, 0, px, px);
		ctx.drawImage(silhouette, 0, 0, px, px);
		ctx.globalCompositeOperation = 'source-in';
		ctx.fillStyle = fill;
		ctx.fillRect(0, 0, px, px);
		ctx.globalCompositeOperation = 'source-over';
	}
}

self.onmessage = (event: MessageEvent<ToWorker>) => {
	const msg = event.data;
	switch (msg.t) {
		case 'attach': {
			const ctx = msg.canvas.getContext('2d');
			if (!ctx) return;
			const target: Target = {
				ctx,
				colors: msg.colors,
				px: msg.px,
				visible: true,
				startedAt: performance.now(),
				drawn: false,
				dirty: true,
				onDrawn: () => {}
			};
			targets.set(msg.id, target);
			if (renderer) {
				renderer.add(target);
			} else {
				waiting.add(target);
				if (waiting.size === 1) nextFrame(drawSilhouettes);
			}
			break;
		}
		case 'set': {
			const target = targets.get(msg.id);
			if (!target) return;
			if (msg.px !== undefined) target.px = msg.px;
			if (msg.colors) target.colors = msg.colors;
			if (msg.visible !== undefined) target.visible = msg.visible;
			target.dirty = true;
			break;
		}
		case 'detach': {
			const target = targets.get(msg.id);
			if (target) {
				renderer?.remove(target);
				waiting.delete(target);
			}
			targets.delete(msg.id);
			break;
		}
		case 'clock':
			frozenAt = msg.frozenAt;
			if (renderer) renderer.frozenAt = frozenAt;
			break;
		case 'motion':
			reducedMotion = msg.reduced;
			if (renderer) renderer.reducedMotion = reducedMotion;
			break;
	}
};
