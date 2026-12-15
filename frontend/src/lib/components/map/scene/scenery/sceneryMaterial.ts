// Per-fragment shading for scenery instances: samples the map raster directly in
// the fragment shader (rather than one flat colour per instance) and shades with a
// wrap-ambient key light plus a slope-driven cliff blend.
import { rockDetailTexture } from './rockDetail';
import { SUN } from '../daylight';
import * as THREE from 'three';

export const SCENERY_AMBIENT = 0.76;
// How far a cliff face is pulled toward its own luminance and darkened beneath the
// ground it belongs to, so it reads as recessed rather than as a pale slab.
export const SCENERY_CLIFF_DESAT = 0.6;
export const SCENERY_CLIFF_DARKEN = 0.95;
// Matches MapLibre's raster-brightness-min remap (out = min + (1-min)*in) so scenery
// and the raster under it stay tonally identical; dark biomes otherwise crush to black.
export const SCENERY_LIFT = 0.14;
// Cool grey, not warm stone: this multiplies the sampled biome colour, so a warm
// value pushes every rock face toward khaki. Blue exceeds red to counteract that.
export const SCENERY_CLIFF_COLOR = 0xbcc6d6;
export const SCENERY_CLIFF_START = 0.55;
export const SCENERY_CLIFF_END = 0.9;
export const SCENERY_SUN = SUN;

const VERTEX_SHADER = `
uniform float uRockFrequency;
varying vec2 vMapUv;
varying vec2 vRockUv;
varying vec3 vNormalW;
void main() {
	vec4 wp = modelMatrix * instanceMatrix * vec4(position, 1.0);
	vMapUv = wp.xy;
	// Oblique world projection includes height, so a vertical face doesn't
	// stretch a single row of the map texture all the way down a cliff.
	vRockUv = vec2(wp.x + 0.61 * wp.y, wp.y - 0.43 * wp.x + 2.4 * wp.z) * uRockFrequency;
	// Inverse-transpose for rotation times non-uniform scale, without inverting
	// a tiny Mercator matrix. Rescale first to avoid mobile float underflow.
	mat3 basis = mat3(instanceMatrix) * 100000.0;
	vec3 lengths = vec3(dot(basis[0],basis[0]),dot(basis[1],basis[1]),dot(basis[2],basis[2]));
	vNormalW = normalize(basis * (normal / max(lengths,vec3(1e-12))));
	gl_Position = projectionMatrix * viewMatrix * wp;
}
`;

const FRAGMENT_SHADER = `
uniform sampler2D uMap;
uniform sampler2D uRock;
uniform float uRockFrequency;
uniform float uHasMap;
uniform vec3 uBase;
uniform vec3 uSun;
uniform float uAmbient;
uniform vec3 uCliff;
uniform float uCliffStart;
uniform float uCliffEnd;
uniform float uCliffDesat;
uniform float uCliffDarken;
uniform float uLift;
uniform float uOpacity;
// Distance fog, in mercator units from the view centre: scenery fades into the
// haze between uFogNear and uFogFar, so the draw-distance edge is a fade rather
// than a hard line. uFogFar <= 0 turns it off.
uniform vec2 uFogCenter;
uniform float uFogNear;
uniform float uFogFar;
uniform vec3 uFogColor;
varying vec2 vMapUv;
varying vec2 vRockUv;
varying vec3 vNormalW;
void main() {
	vec4 sampleColor = uHasMap > 0.5 ? texture2D(uMap, vMapUv) : vec4(0.);
	vec3 base = mix(uBase, sampleColor.rgb, sampleColor.a);
	base = uLift + (1.0 - uLift) * base;
	vec3 n = normalize(vNormalW);
	float slope = 1.0 - clamp(abs(n.z), 0.0, 1.0);
	float cliff = smoothstep(uCliffStart, uCliffEnd, slope);
	// Rock is derived from the biome colour rather than laid over it: desaturate
	// toward luminance, tint, then darken. Purely multiplicative, so a face can
	// never come out brighter than the ground it belongs to.
	float lum = dot(base, vec3(0.2126, 0.7152, 0.0722));
	vec3 rock = mix(base, vec3(lum), uCliffDesat) * uCliff * uCliffDarken;
	base = mix(base, rock, cliff);
	// Sky fill on exposed faces, cool indirect light under overhangs.
	if (uRockFrequency > 0.0) {
		float relief = texture2D(uRock, vRockUv).r - 0.5;
		base *= 1.0 + relief * mix(0.16, 0.55, slope);
	}
	float key = clamp(0.22 + 0.85 * dot(n, normalize(uSun)), 0.0, 1.0);
	float sky = 0.5 + 0.5 * n.z;
	vec3 fill = mix(vec3(0.74, 0.79, 0.86), vec3(1.0, 1.015, 1.04), sky);
	vec3 lit = base * (uAmbient * fill + (1.0 - uAmbient) * key * vec3(1.09, 1.04, 0.94));
	if (uFogFar > 0.0) {
		float fog = smoothstep(uFogNear, uFogFar, distance(vMapUv, uFogCenter));
		lit = mix(lit, uFogColor, fog);
	}
	gl_FragColor = vec4(lit, uOpacity);
}
`;

export function createSceneryMaterial(): THREE.ShaderMaterial {
	const material = new THREE.ShaderMaterial({
		uniforms: {
			uMap: { value: null },
			uRock: { value: rockDetailTexture() },
			uRockFrequency: { value: 0 },
			uHasMap: { value: 0 },
			uBase: { value: new THREE.Color(0x8a8578).convertLinearToSRGB() },
			uSun: { value: new THREE.Vector3(...SCENERY_SUN) },
			uAmbient: { value: SCENERY_AMBIENT },
			uCliff: { value: new THREE.Color(SCENERY_CLIFF_COLOR) },
			uCliffStart: { value: SCENERY_CLIFF_START },
			uCliffEnd: { value: SCENERY_CLIFF_END },
			uCliffDesat: { value: SCENERY_CLIFF_DESAT },
			uCliffDarken: { value: SCENERY_CLIFF_DARKEN },
			uLift: { value: SCENERY_LIFT },
			uOpacity: { value: 1 },
			uFogCenter: { value: new THREE.Vector2() },
			uFogNear: { value: 0 },
			uFogFar: { value: 0 },
			uFogColor: { value: new THREE.Color(SCENERY_FOG_COLOR).convertLinearToSRGB() }
		},
		vertexShader: VERTEX_SHADER,
		fragmentShader: FRAGMENT_SHADER
	});
	material.addEventListener('dispose', () => material.uniforms.uRock.value.dispose());
	return material;
}

// The haze far scenery fades into; matches the terrain fog (see Map.svelte's sky).
export const SCENERY_FOG_COLOR = 0x8fa3b4;

// `far <= 0` disables the fog. All values in mercator units.
export function setSceneryMaterialFog(
	material: THREE.ShaderMaterial,
	center: { x: number; y: number } | null,
	near: number,
	far: number
): void {
	if (!center || !(far > 0)) {
		material.uniforms.uFogFar.value = 0;
		return;
	}
	(material.uniforms.uFogCenter.value as THREE.Vector2).set(center.x, center.y);
	material.uniforms.uFogNear.value = Math.min(near, far);
	material.uniforms.uFogFar.value = far;
}

export function setSceneryMaterialFogColor(material: THREE.ShaderMaterial, color: string | number): void {
	(material.uniforms.uFogColor.value as THREE.Color).set(color).convertLinearToSRGB();
}

export function setSceneryMaterialMap(material: THREE.ShaderMaterial, texture: THREE.Texture | null): void {
	material.uniforms.uMap.value = texture;
	material.uniforms.uHasMap.value = texture ? 1 : 0;
}

// depthWrite stays true so rock instances within the one InstancedMesh depth-test
// correctly against each other.
export function setSceneryMaterialOpacity(material: THREE.ShaderMaterial, opacity: number): void {
	material.uniforms.uOpacity.value = opacity;
	const blended = opacity < 1;
	if (material.transparent !== blended) {
		material.transparent = blended;
		material.needsUpdate = true;
	}
}
