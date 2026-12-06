// Regenerates the breeding formula table and distance map in data/json/.
//
// REFERENCE IMPLEMENTATION: palworld_data_parser's src/Palworld.Parsers/BreedingCalculator.cs
// (C#). This script is the transitional PalStudio-side twin for as long as PalStudio's
// data/json is fed by hand-run generators; once the parser's `breeding` output lands in
// this tree, retire this file and consume the parser artifact directly.
//
// Algorithm (palcalc semantics, identical in both implementations):
//   * every unordered pair of formula-participating pals yields exactly one child
//   * pairs with a unique combo are excluded here - they live in `unique_combos` /
//     `child_to_parents_unique` and take precedence at lookup
//   * otherwise childPower = floor((rankA + rankB + 1) / 2) and the child is the pal
//     closest to it, preferring higher combi_duplicate_priority, then the non-variant
//     pal - over the pool of pals that are NOT unique-combo children
//   * IgnoreCombi plays NO role in the formula (KingWhale/Panthalus: rank 20, flagged,
//     zero unique rows, participates everywhere); only CombiRank <= 0 and the 9999
//     sentinel bar a tribe
//   * MinBreedingSteps: dist(a,a)=0, 1 for direct children, else 1 + min over breedable
//     children; unreachable = 10000 (palcalc sentinel)
//
// History: the original PST table dropped every pair with an IgnoreCombi parent (~12k
// rows), which is why Bastigor + Chikipi -> Felbat reported no results. The committed
// data/json was regenerated against palcalc's reference (44,551/44,551 parity) before
// palcalc was removed from disk; palcalc access below is therefore OPTIONAL. Known
// staleness delta: WorldTreeDragon (Astralym, CombiRank 10) participates under the
// sentinel rule but is absent from the palcalc-era table - re-running adopts its pairs.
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

const tribes = Object.keys(breeding.pal_info);
const rankOf = (t) => {
	const r = breeding.pal_info[t].combi_rank;
	if (typeof r !== 'number') throw new Error(`pal_info[${t}] has no combi_rank`);
	return r;
};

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
	return (
		palcalc.byName.get(t) ??
		palcalc.byName.get(t.toLowerCase())
	);
};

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
const pool = universe.filter((t) => !uniqueChildren.has(t));
const priorityOf = (t) => {
	// True values come from the parser's combi_duplicate_priority; rank*100 matches
	// palcalc's BreedingPowerPriority for every pool member (the exceptions are all
	// unique-combo children, which never sit in the pool).
	const explicitPriority = breeding.pal_info[t].combi_duplicate_priority;
	if (typeof explicitPriority === 'number') return explicitPriority;
	const pc = pcOf(t);
	return pc ? pc.BreedingPowerPriority : rankOf(t) * 100;
};
const isVariant = (t) => t.includes('_');

const cmpTriple = (x, y) =>
	x[0] - y[0] || x[1] - y[1] || x[2] - y[2] || (x[3] < y[3] ? -1 : x[3] > y[3] ? 1 : 0);

const formulaChild = (a, b) => {
	const childPower = Math.floor((rankOf(a) + rankOf(b) + 1) / 2);
	let best = null;
	for (const t of pool) {
		const key = [Math.abs(rankOf(t) - childPower), -priorityOf(t), isVariant(t) ? 1 : 0, t];
		if (!best || cmpTriple(key, best.key) < 0) best = { key, tribe: t };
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

const dist = new Map(tribes.map((t) => [t, new Map(tribes.map((u) => [u, t === u ? 0 : UNREACHABLE]))]));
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
	if (uniqueChildren.has(child)) note(`formula child ${child} is a unique-combo child (must be pool-only)`);
	for (const { parent_a, parent_b } of pairs) {
		if (!breeding.pal_info[parent_a] || !breeding.pal_info[parent_b])
			note(`row ${parent_a}+${parent_b} -> ${child} has unknown parent`);
	}
}

const bugPair = childToParentsFormula.CatVampire?.find((p) => {
	const s = new Set([p.parent_a, p.parent_b]);
	return s.has('ChickenPal') && s.has('SnowTigerBeastman');
});
if (!bugPair) note('REGRESSION: Bastigor (SnowTigerBeastman) + Chikipi (ChickenPal) -> Felbat (CatVampire) is missing');

// palcalc parity (only when the reference is available): every palcalc row whose
// parents and child all map into our roster must match ours exactly.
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
	const ourChildren = new Map();
	for (const [child, pairs] of Object.entries(childToParentsFormula))
		for (const { parent_a, parent_b } of pairs) {
			const k = pairKey(parent_a, parent_b);
			if (!ourChildren.has(k)) ourChildren.set(k, new Set());
			ourChildren.get(k).add(child);
		}
	for (const c of breeding.unique_combos) {
		const k = pairKey(c.parent_a, c.parent_b);
		if (!ourChildren.has(k)) ourChildren.set(k, new Set());
		ourChildren.get(k).add(c.child);
	}

	let compared = 0;
	let mismatches = 0;
	const samples = [];
	for (const [k, pcKids] of palcalcChildren) {
		const [p1, p2] = splitPair(k);
		const t1 = pcToTribe.get(p1);
		const t2 = pcToTribe.get(p2);
		if (!t1 || !t2) continue;
		const ours = ourChildren.get(k) ?? new Set();
		const pcAsTribes = new Set([...pcKids].map((c) => pcToTribe.get(c)).filter((c) => c !== undefined));
		if (pcKids.size !== pcAsTribes.size) continue; // resolves outside our roster
		compared++;
		const same = pcAsTribes.size === ours.size && [...pcAsTribes].every((c) => ours.has(c));
		if (!same) {
			mismatches++;
			if (samples.length < 10) samples.push(`${t1} + ${t2}: ours=[${[...ours].sort()}] palcalc=[${[...pcAsTribes].sort()}]`);
		}
	}
	parity = `${compared - mismatches}/${compared} pairs match`;
	if (mismatches > 0) note(`palcalc parity: ${mismatches} mismatches:\n  ` + samples.join('\n  '));
}

// distances: diagonal, monotonic improvement over the old map, spot checks.
const oldDist = load(distancePath);
for (const t of tribes) if (dist.get(t).get(t) !== 0) note(`dist[${t}][${t}] != 0`);
let worse = 0;
let reachableOld = 0;
let reachableNew = 0;
for (const a of tribes)
	for (const b of tribes) {
		const o = oldDist[a]?.[b] ?? UNREACHABLE;
		const n = dist.get(a).get(b);
		if (o < UNREACHABLE) reachableOld++;
		if (n < UNREACHABLE) reachableNew++;
		if (n > o) worse++;
	}
if (worse > 0) note(`${worse} distances got WORSE than the previous map (edges only ever grow)`);
if (dist.get('ChickenPal').get('CatVampire') !== 1)
	note(`Chikipi -> Felbat should be a direct breed (1), got ${dist.get('ChickenPal').get('CatVampire')}`);
if (dist.get('SnowTigerBeastman').get('CatVampire') !== 1)
	note(`Bastigor -> Felbat should be a direct breed (1), got ${dist.get('SnowTigerBeastman').get('CatVampire')}`);

// --- report + write ----------------------------------------------------------

console.log(`formula universe: ${universe.length} tribes (excluded: ${excluded.join(', ') || 'none'})`);
console.log(`pool: ${pool.length} pals (excluded ${uniqueChildren.size} unique-combo children)`);
console.log(`formula rows: ${actualRows} across ${Object.keys(childToParentsFormula).length} children`);
console.log(`palcalc parity: ${parity}`);
console.log(`distances: ${passes} relaxation passes, reachable pairs ${reachableOld} -> ${reachableNew}`);
if (failures.length) {
	console.error(`\nFAILED (${failures.length}):`);
	for (const f of failures) console.error(' - ' + f);
	process.exit(1);
}

breeding.child_to_parents_formula = childToParentsFormula;
writeFileSync(breedingPath, JSON.stringify(breeding));
writeFileSync(
	distancePath,
	JSON.stringify(Object.fromEntries([...dist].map(([a, row]) => [a, Object.fromEntries(row)]))),
);
console.log(`wrote ${breedingPath}`);
console.log(`wrote ${distancePath}`);
