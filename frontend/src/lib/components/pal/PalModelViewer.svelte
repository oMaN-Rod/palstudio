<script lang="ts">
	import Spinner from '$lib/components/ui/spinner/Spinner.svelte';
	import * as THREE from 'three';
	import { skinsFor } from './skinPreview';
	import type { Snippet } from 'svelte';
	import {
		onPalMeshLoaded,
		palMeshFailed,
		palModelUrl,
		requestPalMesh
	} from '$components/map/scene/pal/palMeshLibrary';
	import { fitDistance, palBounds } from './palViewer';
	import { PalSpin } from './palSpin';
	import * as m from '$i18n/messages';

	let {
		characterKey,
		fallback
	}: {
		characterKey: string;
		fallback?: Snippet;
	} = $props();

	const FOV = 35;
	// Slightly down rather than level, so it reads as a display stand instead of a mugshot.
	const ELEVATION = (8 * Math.PI) / 180;

	const spin = new PalSpin();

	let status = $state<'loading' | 'ready' | 'unavailable'>('loading');
	// $state.raw: three.js objects are deeply structured, and $state's proxying breaks three's own identity checks.
	let stage = $state.raw<THREE.Group | null>(null);
	let source = $state.raw<THREE.Object3D | null>(null);
	let camera: THREE.PerspectiveCamera | null = null;
	let radius = 1;

	const skins = $derived(skinsFor(characterKey));
	// A preview is local to this viewer and never writes to the save.
	let selected = $state('');
	const preview = $derived(skins.find((skin) => skin.id === selected));
	const modelKey = $derived(preview?.id ?? characterKey);
	const modelUrl = $derived(palModelUrl(modelKey));
	$effect(() => {
		void characterKey;
		selected = '';
	});

	function place() {
		if (!camera) return;
		const distance = fitDistance(radius, FOV, camera.aspect);
		camera.position.set(0, Math.sin(ELEVATION) * distance, Math.cos(ELEVATION) * distance);
		camera.near = Math.max(distance - radius * 2, distance / 100);
		camera.far = distance + radius * 4;
		camera.lookAt(0, 0, 0);
		camera.updateProjectionMatrix();
	}

	function mount(canvas: HTMLCanvasElement) {
		const renderer = new THREE.WebGLRenderer({ canvas, antialias: true, alpha: true });
		renderer.setClearAlpha(0);
		renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));

		const scene = new THREE.Scene();
		const group = new THREE.Group();
		scene.add(group);

		scene.add(new THREE.AmbientLight(0xffffff, 1.8));
		// Unlike palLayer, this scene keeps three's default +y up, so HemisphereLight needs no position correction.
		scene.add(new THREE.HemisphereLight(0xffffff, 0x8899aa, 1.1));
		const key = new THREE.DirectionalLight(0xffffff, 1.6);
		key.position.set(0.5, 0.9, 1);
		scene.add(key);
		const fill = new THREE.DirectionalLight(0xffffff, 0.5);
		fill.position.set(-0.8, 0.2, -0.6);
		scene.add(fill);

		camera = new THREE.PerspectiveCamera(FOV, 1, 1, 1000);

		function resize() {
			const width = canvas.clientWidth || 1;
			const height = canvas.clientHeight || 1;
			renderer.setSize(width, height, false);
			if (camera) camera.aspect = width / height;
			place();
		}
		const observer = new ResizeObserver(resize);
		observer.observe(canvas);
		resize();

		let previous = 0;
		let frame = requestAnimationFrame(function tick(now) {
			frame = requestAnimationFrame(tick);
			spin.advance(previous ? now - previous : 0);
			previous = now;
			group.rotation.y = spin.angle;
			if (camera) renderer.render(scene, camera);
		});

		stage = group;

		return () => {
			cancelAnimationFrame(frame);
			observer.disconnect();
			stage = null;
			camera = null;
			// Geometries/materials belong to palMeshLibrary's cache (clone() doesn't copy them); only the renderer and its GL context are ours to free.
			renderer.dispose();
			renderer.forceContextLoss();
		};
	}

	$effect(() => {
		// Cleared first so selecting a second Pal drops the first immediately instead of spinning on under the loading spinner.
		source = null;
		if (!modelUrl) {
			status = 'unavailable';
			return;
		}
		status = 'loading';

		const attempt = () => {
			const loaded = requestPalMesh(modelKey);
			if (loaded) {
				source = loaded;
				status = 'ready';
				return true;
			}
			if (palMeshFailed(modelKey)) {
				status = 'unavailable';
				return true;
			}
			return false;
		};

		if (attempt()) return;
		const off = onPalMeshLoaded(() => {
			if (attempt()) off();
		});
		return off;
	});

	$effect(() => {
		const group = stage;
		const loaded = source;
		if (!group || !loaded) return;

		// requestPalMesh returns one cached Object3D per key; an Object3D has only one parent, so it must be cloned rather than added directly.
		const model = loaded.clone();
		const bounds = palBounds(model);
		// Group rotates about its own origin, so the model must be centred on it or the Pal orbits rather than spins.
		model.position.sub(bounds.centre);
		radius = bounds.radius;
		group.add(model);
		place();

		return () => {
			group.remove(model);
		};
	});
</script>

<div class="relative size-full">
	{#if status === 'unavailable'}
		{#if preview?.image}
			<img class="size-full object-contain pb-10" src={preview.image} alt={preview.id} />
		{:else}
			{@render fallback?.()}
		{/if}
	{:else}
		<canvas
			{@attach mount}
			class="size-full cursor-grab touch-none active:cursor-grabbing"
			aria-label={m.pal_3d_model()}
			onpointerdown={(event) => {
				event.currentTarget.setPointerCapture(event.pointerId);
				spin.pointerDown(event.clientX, event.timeStamp);
			}}
			onpointermove={(event) => spin.pointerMove(event.clientX, event.timeStamp)}
			onpointerup={() => spin.pointerUp()}
			onpointercancel={() => spin.pointerUp()}
		></canvas>
		{#if status === 'loading'}
			<div class="absolute inset-0 flex items-center justify-center">
				<Spinner size="size-8" />
			</div>
		{/if}
	{/if}
	{#if skins.length}
		<div
			class="absolute bottom-1 left-1/2 flex max-w-full -translate-x-1/2 gap-1 rounded-lg bg-black/60 p-1"
			role="group"
			aria-label={m.appearance()}
		>
			<button
				type="button"
				class="size-8 rounded-md text-white aria-pressed:bg-white/25"
				aria-pressed={!preview}
				aria-label={m.pal_3d_model()}
				onclick={() => (selected = '')}>3D</button
			>
			{#each skins as skin (skin.id)}
				<button
					type="button"
					class="size-8 rounded-md aria-pressed:ring-2 aria-pressed:ring-white"
					aria-label={skin.id}
					title={skin.id}
					aria-pressed={selected === skin.id}
					onclick={() => (selected = skin.id)}
				>
					<img class="size-full object-contain" src={skin.image} alt="" />
				</button>
			{/each}
		</div>
	{/if}
</div>
