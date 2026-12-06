// Renders Chillet's head (cut live from the game model by chilletModel.ts) for
// every ChilletLoader on the page, in plain WebGL2: no three.js, so the lazy
// chunk is this file, chilletModel.ts and the meshopt decoder.
//
// One WebGL context draws them all. Browsers cap live contexts at around 16, and
// a page can show more spinners than that, so each loader owns a plain 2D canvas
// and this module renders into a shared offscreen canvas and copies each frame
// across. Drawing runs at 30 fps and skips loaders that are off screen.
//
// Every color comes from the theme. The loader exposes its tone as three probe
// elements (`--clh-dark`, `--clh-mid`, `--clh-light` in ChilletLoader.svelte),
// and the head is drawn as a duotone of those, so switching theme, tone or
// `currentColor` recolors it within half a second.
import { CHILLET_CYCLE_MS, chilletClock } from './chilletClock';
import { type Head, loadChilletHead } from './chilletModel';

const SWAY_MS = CHILLET_CYCLE_MS * 2;
const COLOR_REFRESH_MS = 500;
const FRAME_MS = 1000 / 30;
const MAX_PX = 512;

// Framing. The camera sits BASE_YAW off the snout's axis, so at rest the head
// is turned three-quarters towards the viewer; the sway swings it SWAY_YAW
// either way (about 13 to 42 degrees off the camera): it looks back and forth
// but never squares up to the viewer. FIT < 1 pulls
// the camera in from "bounding sphere just fits", which is loose for this shape.
const FOV = (28 * Math.PI) / 180;
const BASE_YAW = 0.48;
const CAMERA_PITCH = 0.2;
const SWAY_YAW = 0.25;
const FIT = 0.74;

const VERTEX = /* glsl */ `#version 300 es
	in vec3 aPos;
	in vec3 aNormal;
	in vec2 aUv;
	uniform mat4 uModelView;
	uniform mat4 uProj;
	uniform float uHalfHeight;
	out vec2 vUv;
	out vec3 vNormal;
	out vec3 vView;
	out float vH;
	void main() {
		vUv = aUv;
		vec4 mv = uModelView * vec4(aPos, 1.0);
		vNormal = mat3(uModelView) * aNormal;
		vView = -mv.xyz;
		vH = (aPos.y + uHalfHeight) / (2.0 * uHalfHeight);
		gl_Position = uProj * mv;
	}
`;

// Below the fill line and above the drain line the head is solid: its own
// texture remapped onto the theme's dark/mid/light ramp, with a rim light.
// Elsewhere it is a hologram: fresnel edges and faint scanlines. Each line is a
// bright band, so the outline looks like it is being filled in. Shading runs
// in linear light; colors arrive linear and leave as sRGB.
const FRAGMENT = /* glsl */ `#version 300 es
	precision mediump float;
	uniform sampler2D uMap;
	uniform float uAlphaCutoff;
	uniform vec3 uDark;
	uniform vec3 uMid;
	uniform vec3 uLight;
	uniform float uFill;
	uniform float uDrain;
	uniform float uTime;
	in vec2 vUv;
	in vec3 vNormal;
	in vec3 vView;
	in float vH;
	out vec4 fragColor;
	void main() {
		vec4 tex = texture(uMap, vUv);
		if (tex.a < uAlphaCutoff) discard;
		vec3 base = pow(tex.rgb, vec3(2.2));

		float lum = clamp(dot(base, vec3(0.2126, 0.7152, 0.0722)) * 1.6, 0.0, 1.0);
		vec3 duo = lum < 0.5 ? mix(uDark, uMid, lum * 2.0) : mix(uMid, uLight, lum * 2.0 - 1.0);

		vec3 n = normalize(vNormal);
		if (!gl_FrontFacing) n = -n;
		float fres = pow(1.0 - clamp(abs(dot(n, normalize(vView))), 0.0, 1.0), 2.0);

		float solid = smoothstep(uFill + 0.012, uFill - 0.012, vH) * smoothstep(uDrain - 0.012, uDrain + 0.012, vH);
		float band = exp(-pow((vH - uFill) * 30.0, 2.0)) + exp(-pow((vH - uDrain) * 30.0, 2.0));

		float scan = 0.5 + 0.5 * sin(vH * 120.0 - uTime * 5.0);
		vec3 holo = uMid * (0.35 + 1.5 * fres) + uLight * scan * 0.08;
		float holoAlpha = clamp(0.22 + fres * 0.9 + scan * 0.05, 0.0, 1.0);

		vec3 lit = duo + uLight * fres * 0.7;
		vec3 color = mix(holo, lit, solid) + uLight * band * 1.1;
		float alpha = max(mix(holoAlpha, 1.0, solid), clamp(band, 0.0, 1.0));
		// The cut at the neck is jagged; fade it out.
		alpha *= smoothstep(0.0, 0.16, vH);

		fragColor = vec4(pow(clamp(color, 0.0, 1.0), vec3(1.0 / 2.2)), alpha);
	}
`;

type Rgb = [number, number, number];

interface Instance {
	canvas: HTMLCanvasElement;
	ctx: CanvasRenderingContext2D;
	probes: [HTMLElement, HTMLElement, HTMLElement];
	colors: [Rgb, Rgb, Rgb];
	colorsReadAt: number;
	startedAt: number;
	px: number;
	visible: boolean;
	drawn: boolean;
	onReady: () => void;
	resize: ResizeObserver;
	intersect: IntersectionObserver;
}

interface GpuPart {
	vao: WebGLVertexArrayObject;
	count: number;
	texture: WebGLTexture;
	alphaCutoff: number;
	doubleSided: boolean;
}

interface Gpu {
	gl: WebGL2RenderingContext;
	canvas: HTMLCanvasElement;
	parts: GpuPart[];
	u: Record<string, WebGLUniformLocation | null>;
	proj: Float32Array;
	view: Float32Array;
	halfHeight: number;
}

let headPromise: Promise<Head> | null = null;
let gpu: Gpu | null = null;
let failed = false;
let frame = 0;
let lastFrameAt = 0;
const instances = new Set<Instance>();
const reducedMotion =
	typeof matchMedia === 'function' ? matchMedia('(prefers-reduced-motion: reduce)') : null;

// --- 4x4 column-major matrices -------------------------------------------------

function multiply(a: Float32Array, b: Float32Array): Float32Array {
	const out = new Float32Array(16);
	for (let c = 0; c < 4; c++) {
		for (let r = 0; r < 4; r++) {
			let sum = 0;
			for (let k = 0; k < 4; k++) sum += a[k * 4 + r] * b[c * 4 + k];
			out[c * 4 + r] = sum;
		}
	}
	return out;
}

function perspective(fov: number, near: number, far: number): Float32Array {
	const f = 1 / Math.tan(fov / 2);
	const nf = 1 / (near - far);
	// prettier-ignore
	return new Float32Array([f, 0, 0, 0, 0, f, 0, 0, 0, 0, (far + near) * nf, -1, 0, 0, 2 * far * near * nf, 0]);
}

/** View matrix for a camera at `eye` looking at the origin, +Y up. */
function lookAtOrigin(eye: number[]): Float32Array {
	const len = Math.hypot(eye[0], eye[1], eye[2]);
	const z = eye.map((v) => v / len);
	const xr = [z[2], 0, -z[0]];
	const xl = Math.hypot(xr[0], xr[2]);
	const x = xr.map((v) => v / xl);
	const y = [z[1] * x[2] - z[2] * x[1], z[2] * x[0] - z[0] * x[2], z[0] * x[1] - z[1] * x[0]];
	const dot = (a: number[]) => a[0] * eye[0] + a[1] * eye[1] + a[2] * eye[2];
	// prettier-ignore
	return new Float32Array([x[0], y[0], z[0], 0, x[1], y[1], z[1], 0, x[2], y[2], z[2], 0, -dot(x), -dot(y), -dot(z), 1]);
}

/** Model matrix: pitch about X, then yaw about Y, then lift by `y`. */
function model(yaw: number, pitch: number, y: number): Float32Array {
	const cy = Math.cos(yaw);
	const sy = Math.sin(yaw);
	const cp = Math.cos(pitch);
	const sp = Math.sin(pitch);
	// prettier-ignore
	return new Float32Array([cy, 0, -sy, 0, sy * sp, cp, cy * sp, 0, sy * cp, -sp, cy * cp, 0, 0, y, 0, 1]);
}

// --- GL setup --------------------------------------------------------------------

function compile(gl: WebGL2RenderingContext, type: number, source: string): WebGLShader {
	const shader = gl.createShader(type)!;
	gl.shaderSource(shader, source);
	gl.compileShader(shader);
	if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
		throw new Error(gl.getShaderInfoLog(shader) ?? 'shader compile failed');
	}
	return shader;
}

function setup(head: Head): Gpu {
	const canvas = document.createElement('canvas');
	const gl = canvas.getContext('webgl2', {
		alpha: true,
		antialias: true,
		premultipliedAlpha: true,
		powerPreference: 'low-power'
	});
	if (!gl) throw new Error('no webgl2');
	canvas.addEventListener('webglcontextlost', () => {
		failed = true;
		cancelAnimationFrame(frame);
	});

	const program = gl.createProgram()!;
	gl.attachShader(program, compile(gl, gl.VERTEX_SHADER, VERTEX));
	gl.attachShader(program, compile(gl, gl.FRAGMENT_SHADER, FRAGMENT));
	gl.linkProgram(program);
	if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
		throw new Error(gl.getProgramInfoLog(program) ?? 'program link failed');
	}
	gl.useProgram(program);

	const attrib = (name: string) => gl.getAttribLocation(program, name);
	const parts = head.parts.map((part): GpuPart => {
		const vao = gl.createVertexArray()!;
		gl.bindVertexArray(vao);
		gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
		gl.bufferData(gl.ARRAY_BUFFER, part.vertices, gl.STATIC_DRAW);
		for (const [name, size, offset] of [
			['aPos', 3, 0],
			['aNormal', 3, 12],
			['aUv', 2, 24]
		] as const) {
			const loc = attrib(name);
			if (loc < 0) continue;
			gl.enableVertexAttribArray(loc);
			gl.vertexAttribPointer(loc, size, gl.FLOAT, false, 32, offset);
		}

		const texture = gl.createTexture()!;
		gl.bindTexture(gl.TEXTURE_2D, texture);
		gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
		gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false);
		gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, part.image);
		gl.generateMipmap(gl.TEXTURE_2D);
		gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
		gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
		part.image.close();

		return {
			vao,
			count: part.vertices.length / 8,
			texture,
			alphaCutoff: part.alphaCutoff || 0.01,
			doubleSided: part.doubleSided
		};
	});
	gl.bindVertexArray(null);

	const u: Gpu['u'] = {};
	for (const name of [
		'uModelView',
		'uProj',
		'uHalfHeight',
		'uMap',
		'uAlphaCutoff',
		'uDark',
		'uMid',
		'uLight',
		'uFill',
		'uDrain',
		'uTime'
	]) {
		u[name] = gl.getUniformLocation(program, name);
	}

	const distance = (head.radius / Math.sin(FOV / 2)) * FIT;
	const eye = [
		-Math.sin(BASE_YAW) * Math.cos(CAMERA_PITCH) * distance,
		Math.sin(CAMERA_PITCH) * distance,
		Math.cos(BASE_YAW) * Math.cos(CAMERA_PITCH) * distance
	];

	gl.enable(gl.DEPTH_TEST);
	gl.enable(gl.BLEND);
	gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
	gl.cullFace(gl.BACK);
	gl.clearColor(0, 0, 0, 0);
	gl.uniform1i(u.uMap, 0);
	gl.uniform1f(u.uHalfHeight, head.halfHeight);

	return {
		gl,
		canvas,
		parts,
		u,
		proj: perspective(FOV, distance * 0.05, distance * 4),
		view: lookAtOrigin(eye),
		halfHeight: head.halfHeight
	};
}

// --- Theme colors ------------------------------------------------------------------

// Computed `color` is always a concrete color, whatever the theme wrote
// (var(), color-mix(), oklch()), and a 2D canvas turns any of them into sRGB.
let swatch: CanvasRenderingContext2D | null = null;
function readColor(probe: HTMLElement, into: Rgb): void {
	swatch ??= document.createElement('canvas').getContext('2d', { willReadFrequently: true });
	if (!swatch) return;
	swatch.clearRect(0, 0, 1, 1);
	swatch.fillStyle = '#000';
	swatch.fillStyle = getComputedStyle(probe).color;
	swatch.fillRect(0, 0, 1, 1);
	const data = swatch.getImageData(0, 0, 1, 1).data;
	for (let c = 0; c < 3; c++) into[c] = Math.pow(data[c] / 255, 2.2);
}

// --- Frame loop ----------------------------------------------------------------------

const ease = (x: number) => x * x * (3 - 2 * x);

function render(g: Gpu, inst: Instance, now: number, still: boolean): void {
	const { gl, u } = g;
	const elapsed = chilletClock.frozenAt ?? now - inst.startedAt;
	const t = (elapsed % CHILLET_CYCLE_MS) / CHILLET_CYCLE_MS;
	const sway = still ? 0 : ((elapsed % SWAY_MS) / SWAY_MS) * Math.PI * 2;
	const yaw = Math.sin(sway) * SWAY_YAW;
	const pitch = Math.sin(sway * 2) * 0.05;
	const bob = still ? 0 : Math.sin(t * Math.PI * 2) * g.halfHeight * 0.04;

	gl.uniformMatrix4fv(u.uProj, false, g.proj);
	gl.uniformMatrix4fv(u.uModelView, false, multiply(g.view, model(yaw, pitch, bob)));
	gl.uniform3fv(u.uDark, inst.colors[0]);
	gl.uniform3fv(u.uMid, inst.colors[1]);
	gl.uniform3fv(u.uLight, inst.colors[2]);
	gl.uniform1f(u.uFill, still ? 1.2 : ease(Math.min(t / 0.55, 1)) * 1.3 - 0.15);
	gl.uniform1f(u.uDrain, still ? -0.2 : ease(Math.max((t - 0.5) / 0.5, 0)) * 1.3 - 0.15);
	gl.uniform1f(u.uTime, elapsed / 1000);

	gl.viewport(0, 0, inst.px, inst.px);
	gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
	for (const part of g.parts) {
		if (part.doubleSided) gl.disable(gl.CULL_FACE);
		else gl.enable(gl.CULL_FACE);
		gl.uniform1f(u.uAlphaCutoff, part.alphaCutoff);
		gl.bindTexture(gl.TEXTURE_2D, part.texture);
		gl.bindVertexArray(part.vao);
		gl.drawArrays(gl.TRIANGLES, 0, part.count);
	}
	gl.bindVertexArray(null);
}

function draw(now: number): void {
	frame = requestAnimationFrame(draw);
	const g = gpu;
	if (!g || now - lastFrameAt < FRAME_MS - 1) return;
	lastFrameAt = now;
	const still = (reducedMotion?.matches ?? false) && chilletClock.frozenAt === null;

	let maxPx = 0;
	for (const inst of instances) if (inst.visible && inst.px > maxPx) maxPx = inst.px;
	if (maxPx === 0) return;
	// Square, and never smaller than the largest loader (a fresh canvas is
	// 300x150, which would clip the top of anything taller than 150px).
	if (g.canvas.width !== g.canvas.height || g.canvas.width < maxPx || g.canvas.width > maxPx * 2) {
		g.canvas.width = maxPx;
		g.canvas.height = maxPx;
	}

	for (const inst of instances) {
		if (!inst.visible || inst.px === 0) continue;
		const stale = now - inst.colorsReadAt >= COLOR_REFRESH_MS;
		// A still head only needs redrawing when its colors may have changed.
		if (still && inst.drawn && !stale) continue;
		if (stale || !inst.drawn) {
			inst.probes.forEach((probe, i) => readColor(probe, inst.colors[i]));
			inst.colorsReadAt = now;
		}

		render(g, inst, now, still);
		const px = inst.px;
		if (inst.canvas.width !== px) {
			inst.canvas.width = px;
			inst.canvas.height = px;
		}
		inst.ctx.clearRect(0, 0, px, px);
		// WebGL's viewport origin is bottom-left; the 2D source rect is top-left.
		inst.ctx.drawImage(g.canvas, 0, g.canvas.height - px, px, px, 0, 0, px, px);
		if (!inst.drawn) {
			inst.drawn = true;
			inst.onReady();
		}
	}
}

/**
 * Starts drawing the head into `canvas`. `probes` are the dark, mid and light
 * color probes; `onReady` fires after the first frame lands. Returns a detach
 * function. Rejects when WebGL or the model is unavailable, so the caller keeps
 * its CSS fallback.
 */
export async function attachChilletHead(
	canvas: HTMLCanvasElement,
	probes: [HTMLElement, HTMLElement, HTMLElement],
	onReady: () => void
): Promise<() => void> {
	if (failed) throw new Error('chillet head unavailable');
	headPromise ??= loadChilletHead();
	try {
		const head = await headPromise;
		gpu ??= setup(head);
	} catch (err) {
		failed = true;
		throw err;
	}

	const ctx = canvas.getContext('2d');
	if (!ctx) throw new Error('no 2d context');

	const inst: Instance = {
		canvas,
		ctx,
		probes,
		colors: [
			[0, 0, 0],
			[0, 0, 0],
			[0, 0, 0]
		],
		colorsReadAt: 0,
		startedAt: performance.now(),
		px: 0,
		visible: true,
		drawn: false,
		onReady,
		resize: new ResizeObserver(([entry]) => {
			const css = entry.contentRect.width;
			// Supersample small loaders: a 16px head rendered at 16px is mush.
			const scale = Math.max(window.devicePixelRatio || 1, css < 64 ? 2.5 : 1.25);
			inst.px = Math.min(MAX_PX, Math.round(css * scale));
		}),
		intersect: new IntersectionObserver(([entry]) => {
			inst.visible = entry.isIntersecting;
		})
	};
	inst.resize.observe(canvas);
	inst.intersect.observe(canvas);
	instances.add(inst);
	if (instances.size === 1) frame = requestAnimationFrame(draw);

	return () => {
		inst.resize.disconnect();
		inst.intersect.disconnect();
		instances.delete(inst);
		if (instances.size === 0) cancelAnimationFrame(frame);
	};
}
