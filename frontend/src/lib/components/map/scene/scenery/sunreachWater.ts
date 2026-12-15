import * as THREE from 'three';
import { pixelToMercator } from '../../geo/mercator';
import { SUNREACH } from '../../geo/sunreach';
import { worldToPixel } from '../../geo/utils';

// The illustrated atlas paints the floating islands on the ocean, too. Cover
// that printing in 3D with a feathered sample of open water immediately south.
// Keep the original atlas texture for the islands themselves and for 2D.
export function sunreachWater(scenery: THREE.ShaderMaterial) {
	const { minX, minY, maxX, maxY } = SUNREACH;
	const [left, top] = pixelToMercator(...worldToPixel(maxX, minY, 'MainMap'));
	const [right, bottom] = pixelToMercator(...worldToPixel(minX, maxY, 'MainMap'));
	const [, south] = pixelToMercator(...worldToPixel(-995000, minY, 'MainMap'));
	const geometry = new THREE.PlaneGeometry(right - left, bottom - top);
	const { uMap, uHasMap, uOpacity, uFogNear, uFogFar, uFogColor, uFogCenter } = scenery.uniforms;
	const material = new THREE.ShaderMaterial({
		uniforms: {
			uMap,
			uHasMap,
			uOpacity,
			uFogNear,
			uFogFar,
			uFogColor,
			uFogCenter,
			uWater: { value: new THREE.Vector2(bottom, south) },
			uFade: { value: 0 }
		},
		transparent: true,
		side: THREE.DoubleSide,
		forceSinglePass: true,
		depthWrite: false,
		polygonOffset: true,
		polygonOffsetFactor: -1,
		polygonOffsetUnits: -2,
		vertexShader: `
			varying vec2 vWorld;
			varying vec2 vUv;
			void main() {
				vec4 world = modelMatrix * vec4(position, 1.0);
				vWorld = world.xy;
				vUv = uv;
				gl_Position = projectionMatrix * viewMatrix * world;
			}
		`,
		fragmentShader: `
			uniform sampler2D uMap;
			uniform float uHasMap, uOpacity, uFade, uFogNear, uFogFar;
			uniform vec2 uWater, uFogCenter;
			uniform vec3 uFogColor;
			varying vec2 vWorld;
			varying vec2 vUv;
			void main() {
				vec2 edges = min(vUv, 1.0 - vUv);
				float alpha = smoothstep(0.0, 0.065, min(edges.x, edges.y));
				vec2 sampleUv = vec2(vWorld.x, mix(uWater.x, uWater.y, vUv.y));
				vec4 texel = texture2D(uMap, sampleUv);
				vec3 water = mix(vec3(0.05, 0.133, 0.23), texel.rgb, texel.a * uHasMap);
				if (uFogFar > 0.0) {
					float fog = smoothstep(uFogNear, uFogFar, distance(vWorld, uFogCenter));
					water = mix(water, uFogColor, fog);
				}
				gl_FragColor = vec4(water, alpha * uOpacity * uFade);
			}
		`
	});
	const mesh = new THREE.Mesh(geometry, material);
	mesh.position.set((left + right) / 2, (top + bottom) / 2, 0);
	mesh.renderOrder = -1;
	return mesh;
}
