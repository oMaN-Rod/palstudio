// The drawing half of the Chillet loader: plain WebGL2, no three.js, and no DOM,
// so the same code runs inside chilletWorker.ts (the usual case) or on the main
// thread when a browser can't run WebGL in a worker.
//
// One WebGL context draws every loader. Browsers cap live contexts at around
// 16 and a page can show more spinners than that, so each loader owns a 2D
// canvas and the renderer draws into one shared offscreen canvas and copies
// each frame across. It runs at 30 fps and skips loaders that are off screen.
import { CHILLET_CYCLE_MS } from './chilletClock';
import type { Head } from './chilletModel';

/** Linear-light RGB, 0..1. */
export type Rgb = [number, number, number];

/** One loader's canvas, as the renderer sees it. */
export interface Target {
	ctx: CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D;
	/** Theme dark, mid and light, linear. */
	colors: [Rgb, Rgb, Rgb];
	/** Backing-store size in device pixels; 0 until measured. */
	px: number;
	visible: boolean;
	startedAt: number;
	drawn: boolean;
	/** Set when colors or size change, so a still (reduced-motion) head redraws. */
	dirty: boolean;
	onDrawn: () => void;
}

const SWAY_MS = CHILLET_CYCLE_MS * 2;
const FRAME_MS = 1000 / 30;

// Framing. The camera sits BASE_YAW off the snout's axis, so at rest the head
// is turned three-quarters towards the viewer; the sway swings it SWAY_YAW
// either way (about 13 to 42 degrees off the camera): it looks back and forth
// but never squares up to the viewer. FIT < 1 pulls the camera in from
// "bounding sphere just fits", which is loose for this shape.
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

const UNIFORMS = [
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
] as const;

interface GpuPart {
	vao: WebGLVertexArrayObject;
	count: number;
	texture: WebGLTexture;
	alphaCutoff: number;
	doubleSided: boolean;
}

// --- 4x4 column-major matrices --------------------------------------------------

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

const ease = (x: number) => x * x * (3 - 2 * x);

function compile(gl: WebGL2RenderingContext, type: number, source: string): WebGLShader {
	const shader = gl.createShader(type)!;
	gl.shaderSource(shader, source);
	gl.compileShader(shader);
	if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
		throw new Error(gl.getShaderInfoLog(shader) ?? 'shader compile failed');
	}
	return shader;
}

// Workers gained requestAnimationFrame later than windows did.
export const nextFrame: (cb: (now: number) => void) => number =
	typeof requestAnimationFrame === 'function'
		? (cb) => requestAnimationFrame(cb)
		: (cb) => setTimeout(() => cb(performance.now()), 16) as unknown as number;
export const cancelFrame: (id: number) => void =
	typeof cancelAnimationFrame === 'function'
		? (id) => cancelAnimationFrame(id)
		: (id) => clearTimeout(id);

export class ChilletRenderer {
	/** Milliseconds into the cycle to hold every loader at, or null to run. */
	frozenAt: number | null = null;
	reducedMotion = false;
	readonly targets = new Set<Target>();

	private readonly canvas: OffscreenCanvas | HTMLCanvasElement;
	private readonly gl: WebGL2RenderingContext;
	private readonly parts: GpuPart[];
	private readonly u: Record<(typeof UNIFORMS)[number], WebGLUniformLocation | null>;
	private readonly proj: Float32Array;
	private readonly view: Float32Array;
	private readonly halfHeight: number;
	private frame = 0;
	private lastFrameAt = 0;
	private running = false;

	/** Throws when WebGL2 is unavailable here. */
	constructor(head: Head) {
		this.canvas =
			typeof OffscreenCanvas !== 'undefined'
				? new OffscreenCanvas(1, 1)
				: document.createElement('canvas');
		const gl = this.canvas.getContext('webgl2', {
			alpha: true,
			antialias: true,
			premultipliedAlpha: true,
			powerPreference: 'low-power'
		}) as WebGL2RenderingContext | null;
		if (!gl) throw new Error('no webgl2');
		this.gl = gl;

		const program = gl.createProgram()!;
		gl.attachShader(program, compile(gl, gl.VERTEX_SHADER, VERTEX));
		gl.attachShader(program, compile(gl, gl.FRAGMENT_SHADER, FRAGMENT));
		gl.linkProgram(program);
		if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
			throw new Error(gl.getProgramInfoLog(program) ?? 'program link failed');
		}
		gl.useProgram(program);

		this.parts = head.parts.map((part): GpuPart => {
			const vao = gl.createVertexArray()!;
			gl.bindVertexArray(vao);
			gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
			gl.bufferData(gl.ARRAY_BUFFER, part.vertices, gl.STATIC_DRAW);
			for (const [name, size, offset] of [
				['aPos', 3, 0],
				['aNormal', 3, 12],
				['aUv', 2, 24]
			] as const) {
				const loc = gl.getAttribLocation(program, name);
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
			part.image.close();
			gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
			gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);

			return {
				vao,
				count: part.vertices.length / 8,
				texture,
				alphaCutoff: part.alphaCutoff || 0.01,
				doubleSided: part.doubleSided
			};
		});
		gl.bindVertexArray(null);

		this.u = Object.fromEntries(
			UNIFORMS.map((name) => [name, gl.getUniformLocation(program, name)])
		) as ChilletRenderer['u'];

		const distance = (head.radius / Math.sin(FOV / 2)) * FIT;
		this.proj = perspective(FOV, distance * 0.05, distance * 4);
		this.view = lookAtOrigin([
			-Math.sin(BASE_YAW) * Math.cos(CAMERA_PITCH) * distance,
			Math.sin(CAMERA_PITCH) * distance,
			Math.cos(BASE_YAW) * Math.cos(CAMERA_PITCH) * distance
		]);
		this.halfHeight = head.halfHeight;

		gl.enable(gl.DEPTH_TEST);
		gl.enable(gl.BLEND);
		gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
		gl.cullFace(gl.BACK);
		gl.clearColor(0, 0, 0, 0);
		gl.uniform1i(this.u.uMap, 0);
		gl.uniform1f(this.u.uHalfHeight, head.halfHeight);
	}

	add(target: Target): void {
		this.targets.add(target);
		if (!this.running) {
			this.running = true;
			this.frame = nextFrame(this.tick);
		}
	}

	remove(target: Target): void {
		this.targets.delete(target);
		if (this.targets.size === 0 && this.running) {
			this.running = false;
			cancelFrame(this.frame);
		}
	}

	private tick = (now: number): void => {
		if (!this.running) return;
		this.frame = nextFrame(this.tick);
		if (this.gl.isContextLost() || now - this.lastFrameAt < FRAME_MS - 1) return;
		this.lastFrameAt = now;
		const still = this.reducedMotion && this.frozenAt === null;

		let maxPx = 0;
		for (const t of this.targets) if (t.visible && t.px > maxPx) maxPx = t.px;
		if (maxPx === 0) return;
		const canvas = this.canvas;
		// Square, and never smaller than the largest loader.
		if (canvas.width !== canvas.height || canvas.width < maxPx || canvas.width > maxPx * 2) {
			canvas.width = maxPx;
			canvas.height = maxPx;
		}

		for (const t of this.targets) {
			if (!t.visible || t.px === 0) continue;
			// A still head only needs drawing again when its colors or size change.
			if (still && t.drawn && !t.dirty) continue;
			this.render(t, now, still);
			const px = t.px;
			if (t.ctx.canvas.width !== px) {
				t.ctx.canvas.width = px;
				t.ctx.canvas.height = px;
			}
			t.ctx.clearRect(0, 0, px, px);
			// WebGL's viewport origin is bottom-left; the 2D source rect is top-left.
			t.ctx.drawImage(canvas, 0, canvas.height - px, px, px, 0, 0, px, px);
			t.dirty = false;
			if (!t.drawn) {
				t.drawn = true;
				t.onDrawn();
			}
		}
	};

	private render(t: Target, now: number, still: boolean): void {
		const { gl, u } = this;
		const elapsed = this.frozenAt ?? now - t.startedAt;
		const phase = (elapsed % CHILLET_CYCLE_MS) / CHILLET_CYCLE_MS;
		const sway = still ? 0 : ((elapsed % SWAY_MS) / SWAY_MS) * Math.PI * 2;
		const yaw = Math.sin(sway) * SWAY_YAW;
		const pitch = Math.sin(sway * 2) * 0.05;
		const bob = still ? 0 : Math.sin(phase * Math.PI * 2) * this.halfHeight * 0.04;

		gl.uniformMatrix4fv(u.uProj, false, this.proj);
		gl.uniformMatrix4fv(u.uModelView, false, multiply(this.view, model(yaw, pitch, bob)));
		gl.uniform3fv(u.uDark, t.colors[0]);
		gl.uniform3fv(u.uMid, t.colors[1]);
		gl.uniform3fv(u.uLight, t.colors[2]);
		gl.uniform1f(u.uFill, still ? 1.2 : ease(Math.min(phase / 0.55, 1)) * 1.3 - 0.15);
		gl.uniform1f(u.uDrain, still ? -0.2 : ease(Math.max((phase - 0.5) / 0.5, 0)) * 1.3 - 0.15);
		gl.uniform1f(u.uTime, elapsed / 1000);

		gl.viewport(0, 0, t.px, t.px);
		gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
		for (const part of this.parts) {
			if (part.doubleSided) gl.disable(gl.CULL_FACE);
			else gl.enable(gl.CULL_FACE);
			gl.uniform1f(u.uAlphaCutoff, part.alphaCutoff);
			gl.bindTexture(gl.TEXTURE_2D, part.texture);
			gl.bindVertexArray(part.vao);
			gl.drawArrays(gl.TRIANGLES, 0, part.count);
		}
		gl.bindVertexArray(null);
	}
}
