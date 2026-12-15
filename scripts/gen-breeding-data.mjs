// Regenerates the breeding formula table and distance map in data/json/.
//
// REFERENCE IMPLEMENTATION: palcalc (.OtherTools/palcalc, PalCalc.GenDB/PalBreedingCalculator.cs).
// Its child-species rules were reverse-engineered from the Palworld 1.0.5.102999 binary - see its
// PALWORLD-BREEDING-MECHANICS.md - and this script follows them exactly. It is the
// PalStudio-side twin for as long as PalStudio's data/json is fed by hand-run generators.
//
// Algorithm:
//   * roster   - every tribe in `breeding.pal_info`, plus standalone pals that pals.json carries
//                but pal_info dropped (see `restoreDroppedPals`)
//   * universe - pals with a real CombiRank (0 < rank < the 9999 sentinel). These can be PARENTS.
//   * pool     - universe minus unique-combo children minus IgnoreCombi pals. Only these can be
//                the RESULT of the rank formula.
//   * every unordered pair of parents - self-pairs included - goes recipe first, then the rank
//     formula: childPower = floor((rankA + rankB + 1) / 2) and the child is the pool pal nearest
//     to it. Ties go to the higher combi_duplicate_priority, then to the earlier table row.
//   * MinBreedingSteps: dist(a,a)=0, 1 for direct children, else 1 + min over breedable
//     children; unreachable = 10000 (palcalc sentinel)
//
// History:
//   * The legacy PST table dropped every pair with an IgnoreCombi parent (~12k rows), which is
//     why Bastigor + Chikipi -> Felbat reported no results. IgnoreCombi pals are still full
//     participants as PARENTS.
//   * IgnoreCombi was then (wrongly) also ignored for the result pool, so KingWhale + KingWhale
//     reported KingWhale and WorldTreeDragon showed up as a formula child. The game skips
//     IgnoreCombi pals when it picks a child by rank; a recipe can still produce them.
//   * Self-pairs used to be short-circuited to "breeds true". The game runs them through the
//     same recipe -> rank path, which matters for the pals above and for tied ranks
//     (PlantSlime_Flower + PlantSlime_Flower -> PlantSlime).
//   * pal_info dropped PlantSlime_Flower (it shares tribe PlantSlime with Gumoss), so all 299 of
//     its pairs were missing.
//
// Usage:  node scripts/gen-breeding-data.mjs
//         PALCALC_DIR=/path/to/palcalc node scripts/gen-breeding-data.mjs   (adds parity checks)

import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const dataDir = join(repoRoot, 'data', 'json');
const palcalcDir = process.env.PALCALC_DIR;

const UNREACHABLE = 10000;
const SENTINEL_RANK_FLOOR = 9000;

const load = (p) => JSON.parse(readFileSync(p, 'utf8'));
const breedingPath = join(dataDir, 'breeding.json');
const distancePath = join(dataDir, 'breeding_distance.json');

const breeding = load(breedingPath);
const gamePals = load(join(dataDir, 'pals.json'));
const localizedPals = load(join(dataDir, 'l10n', 'en', 'pals.json'));

// --- optional palcalc cross-reference ----------------------------------------

let palcalc = null;
if (palcalcDir && existsSync(join(palcalcDir, 'PalCalc.Model', 'db.json'))) {
	const db = load(join(palcalcDir, 'PalCalc.Model', 'db.json'));
	palcalc = {
		byName: new Map(db.Pals.map((p) => [p.InternalName, p])),
		rows: load(join(palcalcDir, 'PalCalc.Model', 'breeding.json')).Breeding,
	};
}

const pcOf = (t) => {
	if (!palcalc) return undefined;
	return palcalc.byName.get(t) ?? palcalc.byName.get(t.toLowerCase());
};

// --- roster ------------------------------------------------------------------
//
// DT_PalMonsterParameter keys rows by CharacterID, but BreedingParser de-dupes them by TRIBE so
// numbered GYM/quest forms of one pal don't double every pair. That rule also swallows a
// standalone pal which merely shares its tribe with another row: PlantSlime_Flower (the
// flower-crowned Gumoss) has tribe PlantSlime, so it collapsed into Gumoss and vanished.
//
// Restore any dropped row that passes palcalc's catalog filters. The last rule is what keeps
// `Sheepball` out - pals.json spells that row's key differently from the `SheepBall` already in
// pal_info, so it is the same pal, not a new one.

// palcalc spells these markers with ordinal `Contains`; compare both sides in upper case.
const FORM_MARKERS = ['QUEST', 'PREDATOR', 'POLICE'];
const isStandalonePal = (id, p) =>
	p.is_pal === true &&
	!p.is_boss &&
	!p.is_tower_boss &&
	!p.is_raid_boss &&
	!p.disabled &&
	!/^GYM_/i.test(id) &&
	!/^SUMMON_/i.test(id) &&
	!/_Oilrig$/i.test(id) &&
	!FORM_MARKERS.some((marker) => id.toUpperCase().includes(marker)) &&
	p.rarity > 0 &&
	p.walk_speed > 0 &&
	p.run_speed > 0 &&
	p.combi_rank > 0;

function restoreDroppedPals(palInfo) {
	const known = new Map(Object.keys(palInfo).map((t) => [t.toLowerCase(), t]));
	const restored = [];
	for (const [id, p] of Object.entries(gamePals)) {
		if (id in palInfo) continue;
		if (known.has(id.toLowerCase())) continue;
		if (!isStandalonePal(id, p)) continue;
		// A form of an existing tribe inherits the base row's breeding flags; pals.json has no
		// IgnoreCombi column of its own.
		const base = palInfo[p.tribe] ?? palInfo[known.get(p.tribe?.toLowerCase())];
		palInfo[id] = {
			name: localizedPals[id]?.localized_name ?? id,
			combi_rank: p.combi_rank,
			rarity: p.rarity,
			ignore_combi: base?.ignore_combi ?? false,
			// Same convention the parser emits (T_{Tribe}_icon_normal.webp).
			icon: `/icons/pals/T_${id}_icon_normal.webp`,
		};
		known.set(id.toLowerCase(), id);
		restored.push(id);
	}
	// pal_info is keyed in ordinal order; keep it that way so the diff stays reviewable.
	const sorted = Object.fromEntries(
		Object.entries(palInfo).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)),
	);
	for (const key of Object.keys(palInfo)) delete palInfo[key];
	Object.assign(palInfo, sorted);
	return restored;
}

// The game also lists unreleased species and individual raid boss limbs.
// Keep established save IDs and admit new standalone Pals from the roster.
const metaPath = join(dataDir, 'breeding_meta.json');
const meta = load(metaPath);
const canonical = new Map(Object.keys(meta.gender_prob).map(id => [id.toLowerCase(), id]));
for (const [id, pal] of Object.entries(gamePals)) {
	if (isStandalonePal(id, pal) && !canonical.has(id.toLowerCase())) canonical.set(id.toLowerCase(), id);
}
const normalize = id => canonical.get(id.toLowerCase());
breeding.pal_info = Object.fromEntries(Object.entries(breeding.pal_info)
	.filter(([id]) => normalize(id)).map(([id, info]) => [normalize(id), info]));
breeding.unique_combos = breeding.unique_combos
	.map(row => ({ ...row, parent_a: normalize(row.parent_a), parent_b: normalize(row.parent_b), child: normalize(row.child) }))
	.filter(row => row.parent_a && row.parent_b && row.child);
breeding.child_to_parents_unique = {};
for (const { child, ...pair } of breeding.unique_combos) {
	(breeding.child_to_parents_unique[child] ??= []).push(pair);
}
const restored = restoreDroppedPals(breeding.pal_info);
const byId = new Map(Object.entries(gamePals).map(([id, pal]) => [id.toLowerCase(), pal]));
for (const [id, info] of Object.entries(breeding.pal_info)) {
	const pal = byId.get(id.toLowerCase());
	if (pal && pal.male_probability >= 0 && pal.male_probability <= 100) {
		const male = pal.male_probability;
		meta.gender_prob[id] = { male: male / 100, female: (100 - male) / 100 };
		meta.breedable_genders[id] = male === 0 ? 'FEMALE' : male === 100 ? 'MALE' : 'BOTH';
	}
	meta.display_names[id] = info.name;
}

const tribes = Object.keys(breeding.pal_info);
const rankOf = (t) => {
	const r = breeding.pal_info[t].combi_rank;
	if (typeof r !== 'number') throw new Error(`pal_info[${t}] has no combi_rank`);
	return r;
};
const ignoreCombiOf = (t) => breeding.pal_info[t].ignore_combi === true;

// --- unique combos -----------------------------------------------------------

const pairKey = (a, b) => (a <= b ? `${a}\u0001${b}` : `${b}\u0001${a}`);
const splitPair = (k) => k.split('\u0001');
const uniqueByPair = new Map();
for (const c of breeding.unique_combos) {
	const k = pairKey(c.parent_a, c.parent_b);
	if (!uniqueByPair.has(k)) uniqueByPair.set(k, []);
	uniqueByPair.get(k).push(c);
}
const uniqueChildren = new Set(breeding.unique_combos.map((c) => c.child));

// --- formula universe, pool, tie-breaks --------------------------------------

const universe = tribes.filter((t) => rankOf(t) > 0 && rankOf(t) < SENTINEL_RANK_FLOOR);
const excluded = tribes.filter((t) => !universe.includes(t));
const pool = universe.filter((t) => !uniqueChildren.has(t) && !ignoreCombiOf(t));
const isVariant = (t) => t.includes('_');
// The game breaks a rank tie by table order. The parser doesn't record row order, so stand-ins:
// the row whose key IS the tribe comes before a form that merely shares it, then the base pal
// before an element variant. The palcalc tie check below proves this against real row order.
const isFormOfTribe = (t) => {
	const own = gamePals[t]?.tribe;
	return typeof own === 'string' && own.length > 0 && own.toLowerCase() !== t.toLowerCase();
};
const priorityOf = (t) => {
	// The parser's combi_duplicate_priority when pal_info carries it. Every pool member in the
	// current game data uses rank*100 (the exceptions are all unique-combo children, which never
	// sit in the pool) - the palcalc priority check fails loudly if that ever stops holding.
	const explicitPriority = breeding.pal_info[t].combi_duplicate_priority;
	if (typeof explicitPriority === 'number') return explicitPriority;
	return rankOf(t) * 100;
};

const cmpQuad = (x, y) =>
	x[0] - y[0] ||
	x[1] - y[1] ||
	x[2] - y[2] ||
	x[3] - y[3] ||
	(x[4] < y[4] ? -1 : x[4] > y[4] ? 1 : 0);

const poolKeys = pool.map((t) => [
	rankOf(t),
	-priorityOf(t),
	isFormOfTribe(t) ? 1 : 0,
	isVariant(t) ? 1 : 0,
	t,
]);

// Nearest pool pal to `childPower`. `keys` lets callers substitute another tie-break order.
const formulaChild = (a, b, keys = poolKeys) => {
	const childPower = Math.floor((rankOf(a) + rankOf(b) + 1) / 2);
	let best = null;
	for (const key of keys) {
		const cand = [Math.abs(key[0] - childPower), key[1], key[2], key[3], key[4]];
		if (!best || cmpQuad(cand, best.key) < 0) best = { key: cand, tribe: key[4] };
	}
	return best.tribe;
};

// --- rebuild child_to_parents_formula ----------------------------------------

const formulaRows = new Map();
for (let i = 0; i < universe.length; i++) {
	for (let j = i; j < universe.length; j++) {
		const a = universe[i];
		const b = universe[j];
		if (uniqueByPair.has(pairKey(a, b))) continue;
		const child = formulaChild(a, b);
		if (!formulaRows.has(child)) formulaRows.set(child, []);
		formulaRows.get(child).push(pairKey(a, b));
	}
}

const childToParentsFormula = {};
for (const child of [...formulaRows.keys()].sort()) {
	childToParentsFormula[child] = formulaRows
		.get(child)
		.sort()
		.map((k) => {
			const [p1, p2] = splitPair(k);
			return { parent_a: p1, parent_b: p2 };
		});
}

// --- regenerate breeding_distance.json ---------------------------------------

const childrenOf = new Map(tribes.map((t) => [t, new Set([t])]));
const addEdge = (a, b, child) => {
	if (!childrenOf.has(a) || !childrenOf.has(b)) return;
	childrenOf.get(a).add(child);
	childrenOf.get(b).add(child);
};
for (const [child, pairs] of Object.entries(childToParentsFormula))
	for (const { parent_a, parent_b } of pairs) addEdge(parent_a, parent_b, child);
for (const c of breeding.unique_combos) addEdge(c.parent_a, c.parent_b, c.child);

const dist = new Map(
	tribes.map((t) => [t, new Map(tribes.map((u) => [u, t === u ? 0 : UNREACHABLE]))]),
);
for (const [start, kids] of childrenOf)
	for (const c of kids) if (dist.get(start).get(c) > 1) dist.get(start).set(c, 1);

let changed = true;
let passes = 0;
while (changed) {
	changed = false;
	passes++;
	for (const src of tribes) {
		const row = dist.get(src);
		for (const tgt of tribes) {
			if (row.get(tgt) <= 1) continue;
			let best = UNREACHABLE;
			for (const c of childrenOf.get(src)) best = Math.min(best, dist.get(c).get(tgt));
			const cand = best >= UNREACHABLE ? UNREACHABLE : best + 1;
			if (cand < row.get(tgt)) {
				row.set(tgt, cand);
				changed = true;
			}
		}
	}
	if (passes > 50) throw new Error('distance relaxation did not converge');
}

// --- verification ------------------------------------------------------------

const failures = [];
const note = (msg) => failures.push(msg);

const uniquePairsAmongUniverse = [...uniqueByPair.keys()].filter((k) => {
	const [p1, p2] = splitPair(k);
	return universe.includes(p1) && universe.includes(p2);
}).length;
const expectedRows = (universe.length * (universe.length + 1)) / 2 - uniquePairsAmongUniverse;
const actualRows = Object.values(childToParentsFormula).reduce((n, l) => n + l.length, 0);
if (actualRows !== expectedRows)
	note(
		`row count ${actualRows} != expected ${expectedRows} (C(${universe.length},2)+${universe.length} - ${uniquePairsAmongUniverse} unique pairs)`,
	);
for (const [child, pairs] of Object.entries(childToParentsFormula)) {
	if (uniqueChildren.has(child))
		note(`formula child ${child} is a unique-combo child (must be pool-only)`);
	if (ignoreCombiOf(child))
		note(`formula child ${child} is IgnoreCombi (the game skips it in the rank search)`);
	for (const { parent_a, parent_b } of pairs) {
		if (!breeding.pal_info[parent_a] || !breeding.pal_info[parent_b])
			note(`row ${parent_a}+${parent_b} -> ${child} has unknown parent`);
	}
}
if (pool.length === 0) note('formula pool is empty');

// What a pair produces, unique recipes taking precedence over the formula. Built once; every
// check below reads this instead of rescanning the table.
const pairChildren = new Map();
const addPairChild = (a, b, child) => {
	const k = pairKey(a, b);
	if (!pairChildren.has(k)) pairChildren.set(k, new Set());
	pairChildren.get(k).add(child);
};
for (const c of breeding.unique_combos) addPairChild(c.parent_a, c.parent_b, c.child);
for (const [child, pairs] of Object.entries(childToParentsFormula))
	for (const { parent_a, parent_b } of pairs) {
		if (pairChildren.get(pairKey(parent_a, parent_b))?.size) continue; // a recipe owns this pair
		addPairChild(parent_a, parent_b, child);
	}
const childrenOfPair = (a, b) =>
	[...(pairChildren.get(pairKey(a, b)) ?? [])].sort().join('+') || null;

// Self-pairs take the recipe -> rank path like any other pair, so they breed true for nearly
// everyone. The game's own rules are the only reason to breed false, and both are pinned below:
// an IgnoreCombi pal is not in the result pool (KingWhale, WorldTreeDragon), and a tribe-form
// loses a genuine rank tie to its base row (PlantSlime_Flower).
const mayBreedFalse = (t) => ignoreCombiOf(t) || isFormOfTribe(t);
const unexpectedSelf = universe.filter((t) => {
	const child = childrenOfPair(t, t);
	return child !== null && child !== t && !mayBreedFalse(t);
});
if (unexpectedSelf.length) note(`self-pairs that don't breed true: ${unexpectedSelf.join(', ')}`);
for (const [t, expected] of [
	['KingWhale', 'DomeArmorDragon'],
	['WorldTreeDragon', 'DomeArmorDragon'],
	['PlantSlime_Flower', 'PlantSlime'],
]) {
	const got = childrenOfPair(t, t);
	if (got !== expected) note(`${t} + ${t} should give ${expected}, got ${got}`);
}

// A restored pal shares its tribe AND its CombiRank with the base row, so every partner must give
// the same child.
for (const id of restored) {
	const base = gamePals[id]?.tribe;
	if (!base || base === id || !(base in breeding.pal_info)) continue;
	let mismatch = 0;
	for (const other of universe) {
		if (other === id || other === base) continue;
		if (childrenOfPair(id, other) !== childrenOfPair(base, other)) mismatch++;
	}
	if (mismatch > 0) note(`${id} differs from its base ${base} on ${mismatch} partners`);
}

const bugPair = childToParentsFormula.CatVampire?.find((p) => {
	const s = new Set([p.parent_a, p.parent_b]);
	return s.has('ChickenPal') && s.has('SnowTigerBeastman');
});
if (!bugPair)
	note('REGRESSION: Bastigor (SnowTigerBeastman) + Chikipi (ChickenPal) -> Felbat (CatVampire) is missing');

// palcalc parity (only when the reference is available): every palcalc row whose parents and
// child all map into our roster must match ours exactly, self-pairs included.
let parity = 'skipped (PALCALC_DIR not set)';
if (palcalc) {
	const pcToTribe = new Map();
	for (const t of tribes) {
		const pc = pcOf(t);
		if (pc) pcToTribe.set(pc.InternalName, t);
	}
	const palcalcChildren = new Map();
	for (const r of palcalc.rows) {
		const k = pairKey(r.Parent1InternalName, r.Parent2InternalName);
		if (!palcalcChildren.has(k)) palcalcChildren.set(k, new Set());
		palcalcChildren.get(k).add(r.ChildInternalName);
	}

	// Every palcalc pal should be on our roster. Pals newer than palcalc's own database are the
	// one legitimate way for us to have extras.
	const missingFromOurs = [...palcalc.byName.keys()].filter((n) => !pcToTribe.has(n));
	if (missingFromOurs.length)
		note(`palcalc pals missing from our roster: ${missingFromOurs.join(', ')}`);

	let compared = 0;
	let mismatches = 0;
	const samples = [];
	for (const [k, pcKids] of palcalcChildren) {
		const [pcA, pcB] = splitPair(k);
		const t1 = pcToTribe.get(pcA);
		const t2 = pcToTribe.get(pcB);
		if (!t1 || !t2) continue;
		const ours = pairChildren.get(pairKey(t1, t2)) ?? new Set();
		const pcAsTribes = new Set(
			[...pcKids].map((c) => pcToTribe.get(c)).filter((c) => c !== undefined),
		);
		if (pcKids.size !== pcAsTribes.size) continue; // resolves outside our roster
		compared++;
		const same = pcAsTribes.size === ours.size && [...pcAsTribes].every((c) => ours.has(c));
		if (!same) {
			mismatches++;
			if (samples.length < 10)
				samples.push(
					`${t1} + ${t2}: ours=[${[...ours].sort()}] palcalc=[${[...pcAsTribes].sort()}]`,
				);
		}
	}
	parity = `${compared - mismatches}/${compared} pairs match`;
	if (mismatches > 0)
		note(`palcalc parity: ${mismatches} mismatches:\n  ` + samples.join('\n  '));

	// Every pool member's stand-in priority must equal palcalc's CombiDuplicatePriority, and our
	// table-order stand-ins must pick the same pal wherever the pool has a genuine rank tie.
	for (const t of pool) {
		const pc = pcOf(t);
		if (pc && pc.BreedingPowerPriority !== priorityOf(t))
			note(`priority mismatch for ${t}: ours ${priorityOf(t)} palcalc ${pc.BreedingPowerPriority}`);
	}
	const trueTies = new Map();
	for (const t of pool) {
		const k = `${rankOf(t)}|${priorityOf(t)}`;
		if (!trueTies.has(k)) trueTies.set(k, []);
		trueTies.get(k).push(t);
	}
	const tied = [...trueTies.values()].filter((g) => g.length > 1);
	for (const group of tied) {
		if (group.some((t) => !pcOf(t))) {
			note(
				`cannot verify the rank-${rankOf(group[0])} tie against palcalc: ${group.join(', ')} (not in its catalog)`,
			);
			continue;
		}
		// palcalc keeps the first row in table order (InternalIndex), and so does MinBy.
		const byTable = [...group].sort((x, y) => pcOf(x).InternalIndex - pcOf(y).InternalIndex)[0];
		const byProxy = [...group].sort((x, y) =>
			cmpQuad(
				poolKeys.find((k) => k[4] === x),
				poolKeys.find((k) => k[4] === y),
			),
		)[0];
		if (byTable !== byProxy)
			note(
				`tie-break mismatch at rank ${rankOf(group[0])}: table order picks ${byTable}, proxy picks ${byProxy}`,
			);
	}
}

// distances: diagonal, monotonic improvement over the old map, spot checks.
const oldDist = load(distancePath);
for (const t of tribes) if (dist.get(t).get(t) !== 0) note(`dist[${t}][${t}] != 0`);
// Edges only ever grow, so no distance should get worse - except toward a pal that just stopped
// being a formula result (the IgnoreCombi fix): those legitimately become unreachable.
let worse = 0;
const worseTargets = new Set();
let reachableOld = 0;
let reachableNew = 0;
for (const a of tribes)
	for (const b of tribes) {
		const o = oldDist[a]?.[b] ?? UNREACHABLE;
		const n = dist.get(a).get(b);
		if (o < UNREACHABLE) reachableOld++;
		if (n < UNREACHABLE) reachableNew++;
		if (n > o) {
			worse++;
			worseTargets.add(b);
		}
	}
const unexpectedWorse = [...worseTargets].filter((t) => !ignoreCombiOf(t));
if (unexpectedWorse.length)
	note(
		`${worse} distances got WORSE than the previous map toward non-IgnoreCombi pals: ${unexpectedWorse.join(', ')}`,
	);
if (dist.get('ChickenPal').get('CatVampire') !== 1)
	note(`Chikipi -> Felbat should be a direct breed (1), got ${dist.get('ChickenPal').get('CatVampire')}`);
if (dist.get('SnowTigerBeastman').get('CatVampire') !== 1)
	note(`Bastigor -> Felbat should be a direct breed (1), got ${dist.get('SnowTigerBeastman').get('CatVampire')}`);

// --- report + write ----------------------------------------------------------

console.log(
	`formula universe: ${universe.length} tribes (excluded: ${excluded.join(', ') || 'none'})`,
);
console.log(
	`pool: ${pool.length} pals (excluded ${uniqueChildren.size} unique-combo children + ${universe.filter(ignoreCombiOf).length} IgnoreCombi)`,
);
console.log(`formula rows: ${actualRows} across ${Object.keys(childToParentsFormula).length} children`);
console.log(`restored pals: ${restored.join(', ') || 'none'}`);
console.log(`palcalc parity: ${parity}`);
console.log(`distances: ${passes} relaxation passes, reachable pairs ${reachableOld} -> ${reachableNew}`);
if (worse > 0)
	console.log(
		`distances toward now-unbreedable pals got worse: ${worse} (targets: ${[...worseTargets].join(', ')})`,
	);
if (failures.length) {
	console.error(`\nFAILED (${failures.length}):`);
	for (const f of failures) console.error(' - ' + f);
	process.exit(1);
}

breeding.child_to_parents_formula = childToParentsFormula;
writeFileSync(metaPath, JSON.stringify(meta));
writeFileSync(breedingPath, JSON.stringify(breeding));
writeFileSync(
	distancePath,
	JSON.stringify(Object.fromEntries([...dist].map(([a, row]) => [a, Object.fromEntries(row)]))),
);
console.log(`wrote ${breedingPath}`);
console.log(`wrote ${distancePath}`);
