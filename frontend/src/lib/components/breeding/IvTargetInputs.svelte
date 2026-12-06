<script lang="ts">
	// The three IV thresholds the result must reach. Empty means "don't care", which is also
	// what the backend treats 0 as.
	import * as m from '$i18n/messages';
	import type { IvTarget } from '$lib/breeding/types';

	let { value = {}, onchange }: { value?: IvTarget; onchange?: (next: IvTarget) => void } =
		$props();

	const STATS = [
		{ key: 'hp', label: () => m.breeding_iv_hp() },
		{ key: 'attack', label: () => m.breeding_iv_attack() },
		{ key: 'defense', label: () => m.breeding_iv_defense() }
	] as const;

	function set(key: 'hp' | 'attack' | 'defense', raw: string) {
		const parsed = Number.parseInt(raw, 10);
		const next = Number.isFinite(parsed) ? Math.min(100, Math.max(0, parsed)) : null;
		onchange?.({ ...value, [key]: next });
	}
</script>

<div class="grid grid-cols-3 gap-1.5">
	{#each STATS as stat (stat.key)}
		<label class="block">
			<span class="text-surface-400 mb-1 block text-[10px] font-semibold tracking-wider uppercase">
				{stat.label()}
			</span>
			<input
				type="number"
				min="0"
				max="100"
				placeholder={m.breeding_any()}
				value={value[stat.key] ?? ''}
				oninput={(e) => set(stat.key, e.currentTarget.value)}
				class="input w-full text-xs"
			/>
		</label>
	{/each}
</div>
