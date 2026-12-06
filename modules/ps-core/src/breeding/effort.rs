//! The time model behind every estimate. Ported from palcalc's
//! `BredPalReferenceEffort` / `GameSettings`, with its assumptions spelled out:
//! ONE breeding farm and SEVERAL incubators (palcalc's defaults). So eggs are
//! laid one at a time but hatch side by side.
//!
//! These are averages for comparing routes against each other, not promises -
//! palcalc says the same of its own numbers.

/// Seconds per breeding attempt. The farm takes ~5 minutes, doubled because
/// the parents only stand on it for about half of each day (palcalc's
/// `AvgBreedingTime`).
pub const SECONDS_PER_EGG: f64 = 600.0;

/// Incubation of a Huge egg with no temperature buff (palcalc's
/// `MassiveEggIncubationTime`).
const HUGE_EGG_SECONDS: f64 = 7200.0;

/// Seconds this species' egg sits in an incubator. Egg size follows rarity
/// (Normal below 5, Large 5–7, Huge 8+) and smaller eggs hatch in a fraction of
/// the time.
pub fn incubation_seconds(rarity: Option<i64>) -> f64 {
    match rarity.unwrap_or(0) {
        r if r >= 8 => HUGE_EGG_SECONDS,
        r if r >= 5 => HUGE_EGG_SECONDS / 2.0,
        _ => HUGE_EGG_SECONDS / 12.0,
    }
}

/// Rough seconds to catch one of these in the wild. palcalc derives this from
/// pal price, which the breeding table doesn't carry; rarity tracks price
/// closely enough to rank routes (3 min for a Lamball, ~6 min for a common
/// pal, ~40 min for an endgame one).
pub fn catch_seconds(rarity: Option<i64>) -> f64 {
    180.0 + 240.0 * (rarity.unwrap_or(1).clamp(1, 10) - 1) as f64
}

/// Eggs needed to get a pal of a specific gender: on average `1 / p` of them
/// hatch that gender, so the trait odds are paid that many more times.
pub fn eggs_for_gender(base_breedings: u32, gender_probability: f64) -> u32 {
    debug_assert!(gender_probability > 0.0);
    ((base_breedings as f64) / gender_probability)
        .ceil()
        .min(u32::MAX as f64) as u32
}

/// Wall-clock seconds to breed one pal once its parents are in hand: the eggs
/// laid back to back, plus one incubation at the end.
pub fn self_seconds(expected_eggs: u32, incubation: f64) -> f64 {
    expected_eggs as f64 * SECONDS_PER_EGG + incubation
}

/// Wall-clock seconds until BOTH parents are in hand.
///
/// Two bred parents share the one farm: the second brood starts as soon as the
/// first egg is laid, so only the first egg's breeding time is serialized and
/// the rest of its incubation overlaps. A caught or owned parent takes no farm
/// time (`incubation: None`), so its effort simply adds.
pub fn combine_parents(
    first: f64,
    first_incubation: Option<f64>,
    second: f64,
    second_incubation: Option<f64>,
) -> f64 {
    let (Some(first_incubation), Some(second_incubation)) = (first_incubation, second_incubation)
    else {
        return first + second;
    };
    // Whichever parent is ready sooner should go first; try both orders.
    let first_leads = first.max(first - first_incubation + second);
    let second_leads = second.max(second - second_incubation + first);
    first_leads.min(second_leads)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bigger_pals_take_longer() {
        assert!(incubation_seconds(Some(1)) < incubation_seconds(Some(5)));
        assert!(incubation_seconds(Some(5)) < incubation_seconds(Some(8)));
        assert_eq!(incubation_seconds(Some(8)), 7200.0);
        assert!(catch_seconds(Some(1)) < catch_seconds(Some(10)));
    }

    #[test]
    fn gender_odds_round_up() {
        assert_eq!(eggs_for_gender(3, 0.5), 6);
        assert_eq!(eggs_for_gender(3, 0.9), 4);
        assert_eq!(eggs_for_gender(1, 1.0), 1);
    }

    /// A caught parent adds its catch time; two bred parents overlap the
    /// first egg's incubation with the second brood.
    #[test]
    fn combining_parents() {
        assert_eq!(combine_parents(100.0, None, 50.0, None), 150.0);
        // first: 1000s of work ending in a 600s egg; second: 3000s of work.
        // Doing the second during the tail of the first's incubation saves 600s.
        let overlapped = combine_parents(1000.0, Some(600.0), 3000.0, Some(600.0));
        assert_eq!(overlapped, 3400.0);
    }
}
