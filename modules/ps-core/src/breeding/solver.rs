//! The breeding-chain solver, shared by Selection Mode and Save Mode.
//!
//! Iterative working-set expansion: grow a frontier of reachable candidates one
//! breeding generation at a time, breeding every compatible pair. Routes are
//! compared by *estimated effort* — palcalc's model — not by step count, because
//! the shortest tree is often not the fastest one.
//!
//! # What one breeding step costs
//!
//! The game rolls how many passives a child inherits, picks them from both
//! parents' combined list, then rolls random additions. `prob::passives_exact`
//! gives the odds of a child with exactly the wanted passives plus `k` unwanted
//! ones. The solver emits one candidate per allowed `k` (capped by
//! `max_irrelevant_passives`), each priced at "eggs until something at least
//! this clean hatches". A wanted gender multiplies the eggs by `1 / p(gender)`.
//! See `effort.rs` for how steps add up to a route's time.
//!
//! When no passives are requested, every egg of the right species is accepted
//! (odds 1) — nothing is gained by pricing a cleaner child nobody asked for.
//!
//! # Keeping the search tractable
//!
//! The number of (species × wanted-passives × junk × IVs) groups grows fast,
//! and every group can pair with every other. Three things bound the work:
//!
//! 1. **Reachability pruning** via the precomputed `MinBreedingSteps` map
//!    ([`super::data::BreedingDB::reachable_idx`]): a pair is only bred when the
//!    child can still reach the target within the remaining generation budget.
//! 2. **Effective-property grouping** ([`super::candidate::GroupKey`]):
//!    candidates are interchangeable when they share species, gender, the
//!    requested passives they carry, how many other slots they fill, and the IVs
//!    they can pass on — and only the cheapest of a group is kept. So 50 Anubis
//!    with 50 different unwanted passives occupy ONE group slot.
//! 3. **Delta scheduling + a result ceiling**: a pair is only re-bred when one
//!    of its candidates is new or just got cheaper, and once enough finished
//!    routes are known, any child that already costs more than the worst of
//!    them is skipped — it cannot be part of a better route, because effort
//!    only ever accumulates down a chain.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use super::candidate::{ChildTraits, GroupKey, PalRef, Passives};
use super::chain::build_chain;
use super::data::{BreedingDB, PairOutcome};
use super::effort;
use super::hash::FastBuild;
use super::model::{BreedingSpec, Chain, ComboType, Gender, IvTarget, Origin};
use super::prob::{self, MAX_PASSIVES};
use super::sources::{SeedContext, SourceAdapter};

/// A single step that averages more eggs than this is a dead end for anyone
/// actually playing; dropping it keeps a hopeless search from eating memory.
const MAX_EGGS_PER_STEP: f64 = 20_000.0;

/// Safety valve on the frontier. It is normally a few hundred groups; this
/// only bites on requests that ask for the moon (and costs those routes).
const MAX_FRONTIER: usize = 4_000;

/// How many finished routes to keep in view for the result ceiling. More than
/// `max_results`, because several of the cheapest ones can collapse into one
/// at the end (same route, same passives) and the slack keeps the answer full.
const CEILING_SLACK: usize = 4;

/// What the search did, for diagnostics.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize)]
pub struct SolveStats {
    /// Expansion passes that found something new.
    pub generations: u32,
    /// Largest frontier the search held.
    pub frontier_peak: usize,
    /// Parent pairs that were actually bred.
    pub pairs_bred: u64,
    /// Finished routes found before trimming to `max_results`.
    pub results_found: usize,
}

/// Up to `spec.max_results` chains from `source` to `spec.target_pal`, cheapest
/// first. Empty when unreachable within `spec.max_generations`, or when no chain
/// satisfies the passives / IVs / target-gender constraints.
pub fn solve(db: &BreedingDB, source: &dyn SourceAdapter, spec: &BreedingSpec) -> Vec<Chain> {
    solve_detailed(db, source, spec).0
}

/// [`solve`], plus what the search did.
pub fn solve_detailed(
    db: &BreedingDB,
    source: &dyn SourceAdapter,
    spec: &BreedingSpec,
) -> (Vec<Chain>, SolveStats) {
    // A pal has four passive slots, so asking for five can never be satisfied.
    if spec.required_passives.len() > MAX_PASSIVES {
        return (Vec::new(), SolveStats::default());
    }
    let Some(target) = db.index_of(&spec.target_pal) else {
        return (Vec::new(), SolveStats::default());
    };
    let required = dedupe(&spec.required_passives);
    Search::new(db, spec, target, required).run(source)
}

fn dedupe(names: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(names.len());
    for name in names {
        if !out.contains(name) {
            out.push(name.clone());
        }
    }
    out
}

/// One finished route. Keyed by the result's traits AND the exact pair that
/// makes it, so different parent pairs stay separate results instead of
/// collapsing into one.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ResultKey(GroupKey, usize, usize);

/// A breeding pair with its parents' genders settled and priced.
struct Pairing<'a> {
    p1: &'a Arc<PalRef>,
    p2: &'a Arc<PalRef>,
    /// The gender each parent must have. `None` leaves the parent's own gender.
    genders: [Option<Gender>; 2],
    /// Seconds until both parents are in hand.
    effort: f64,
}

struct Search<'a> {
    db: &'a BreedingDB,
    spec: &'a BreedingSpec,
    target: u16,
    required: Vec<String>,
    /// Every requested passive present.
    full_desired: u8,
    /// Stats the result must inherit at or above the threshold.
    wanted_ivs: u8,
    iv_target: IvTarget,
    /// Cheapest candidate per group.
    working: HashMap<GroupKey, Arc<PalRef>, FastBuild>,
    /// `working`'s keys in discovery order; keeps traversal deterministic.
    order: Vec<GroupKey>,
    results: HashMap<ResultKey, Arc<PalRef>, FastBuild>,
    /// Cheapest result costs found so far, ascending, capped at
    /// `max_results * CEILING_SLACK`. Its last entry is the ceiling.
    result_costs: Vec<f64>,
    /// Groups added or made cheaper since the last pass.
    dirty: HashSet<GroupKey, FastBuild>,
    seq: u32,
    stats: SolveStats,
}

impl<'a> Search<'a> {
    fn new(db: &'a BreedingDB, spec: &'a BreedingSpec, target: u16, required: Vec<String>) -> Self {
        let iv_target = spec.required_ivs.normalized();
        Self {
            db,
            spec,
            target,
            full_desired: full_mask(required.len()),
            wanted_ivs: iv_target.mask(),
            iv_target,
            required,
            working: HashMap::default(),
            order: Vec::new(),
            results: HashMap::default(),
            result_costs: Vec::new(),
            dirty: HashSet::default(),
            seq: 0,
            stats: SolveStats::default(),
        }
    }

    /// Worst cost still worth beating: until enough routes are known, anything.
    #[inline]
    fn ceiling(&self) -> f64 {
        let limit = self.spec.max_results as usize * CEILING_SLACK;
        if limit == 0 || self.result_costs.len() < limit {
            f64::INFINITY
        } else {
            self.result_costs[limit - 1]
        }
    }

    fn note_result_cost(&mut self, cost: f64) {
        let limit = self.spec.max_results as usize * CEILING_SLACK;
        if limit == 0 || cost > self.ceiling() {
            return;
        }
        self.result_costs.push(cost);
        self.result_costs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        self.result_costs.truncate(limit);
    }

    fn next_seq(&mut self) -> u32 {
        self.seq += 1;
        self.seq
    }

    fn run(mut self, source: &dyn SourceAdapter) -> (Vec<Chain>, SolveStats) {
        let mut ctx = SeedContext::new(self.db, &self.required, &self.iv_target);
        let seeds = source.initial_refs(&mut ctx);
        self.seq = ctx.created();
        for seed in seeds {
            // "Catch the target" is not a breeding route (palcalc skips it too).
            if seed.species == self.target && seed.origin == Origin::Wild {
                continue;
            }
            // A starting pal that can't lead to the target is dead weight.
            if seed.species == self.target
                || self.db.reachable_idx(
                    seed.species,
                    self.target,
                    self.spec.max_generations as i64,
                )
            {
                self.register(seed);
            }
        }

        for gen in 0..self.spec.max_generations {
            let frontier: Vec<Arc<PalRef>> = self
                .order
                .iter()
                .filter_map(|key| self.working.get(key).cloned())
                .collect();
            self.stats.frontier_peak = self.stats.frontier_peak.max(frontier.len());
            // Only groups touched last pass pair with everything; a pair whose
            // two candidates are both unchanged was already bred.
            let mut touched = vec![false; frontier.len()];
            let mut delta: Vec<usize> = Vec::new();
            for (i, key) in self.order.iter().enumerate() {
                if self.dirty.contains(key) {
                    touched[i] = true;
                    delta.push(i);
                }
            }
            if delta.is_empty() {
                break;
            }
            self.dirty.clear();
            self.stats.generations = gen + 1;
            let remaining = self.spec.max_generations as i64 - (gen + 1) as i64;
            let generation = gen + 1;
            for &d in &delta {
                for j in 0..frontier.len() {
                    // A touched candidate pairs with everything. The one pair to
                    // skip is two touched candidates where `j` already covered it
                    // as its own `d`, so each unordered pair is bred exactly once.
                    if j < d && touched[j] {
                        continue;
                    }
                    self.expand(&frontier[d], &frontier[j], remaining, generation);
                }
            }
            self.trim_frontier();
        }
        let stats = self.stats;
        let chains = self.finish();
        (chains, stats)
    }

    /// Breed one pair and register every useful child.
    fn expand(&mut self, p1: &Arc<PalRef>, p2: &Arc<PalRef>, remaining: i64, generation: u32) {
        // Two pals of a known same sex can't breed.
        if p1.gender.is_concrete() && p1.gender == p2.gender {
            return;
        }
        if let Some(max_wild) = self.spec.max_wild_pals {
            if p1.wild_count + p2.wild_count > max_wild {
                return;
            }
        }
        let db = self.db;
        let mut buffer = [PairOutcome {
            child: 0,
            gender_low: None,
            gender_high: None,
            combo_type: ComboType::Formula,
        }; 2];
        for outcome in db.forward_idx(p1.species, p2.species, &mut buffer) {
            if !db.reachable_idx(outcome.child, self.target, remaining) {
                continue;
            }
            // A pair usually has one outcome, but a gender-gated unique pair has
            // two; only the assignment the recipe admits survives.
            let Some(pairing) = self.resolve_genders(p1, p2, outcome) else {
                continue;
            };
            // Even a perfect child costs its parents plus one egg plus one
            // incubation, so a pair that already costs more than the worst
            // route we're keeping can't improve the answer.
            let floor =
                pairing.effort + effort::SECONDS_PER_EGG + db.incubation_seconds(outcome.child);
            if floor > self.ceiling() {
                continue;
            }
            self.stats.pairs_bred += 1;

            let iv_mask = p1.ivs | p2.ivs;
            let p_iv = if iv_mask == 0 {
                1.0
            } else {
                prob::ivs(p1.ivs, p2.ivs)
            };
            let desired = p1.passives.desired | p2.passives.desired;
            let wanted = desired.count_ones() as usize;

            if self.required.is_empty() {
                // Nothing is asked of the passives, so every egg is accepted and
                // there is nothing to gain from tracking the unwanted ones.
                self.offer_child(
                    &pairing,
                    ChildTraits {
                        species: outcome.child,
                        passives: Passives::default(),
                        ivs: iv_mask,
                        chance: p_iv,
                    },
                    generation,
                );
                continue;
            }

            // One candidate per allowed number of unwanted passives, each priced
            // at the cumulative odds of hatching something at least this clean.
            let pool = Passives::union_count(&p1.passives, &p2.passives);
            let limit = MAX_PASSIVES.min(wanted + self.spec.max_irrelevant_passives as usize);
            let mut cumulative = 0.0;
            for total in wanted..=limit {
                cumulative += prob::passives_exact(pool, wanted, total);
                self.offer_child(
                    &pairing,
                    ChildTraits {
                        species: outcome.child,
                        passives: Passives::inherited(desired, (total - wanted) as u8),
                        ivs: iv_mask,
                        chance: cumulative * p_iv,
                    },
                    generation,
                );
            }
        }
    }

    /// Pick the parent genders that cost the least overall. A bred or wild pal
    /// can be either gender; asking for one multiplies its own eggs by
    /// `1 / p(gender)`, and the cheaper assignment wins.
    fn resolve_genders<'p>(
        &self,
        p1: &'p Arc<PalRef>,
        p2: &'p Arc<PalRef>,
        outcome: &PairOutcome,
    ) -> Option<Pairing<'p>> {
        let own = |g: Gender| g.is_concrete().then_some(g);
        let (flex1, flex2) = (!p1.gender.is_concrete(), !p2.gender.is_concrete());
        let demands: [[Option<Gender>; 2]; 2] = match (flex1, flex2) {
            // Both flexible: try each way round.
            (true, true) => [
                [Some(Gender::Male), Some(Gender::Female)],
                [Some(Gender::Female), Some(Gender::Male)],
            ],
            (true, false) => [[Some(p2.gender.opposite()), None], [None, None]],
            (false, true) => [[None, Some(p1.gender.opposite())], [None, None]],
            (false, false) => [[None, None], [None, None]],
        };
        let attempts = if flex1 && flex2 { 2 } else { 1 };
        let mut best: Option<Pairing<'p>> = None;

        for [demand1, demand2] in demands.into_iter().take(attempts) {
            let (Some(effort1), Some(effort2)) = (p1.effort(demand1), p2.effort(demand2)) else {
                continue;
            };
            let genders = [demand1.or(own(p1.gender)), demand2.or(own(p2.gender))];
            // Breeding needs a male and a female. An unknown gender could be
            // either, so it passes.
            if genders[0].is_some() && genders[0] == genders[1] {
                continue;
            }
            let low = genders[0].unwrap_or(Gender::Unknown);
            let high = genders[1].unwrap_or(Gender::Unknown);
            if !outcome.admits(low, high) {
                continue;
            }
            let effort = effort::combine_parents(
                effort1,
                p1.is_bred().then_some(p1.incubation),
                effort2,
                p2.is_bred().then_some(p2.incubation),
            );
            if best.as_ref().is_none_or(|current| effort < current.effort) {
                best = Some(Pairing {
                    p1,
                    p2,
                    genders,
                    effort,
                });
            }
        }
        best
    }

    /// Price one potential child and keep it if it beats what we have. Nothing
    /// is allocated for a child that wouldn't improve anything.
    fn offer_child(&mut self, pairing: &Pairing<'_>, traits: ChildTraits, generation: u32) {
        let eggs = 1.0 / traits.chance;
        if !eggs.is_finite() || eggs > MAX_EGGS_PER_STEP {
            return;
        }
        let base_breedings = eggs.ceil() as u32;
        let incubation = self.db.incubation_seconds(traits.species);
        let effort_any = pairing.effort + effort::self_seconds(base_breedings, incubation);
        let key = GroupKey {
            species: traits.species,
            gender: Gender::Wildcard,
            desired: traits.passives.desired,
            junk: traits.passives.junk_count(),
            ivs: traits.ivs,
        };
        let improves_frontier = self
            .working
            .get(&key)
            .is_none_or(|current| effort_any < current.base_effort());
        let improves_result = self
            .result_cost(
                traits.species,
                key.desired,
                traits.ivs,
                base_breedings,
                pairing.effort,
            )
            .is_some_and(|cost| {
                cost <= self.ceiling()
                    && self
                        .results
                        .get(&ResultKey(
                            key.clone(),
                            Arc::as_ptr(pairing.p1) as usize,
                            Arc::as_ptr(pairing.p2) as usize,
                        ))
                        .is_none_or(|current| {
                            cost < current
                                .effort(self.spec.target_gender)
                                .unwrap_or(f64::INFINITY)
                        })
            });
        if !improves_frontier && !improves_result {
            return;
        }

        let child = PalRef::bred(
            self.db,
            traits,
            pairing.effort,
            (Arc::clone(pairing.p1), Arc::clone(pairing.p2)),
            pairing.genders,
            generation,
            self.next_seq(),
        );
        if improves_frontier {
            if self
                .working
                .insert(key.clone(), Arc::clone(&child))
                .is_none()
            {
                self.order.push(key.clone());
            }
            self.dirty.insert(key.clone());
        }
        if improves_result {
            if let Some(cost) = child.effort(self.spec.target_gender) {
                self.note_result_cost(cost);
            }
            self.results.insert(
                ResultKey(
                    key,
                    Arc::as_ptr(pairing.p1) as usize,
                    Arc::as_ptr(pairing.p2) as usize,
                ),
                child,
            );
            self.stats.results_found += 1;
        }
    }

    /// What a candidate costs as the finished result, or `None` when it isn't
    /// one (wrong species, missing passives or IVs, can't be the wanted gender).
    fn result_cost(
        &self,
        species: u16,
        desired: u8,
        iv_mask: u8,
        base_breedings: u32,
        parent_effort: f64,
    ) -> Option<f64> {
        if species != self.target
            || desired != self.full_desired
            || iv_mask & self.wanted_ivs != self.wanted_ivs
        {
            return None;
        }
        let prob = self.db.gender_probability_idx(species);
        let p_gender = match self.spec.target_gender {
            Some(Gender::Male) => prob.male,
            Some(Gender::Female) => prob.female,
            _ => 1.0,
        };
        (p_gender > 0.0).then(|| {
            parent_effort
                + effort::self_seconds(
                    effort::eggs_for_gender(base_breedings, p_gender),
                    self.db.incubation_seconds(species),
                )
        })
    }

    /// Register a starting pal. It may already be the answer.
    fn register(&mut self, seed: Arc<PalRef>) {
        let key = seed.group_key();
        if self
            .working
            .get(&key)
            .is_none_or(|cur| seed.base_effort() < cur.base_effort())
        {
            if self
                .working
                .insert(key.clone(), Arc::clone(&seed))
                .is_none()
            {
                self.order.push(key.clone());
            }
            self.dirty.insert(key.clone());
        }
        // An owned or caught target with everything asked for IS the route; a
        // starting pal costs no breeding, so its own effort is the whole cost.
        if seed.species == self.target
            && seed.passives.desired == self.full_desired
            && seed.ivs & self.wanted_ivs == self.wanted_ivs
        {
            if let Some(cost) = seed.effort(self.spec.target_gender) {
                let result_key = ResultKey(key, 0, 0);
                let beats = self.results.get(&result_key).is_none_or(|cur| {
                    cost < cur.effort(self.spec.target_gender).unwrap_or(f64::INFINITY)
                });
                if beats && cost <= self.ceiling() {
                    self.note_result_cost(cost);
                    self.results.insert(result_key, seed);
                    self.stats.results_found += 1;
                }
            }
        }
    }

    /// Keep the frontier at `MAX_FRONTIER` by dropping its most expensive
    /// groups. Only reached by requests that ask for the moon.
    fn trim_frontier(&mut self) {
        if self.working.len() <= MAX_FRONTIER {
            return;
        }
        let mut kept: Vec<Arc<PalRef>> = self
            .order
            .iter()
            .filter_map(|k| self.working.get(k).cloned())
            .collect();
        // Cheapest first; `seq` keeps equal-cost groups in discovery order.
        kept.sort_by(|a, b| {
            a.base_effort()
                .partial_cmp(&b.base_effort())
                .unwrap()
                .then(a.seq.cmp(&b.seq))
        });
        kept.truncate(MAX_FRONTIER);
        self.working.clear();
        self.order.clear();
        for ref_pal in kept {
            let key = ref_pal.group_key();
            self.working.insert(key.clone(), ref_pal);
            self.order.push(key);
        }
    }

    /// A request with no passives can finish with a result per parent pair. Cap
    /// the pile before sorting it so a broad search stays cheap.
    fn trim_results(&mut self) {
        const MAX_RESULTS_KEPT: usize = 20_000;
        if self.results.len() <= MAX_RESULTS_KEPT {
            return;
        }
        let mut kept: Vec<(ResultKey, Arc<PalRef>)> = self.results.drain().collect();
        kept.sort_by(|(_, a), (_, b)| {
            let cost = |r: &PalRef| r.effort(self.spec.target_gender).unwrap_or(f64::INFINITY);
            cost(a)
                .partial_cmp(&cost(b))
                .unwrap()
                .then(a.seq.cmp(&b.seq))
        });
        kept.truncate(MAX_RESULTS_KEPT / 4);
        self.results = kept.into_iter().collect();
    }

    /// Rank every finished route and emit up to `max_results` distinct ones.
    fn finish(mut self) -> Vec<Chain> {
        self.trim_results();
        let mut ranked: Vec<Arc<PalRef>> = self.results.into_values().collect();
        let cost = |r: &PalRef| r.effort(self.spec.target_gender).unwrap_or(f64::INFINITY);
        let route = |r: &PalRef| {
            r.parents.as_ref().map_or((0, 0, r.seq), |(a, b)| {
                (a.seq.min(b.seq), a.seq.max(b.seq), r.seq)
            })
        };
        ranked.sort_by(|a, b| {
            cost(a)
                .partial_cmp(&cost(b))
                .unwrap()
                .then(a.generation.cmp(&b.generation))
                .then(a.base_breedings.cmp(&b.base_breedings))
                .then(route(a).cmp(&route(b)))
        });

        let mut seen: HashSet<ChainSignature> = HashSet::new();
        let mut chains = Vec::new();
        for ref_pal in ranked {
            if chains.len() >= self.spec.max_results as usize {
                break;
            }
            let chain = build_chain(self.db, &ref_pal, self.spec, &self.required);
            // Breeding a target you already have just to make another one is
            // noise — unless something was asked of the child (a passive, or
            // IVs it can only get by inheriting).
            if self.required.is_empty() && self.wanted_ivs == 0 && is_pointless_self_breed(&chain) {
                continue;
            }
            if seen.insert(signature(&chain)) {
                chains.push(chain);
            }
        }
        chains
    }
}

fn full_mask(len: usize) -> u8 {
    if len >= 8 {
        u8::MAX
    } else {
        (1u16 << len) as u8 - 1
    }
}

type ChainSignature = (BTreeSet<(String, String, String)>, Vec<String>);

fn signature(chain: &Chain) -> ChainSignature {
    let edges: BTreeSet<(String, String, String)> = chain
        .steps
        .iter()
        .map(|s| (s.parent_a.clone(), s.parent_b.clone(), s.child.clone()))
        .collect();
    (edges, chain.final_passives.clone())
}

/// Every step is the target bred with itself.
fn is_pointless_self_breed(chain: &Chain) -> bool {
    !chain.steps.is_empty()
        && chain.steps.iter().all(|s| {
            s.parent_a == chain.target && s.parent_b == chain.target && s.child == chain.target
        })
}

#[cfg(test)]
mod tests;
