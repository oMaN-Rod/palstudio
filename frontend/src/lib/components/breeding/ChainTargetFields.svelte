<script lang="ts">
	// "What do you want the result to be": species, gender, passives and IVs. Shared by the list
	// view's controls card and the graph view's side panel so the two can't drift apart.
	import * as m from '$i18n/messages';
	import PalPicker from './PalPicker.svelte';
	import PassiveMultiPicker from './PassiveMultiPicker.svelte';
	import IvTargetInputs from './IvTargetInputs.svelte';
	import type { BreedablePal } from '$lib/breeding/types';
	import { defaultChainSettings, type ChainSettings } from '$lib/breeding/settings';

	let {
		settings = $bindable(defaultChainSettings()),
		pals = []
	}: { settings?: ChainSettings; pals?: BreedablePal[] } = $props();

	const label = 'text-surface-400 mb-1 block text-xs font-semibold tracking-wider uppercase';
	// A pal has four passive slots, so the unwanted ones can only use what the
	// required passives leave over.
	const unwantedOptions = $derived(
		Array.from({ length: Math.max(0, 4 - settings.requiredPassives.length) + 1 }, (_, n) => n)
	);

	// A species with a 0% gender can never satisfy that ask; grey the option out
	// instead of letting the search come back empty with no explanation.
	const genderProb = $derived(
		settings.target ? (pals.find((p) => p.tribe === settings.target)?.gender_prob ?? null) : null
	);
</script>

<div class="space-y-2.5">
	<div>
		<span class={label}>{m.breeding_target()}</span>
		<PalPicker {pals} value={settings.target} onselect={(tribe) => (settings.target = tribe)} />
	</div>

	<div>
		<span class={label}>{m.breeding_gender()}</span>
		<select
			class="input w-full text-xs"
			value={settings.gender ?? ''}
			onchange={(e) => (settings.gender = e.currentTarget.value || null)}
		>
			<option value="">{m.breeding_any_gender()}</option>
			<option value="Male" disabled={genderProb !== null && genderProb.male === 0}>
				{m.breeding_male()}
			</option>
			<option value="Female" disabled={genderProb !== null && genderProb.female === 0}>
				{m.breeding_female()}
			</option>
		</select>
	</div>

	<div>
		<span class={label}>{m.breeding_required_passives()}</span>
		<PassiveMultiPicker
			value={settings.requiredPassives}
			onchange={(next) => {
				settings.requiredPassives = next;
				// The cap can't exceed the slots left over once the wanted passives are in.
				settings.maxUnwanted = Math.min(settings.maxUnwanted, 4 - next.length);
			}}
		/>
		<p class="text-surface-400 mt-1 text-[10px]">{m.breeding_required_passives_hint()}</p>
	</div>

	{#if settings.requiredPassives.length}
		<div>
			<span class={label}>{m.breeding_max_unwanted()}</span>
			<select
				class="input w-full text-xs"
				value={String(settings.maxUnwanted)}
				onchange={(e) => (settings.maxUnwanted = Number(e.currentTarget.value))}
			>
				{#each unwantedOptions as n (n)}
					<option value={String(n)}>
						{n === 0 ? m.breeding_unwanted_none() : m.breeding_unwanted_up_to({ n })}
					</option>
				{/each}
			</select>
			<p class="text-surface-400 mt-1 text-[10px]">{m.breeding_max_unwanted_hint()}</p>
		</div>
	{/if}

	<div>
		<span class={label}>{m.breeding_iv_targets()}</span>
		<IvTargetInputs value={settings.ivs} onchange={(next) => (settings.ivs = next)} />
	</div>
</div>
