//! Inheritance odds, ported from palcalc's `Probabilities/Passives.cs` and
//! `Probabilities/IVs.cs`. Those were confirmed against the Palworld
//! 1.0.5.102999 binary (palcalc's PALWORLD-BREEDING-MECHANICS.md), and they are
//! the numbers the solver turns into "eggs needed" and time estimates.
//!
//! Two things this deliberately does NOT model, same as palcalc: mutation, and
//! a fresh random IV/passive that happens to be one you wanted. Both only ever
//! make a real attempt cheaper, so estimates lean conservative.

/// A child can hold at most four passives (game hard cap).
pub const MAX_PASSIVES: usize = 4;

/// P(the first roll asks for exactly N passives from the parents). The game's
/// `Combi_PassiveInheritNum` weights are `[4, 3, 2, 1]` for 1–4, so it never
/// asks for zero.
const INHERIT_COUNT: [f64; 5] = [0.0, 0.4, 0.3, 0.2, 0.1];

/// P(the second roll adds exactly N random passives). `Combi_PassiveRandomAddNum`
/// is `[4, 3, 2, 1]` for 0–3, so four random additions are impossible.
const RANDOM_COUNT: [f64; 5] = [0.4, 0.3, 0.2, 0.1, 0.0];

/// P(at least N random passives get added).
const RANDOM_AT_LEAST: [f64; 5] = [1.0, 0.6, 0.3, 0.1, 0.0];

/// `n` choose `k`. Only ever called with `n <= 8` (both parents' passives).
pub fn choose(n: usize, k: usize) -> usize {
    if k > n {
        return 0;
    }
    let k = k.min(n - k);
    // Each step stays an integer: C(m, i) = C(m - 1, i - 1) * m / i.
    (1..=k).fold(1usize, |acc, i| acc * (n - k + i) / i)
}

/// P(a child ends up with exactly `total` passives, of which the `desired`
/// ones from the parents are all present), when the parents offer `pool`
/// distinct passives between them.
///
/// The game rolls how many passives to inherit, picks that many from the
/// parents' combined list, then rolls how many random ones to add. A child
/// with the desired passives and `total` slots can get there several ways
/// (2 inherited + 1 random, or 3 inherited + 0 random), so this sums them.
pub fn passives_exact(pool: usize, desired: usize, total: usize) -> f64 {
    (desired..=MAX_PASSIVES)
        .map(|requested| inherited_roll(pool, desired, total, requested))
        .sum()
}

/// P(one particular way to get there): the first roll asks for `requested`
/// parental passives, and the rest of `total` is filled at random.
fn inherited_roll(pool: usize, desired: usize, total: usize, requested: usize) -> f64 {
    // The roll is only an upper limit: asking for four when the parents have two
    // inherits those two. That changes how many random slots are left to fill.
    let inherited = requested.min(pool);
    if inherited < desired || inherited > total {
        return 0.0;
    }

    let count_prob = INHERIT_COUNT[requested];
    let p_required = if desired == 0 {
        // Nothing specific is wanted, so any pick of this size will do.
        count_prob
    } else if inherited == desired {
        // Exactly the wanted set: one combination out of all picks of this size.
        count_prob / choose(pool, desired) as f64
    } else {
        // The wanted set plus some irrelevant ones.
        count_prob * choose(pool - desired, inherited - desired) as f64
            / choose(pool, inherited) as f64
    };

    // A full child leaves no room to add more, so when the parents supply four
    // passives we need *at least* this many random additions, not exactly this many.
    let irrelevant_random = total - inherited;
    let p_random = if total == MAX_PASSIVES {
        RANDOM_AT_LEAST[irrelevant_random]
    } else {
        RANDOM_COUNT[irrelevant_random]
    };
    p_required * p_random
}

/// IV slots, as bit flags.
pub const IV_HP: u8 = 1;
pub const IV_ATTACK: u8 = 2;
pub const IV_DEFENSE: u8 = 4;

/// P(a child takes every stat in `wanted` from its parents), before the
/// per-stat coin flip that decides *which* parent it comes from.
///
/// The game doesn't roll "how many IVs" - it rolls one of three groups
/// (`Combi_TalentInheritNum` weights `[3, 2, 1]`), then a pattern inside it:
/// one stat; or all three / HP+DEF / HP+ATK; or all three. HP shows up in more
/// patterns than Attack or Defense, which is why asking for HP is easier.
fn iv_stat_set(wanted: u8) -> f64 {
    const ALL: u8 = IV_HP | IV_ATTACK | IV_DEFENSE;
    // (patterns inside the group, group weight) for Combi_TalentInheritNum [3, 2, 1].
    const GROUPS: [([u8; 3], f64); 3] = [
        ([IV_HP, IV_ATTACK, IV_DEFENSE], 3.0),
        ([ALL, IV_HP | IV_DEFENSE, IV_HP | IV_ATTACK], 2.0),
        ([ALL, ALL, ALL], 1.0),
    ];
    let mut p = 0.0;
    for (patterns, weight) in GROUPS {
        let hits = patterns
            .iter()
            .filter(|set| *set & wanted == wanted)
            .count();
        p += weight / 6.0 * hits as f64 / 3.0;
    }
    p
}

/// P(a child inherits `a | b`'s relevant stats at or above the target, when
/// each parent's bits say which stats it can supply.
///
/// Each inherited stat is a separate 50/50 between the parents, so a stat only
/// one parent can supply costs another factor of 1/2.
pub fn ivs(a: u8, b: u8) -> f64 {
    let wanted = a | b;
    if wanted == 0 {
        return 1.0;
    }
    let mut p = iv_stat_set(wanted);
    for stat in [IV_HP, IV_ATTACK, IV_DEFENSE] {
        if wanted & stat != 0 && (a & stat == 0 || b & stat == 0) {
            p *= 0.5;
        }
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    /// palcalc's README-BREED-ESTIMATE worked example: want Lucky, Runner,
    /// Swift; parents hold Lucky+Brave and Runner+Brave+Workaholic; allow one
    /// irrelevant passive. Two of the three wanted passives are available from
    /// a pool of four.
    #[test]
    fn readme_passive_example() {
        let exactly_two = passives_exact(4, 2, 2);
        let up_to_three = passives_exact(4, 2, 3);
        assert!(close(exactly_two, 0.02), "{exactly_two}");
        assert!(close(up_to_three, 0.055), "{up_to_three}");
    }

    /// The solver accumulates these into "at least as good as": a child allowed
    /// one irrelevant passive also accepts the cleaner one.
    #[test]
    fn cumulative_odds_add_up() {
        let cumulative = passives_exact(4, 2, 2) + passives_exact(4, 2, 3);
        assert!(close(cumulative, 0.075), "{cumulative}");
    }

    /// Parents with no passives can only pass on random ones, so a child's
    /// passive count follows the random-add roll on its own.
    #[test]
    fn passive_less_parents() {
        assert!(close(passives_exact(0, 0, 0), 0.4));
        assert!(close(passives_exact(0, 0, 1), 0.3));
        // The random roll maxes out at three, so four is out of reach.
        assert!(close(passives_exact(0, 0, 3), 0.1));
        assert!(close(passives_exact(0, 0, 4), 0.0));
    }

    /// Asking for four when the parents only have two still inherits both, so
    /// the odds of a specific pair don't depend on what the roll requested.
    #[test]
    fn roll_is_only_an_upper_limit() {
        // Pool of 2, both wanted: every non-zero request inherits exactly those two.
        assert!(close(passives_exact(2, 2, 2), 0.6 * 0.4));
    }

    #[test]
    fn probabilities_stay_in_range() {
        for pool in 0..=8 {
            for desired in 0..=pool.min(4) {
                let total: f64 = (desired..=4)
                    .map(|t| passives_exact(pool, desired, t))
                    .sum();
                assert!(
                    total <= 1.0 + 1e-9,
                    "pool {pool} desired {desired} sums to {total}"
                );
                for t in desired..=4 {
                    assert!(passives_exact(pool, desired, t) >= 0.0);
                }
            }
        }
    }

    /// palcalc's solver README table for the default `[3, 2, 1]` IV weights.
    #[test]
    fn iv_stat_set_matches_reference_table() {
        let f = |hp: bool, atk: bool, def: bool| {
            iv_stat_set(
                (if hp { IV_HP } else { 0 })
                    | (if atk { IV_ATTACK } else { 0 })
                    | (if def { IV_DEFENSE } else { 0 }),
            )
        };
        assert!(close(f(true, false, false), 2.0 / 3.0));
        assert!(close(f(false, true, false), 5.0 / 9.0));
        assert!(close(f(false, false, true), 5.0 / 9.0));
        assert!(close(f(true, true, false), 7.0 / 18.0));
        assert!(close(f(true, false, true), 7.0 / 18.0));
        assert!(close(f(false, true, true), 5.0 / 18.0));
        assert!(close(f(true, true, true), 5.0 / 18.0));
    }

    /// palcalc's solver README example: Attack IV ≥ 90, one parent qualifies.
    #[test]
    fn iv_single_parent_costs_a_coin_flip() {
        assert!(close(ivs(IV_ATTACK, 0), 5.0 / 18.0));
        assert!(close(ivs(IV_ATTACK, IV_ATTACK), 5.0 / 9.0));
        // Nobody can supply it: nothing to inherit, no penalty.
        assert!(close(ivs(0, 0), 1.0));
    }

    #[test]
    fn choose_is_exact() {
        assert_eq!(choose(4, 2), 6);
        assert_eq!(choose(4, 0), 1);
        assert_eq!(choose(2, 5), 0);
        assert_eq!(choose(8, 4), 70);
    }
}
