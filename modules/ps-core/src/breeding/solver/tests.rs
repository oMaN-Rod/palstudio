use super::*;
use crate::breeding::model::IvValues;
use crate::gamedata::GameData;

fn load_repo_db() -> BreedingDB {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/json");
    let gd = GameData::load(&dir).expect("game data loads");
    BreedingDB::from_game_data(&gd).expect("breeding db builds")
}

fn selected(picks: &[(&str, &str)]) -> super::super::sources::SelectedSource {
    use super::super::sources::{SelectedPalInput, SelectedSource};
    SelectedSource::new(
        picks
            .iter()
            .map(|(species, gender)| SelectedPalInput {
                species: species.to_string(),
                gender: Some(gender.to_string()),
                passives: Vec::new(),
                ivs: None,
            })
            .collect(),
    )
}

#[test]
fn solve_selection_finds_direct_child_chain() {
    let db = load_repo_db();
    // Alpaca + Alpaca → Alpaca, so targeting Alpaca with 0 required passives
    // must yield at least the self-breed chain.
    let source = selected(&[("Alpaca", "Any")]);
    let spec = BreedingSpec {
        target_pal: "Alpaca".to_string(),
        max_generations: 2,
        ..Default::default()
    };
    let chains = solve(&db, &source, &spec);
    assert!(
        !chains.is_empty(),
        "should find at least the self-breed chain"
    );
}

#[test]
fn solve_owned_source_empty_when_no_pals() {
    let db = load_repo_db();
    let source = super::super::sources::OwnedSource::new(vec![]);
    let spec = BreedingSpec {
        target_pal: "Anubis".to_string(),
        ..Default::default()
    };
    let chains = solve(&db, &source, &spec);
    assert!(chains.is_empty(), "no owned pals → no chains");
}

/// The chain's last step makes the target, parents precede children, and
/// every estimate is populated. Chains come out cheapest first.
#[test]
fn chains_are_ordered_by_estimated_time() {
    let db = load_repo_db();
    // "Go catch whatever" gives the solver the whole roster to work with.
    let source = super::super::sources::WildSource::new();
    let spec = BreedingSpec {
        target_pal: "Anubis".to_string(),
        max_generations: 3,
        max_results: 5,
        max_wild_pals: None,
        ..Default::default()
    };
    let (chains, stats) = solve_detailed(&db, &source, &spec);
    assert!(!chains.is_empty());
    assert!(stats.pairs_bred > 0);
    for pair in chains.windows(2) {
        assert!(
            pair[0].estimate_seconds <= pair[1].estimate_seconds + 1e-9,
            "cheaper chains first: {} vs {}",
            pair[0].estimate_seconds,
            pair[1].estimate_seconds
        );
    }
    for chain in &chains {
        assert_eq!(chain.steps.last().unwrap().child, "Anubis");
        assert!(chain.expected_eggs >= 1);
        assert!(chain.estimate_seconds > 0.0);
        for (i, step) in chain.steps.iter().enumerate() {
            assert!(step.chance > 0.0 && step.chance <= 1.0, "step {i}");
            for parent in [step.parent_a_step, step.parent_b_step]
                .into_iter()
                .flatten()
            {
                assert!(parent < i, "step {i}'s parent must come first");
            }
        }
    }
}

/// A route only qualifies once it has every requested passive.
#[test]
fn required_passives_must_all_be_present() {
    let db = load_repo_db();
    use super::super::sources::{SelectedPalInput, SelectedSource};
    // Two Foxparks (Kitsunebi) that each hold one of the two wanted passives.
    let source = SelectedSource::new(vec![
        SelectedPalInput {
            species: "Kitsunebi".to_string(),
            gender: Some("Male".to_string()),
            passives: vec!["Runner".to_string()],
            ivs: None,
        },
        SelectedPalInput {
            species: "Kitsunebi".to_string(),
            gender: Some("Female".to_string()),
            passives: vec!["Swift".to_string()],
            ivs: None,
        },
    ]);
    let spec = BreedingSpec {
        target_pal: "Kitsunebi".to_string(),
        required_passives: vec!["Runner".to_string(), "Swift".to_string()],
        max_generations: 2,
        max_results: 5,
        ..Default::default()
    };
    let chains = solve(&db, &source, &spec);
    assert!(
        !chains.is_empty(),
        "Runner + Swift can be bred onto a Foxparks"
    );
    for chain in &chains {
        let has = |p: &str| chain.final_passives.iter().any(|x| x == p);
        assert!(
            has("Runner") && has("Swift"),
            "{}",
            chain.final_passives.join(",")
        );
        assert_eq!(chain.matched_passives.len(), 2);
    }
}

/// A target gender multiplies the final step's eggs by `1 / p`, so asking
/// for the rarer gender costs more. King Alpaca is 90% male.
#[test]
fn target_gender_is_priced_in() {
    let db = load_repo_db();
    let source = selected(&[("AmaterasuWolf", "Any"), ("PinkCat", "Any")]);
    let run = |gender: Option<&str>| {
        solve(
            &db,
            &source,
            &BreedingSpec {
                target_pal: "KingAlpaca".to_string(),
                target_gender: gender.map(|g| Gender::coerce(Some(g))),
                max_generations: 2,
                max_results: 1,
                ..Default::default()
            },
        )
    };
    let any = run(None).pop().expect("a route exists");
    let female = run(Some("Female")).pop().expect("a route exists");
    assert!(
        female.estimate_seconds > any.estimate_seconds,
        "female King Alpaca ({}) should cost more than any gender ({})",
        female.estimate_seconds,
        any.estimate_seconds
    );
    assert_eq!(
        female.steps.last().unwrap().child_gender,
        Some(Gender::Female)
    );
    assert!(
        female.steps.last().unwrap().expected_eggs > any.steps.last().unwrap().expected_eggs,
        "the rarer gender needs more eggs"
    );
}

/// Two owned pals of one species with different passives are two separate
/// starting candidates, and the plan says which of them must be which sex.
#[test]
fn same_species_different_passives_are_distinct_candidates() {
    let db = load_repo_db();
    use super::super::sources::{OwnedPalInput, OwnedSource};
    let owned = OwnedSource::new(vec![
        OwnedPalInput {
            character_id: "Kitsunebi".to_string(),
            gender: Some("Male".to_string()),
            passive_skills: vec!["Runner".to_string()],
            ivs: None,
            instance_id: Some(serde_json::json!("inst-a")),
            nickname: None,
            level: None,
            owner_uid: None,
        },
        OwnedPalInput {
            character_id: "Kitsunebi".to_string(),
            gender: Some("Female".to_string()),
            passive_skills: vec!["Swift".to_string()],
            ivs: None,
            instance_id: Some(serde_json::json!("inst-b")),
            nickname: None,
            level: None,
            owner_uid: None,
        },
    ]);
    let chains = solve(
        &db,
        &owned,
        &BreedingSpec {
            target_pal: "Kitsunebi".to_string(),
            required_passives: vec!["Runner".to_string(), "Swift".to_string()],
            max_generations: 2,
            ..Default::default()
        },
    );
    let chain = chains.first().expect("the two Foxparks can be bred");
    assert_eq!(chain.generations, 1);
    assert_eq!(chain.steps[0].parent_a, "Kitsunebi");
    assert_eq!(chain.steps[0].parent_b, "Kitsunebi");
    // Two individuals, one of each sex.
    let mut genders: Vec<&str> = chain.sources.iter().map(|s| s.gender.as_str()).collect();
    genders.sort_unstable();
    assert_eq!(genders, ["Female", "Male"]);
    assert_eq!(chain.sources.len(), 2);
    assert_eq!(
        chain.sources[0].passives.len() + chain.sources[1].passives.len(),
        2
    );
}

/// The wanted passives are never the ones dropped when the parents overflow
/// a child's four slots. This used to cap the union alphabetically, so a
/// passive late in the alphabet silently vanished.
#[test]
fn wanted_passives_survive_a_full_pool() {
    let db = load_repo_db();
    use super::super::sources::{SelectedPalInput, SelectedSource};
    // Five distinct passives between the parents; "Swift" sorts last but is the one asked for.
    let source = SelectedSource::new(vec![
        SelectedPalInput {
            species: "SheepBall".to_string(),
            gender: Some("Male".to_string()),
            passives: vec![
                "Artisan".to_string(),
                "Brave".to_string(),
                "Ferocious".to_string(),
            ],
            ivs: None,
        },
        SelectedPalInput {
            species: "SheepBall".to_string(),
            gender: Some("Female".to_string()),
            passives: vec!["Legend".to_string(), "Swift".to_string()],
            ivs: None,
        },
    ]);
    let chains = solve(
        &db,
        &source,
        &BreedingSpec {
            target_pal: "SheepBall".to_string(),
            required_passives: vec!["Swift".to_string()],
            max_generations: 2,
            max_results: 3,
            ..Default::default()
        },
    );
    assert!(
        !chains.is_empty(),
        "Swift can be inherited from a five-passive pool"
    );
    for chain in &chains {
        assert!(
            chain.final_passives.iter().any(|p| p == "Swift"),
            "{:?}",
            chain.final_passives
        );
    }
}

/// The IV model as palcalc describes it. All three stats are wanted; both
/// parents clear HP, only one clears Attack and only the other clears Defense.
/// That is 5/18 for the stat set, halved once each for Attack and Defense:
/// 5/72 per egg, so 15 eggs. Neither parent qualifies alone, so the result
/// can only come from breeding.
#[test]
fn ivs_are_priced_like_palcalc() {
    let db = load_repo_db();
    use super::super::sources::{OwnedPalInput, OwnedSource};
    let owned = |gender: &str, attack: u8, defense: u8| OwnedPalInput {
        character_id: "Kitsunebi".to_string(),
        gender: Some(gender.to_string()),
        passive_skills: Vec::new(),
        ivs: Some(IvValues {
            hp: 100,
            attack,
            defense,
        }),
        instance_id: None,
        nickname: None,
        level: None,
        owner_uid: None,
    };
    let source = OwnedSource::new(vec![owned("Male", 100, 0), owned("Female", 0, 100)]);
    let (chains, stats) = solve_detailed(
        &db,
        &source,
        &BreedingSpec {
            target_pal: "Kitsunebi".to_string(),
            required_ivs: IvTarget {
                hp: Some(90),
                attack: Some(90),
                defense: Some(90),
            },
            max_generations: 1,
            max_results: 1,
            ..Default::default()
        },
    );
    let chain = chains
        .first()
        .unwrap_or_else(|| panic!("IVs can be bred for: {stats:?}"));
    let step = &chain.steps[0];
    assert!(
        (step.chance - 5.0 / 72.0).abs() < 1e-9,
        "chance {}",
        step.chance
    );
    assert_eq!(step.expected_eggs, 15);
}

/// An owned pal that already meets every requirement is the answer, and it
/// costs nothing: no breeding, no eggs.
#[test]
fn an_owned_pal_that_already_qualifies_wins() {
    let db = load_repo_db();
    let source = selected(&[("Kitsunebi", "Female")]);
    let chains = solve(
        &db,
        &source,
        &BreedingSpec {
            target_pal: "Kitsunebi".to_string(),
            target_gender: Some(Gender::Female),
            max_generations: 3,
            ..Default::default()
        },
    );
    let chain = chains.first().expect("the owned pal is the answer");
    assert!(chain.steps.is_empty());
    assert_eq!(chain.expected_eggs, 0);
    assert_eq!(chain.estimate_seconds, 0.0);
}

/// `max_wild_pals` caps how many caught pals a route may use (palcalc's
/// `MaxWildPals`, default 1). Kitsun Noct + IceHorse is a direct Anubis combo,
/// so one owned Kitsun Noct needs exactly one wild pal — and with none allowed
/// a lone male has nothing it can breed with.
#[test]
fn wild_pals_per_route_can_be_capped() {
    use super::super::sources::{CompositeSource, WildSource};
    let db = load_repo_db();
    let wilds = |chain: &Chain| {
        chain
            .sources
            .iter()
            .filter(|s| s.source_type == "wild")
            .count()
    };
    let run = |max_wild: Option<u8>| {
        let source = CompositeSource::new(vec![
            Box::new(selected(&[("AmaterasuWolf_Dark", "Male")])),
            Box::new(WildSource::new()),
        ]);
        solve_detailed(
            &db,
            &source,
            &BreedingSpec {
                target_pal: "Anubis".to_string(),
                max_generations: 3,
                max_results: 5,
                max_wild_pals: max_wild,
                ..Default::default()
            },
        )
    };
    let (capped, _) = run(Some(1));
    assert!(
        !capped.is_empty(),
        "Kitsun Noct + a wild partner reaches Anubis"
    );
    assert!(
        capped.iter().all(|c| wilds(c) == 1),
        "exactly the one wild partner: {:?}",
        capped.iter().map(wilds).collect::<Vec<_>>()
    );

    let (open, _) = run(None);
    assert!(!open.is_empty());
    assert!(
        open.iter().any(|c| wilds(c) == 2),
        "unlimited, a route may catch both parents: {:?}",
        open.iter().map(wilds).collect::<Vec<_>>()
    );

    let (none, stats) = run(Some(0));
    assert!(
        none.is_empty(),
        "a lone male can't breed without a wild partner"
    );
    assert_eq!(stats.pairs_bred, 0, "nothing was even bred");
}
