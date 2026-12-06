import * as m from '$i18n/messages';
import { RANDOM_PASSIVE } from '$lib/breeding/types';
import { passiveSkillsData } from '$lib/data/passiveSkills.svelte';

export function palSkillName(asset: string): string {
	if (asset === RANDOM_PASSIVE) return m.breeding_random_passive();
	const skill = passiveSkillsData.getByKey(asset);
	return skill?.localized_name ?? asset;
}

/** `45m`, `2h 15m`, `1d 4h` — rounded, never more than two units. */
export function formatBreedingDuration(seconds: number): string {
	if (!Number.isFinite(seconds) || seconds <= 0) return '0m';
	const minutes = Math.max(1, Math.round(seconds / 60));
	if (minutes < 60) return `${minutes}m`;
	const hours = minutes / 60;
	// Past a day, "1d 4h" reads more naturally than "28h 0m".
	if (hours < 24) return `${Math.floor(hours)}h ${minutes % 60}m`;
	return `${Math.floor(hours / 24)}d ${Math.floor(hours % 24)}h`;
}

/** Odds shrink fast down a chain, so keep more digits as they get smaller. */
export function formatBreedingChance(chance: number): string {
	// Snap to a thousandth of a percent first: `0.0185 * 100` is 1.84999…, and
	// that float noise would otherwise flip the last shown digit.
	const percent = Math.round(chance * 100_000) / 1000;
	if (percent >= 10) return `${Math.round(percent)}%`;
	if (percent >= 1) return `${percent.toFixed(1)}%`;
	// Below 0.1% a third digit is the only one that says anything; drop it when it's a zero.
	return `${percent.toFixed(3).replace(/\.?0+$/, '')}%`;
}
