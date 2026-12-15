import * as THREE from 'three';

// All custom layers use Mercator axes, with north along -Y and up along Z.
export const SUN = [0.3, -0.5, 1] as const;

export function addDaylight(scene: THREE.Scene, strength = 1) {
	const sky = new THREE.HemisphereLight(0xe4f3ff, 0x97846d, 1.35 * strength);
	sky.position.set(0, 0, 1);
	const key = new THREE.DirectionalLight(0xfff0d8, 1.85 * strength);
	key.position.set(...SUN);
	scene.add(new THREE.AmbientLight(0xffffff, 1.2 * strength), sky, key);
}
