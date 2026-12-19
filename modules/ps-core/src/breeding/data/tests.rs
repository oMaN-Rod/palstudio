use super::*;

fn load_repo_db() -> BreedingDB {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/json");
    let gd = GameData::load(&dir).expect("game data loads");
    BreedingDB::from_game_data(&gd).expect("breeding db builds")
}

#[test]
fn forward_resolves_formula_and_unique_combos() {
    let db = load_repo_db();
    assert_eq!(db.forward("Alpaca", "Alpaca").as_deref(), Some("Alpaca"));
    assert_eq!(
        db.forward("LazyDragon", "ElecCat").as_deref(),
        Some("LazyDragon_Electric")
    );
    assert_eq!(
        db.forward("ElecCat", "LazyDragon").as_deref(),
        Some("LazyDragon_Electric")
    );
    assert_eq!(db.forward("Alpaca", "DoesNotExist"), None);
}

#[test]
fn unique_combo_override_takes_precedence() {
    let db = load_repo_db();
    // Where a pair is both a formula and a unique combo, the unique child wins.
    let child = db.forward("LazyDragon", "ElecCat").unwrap();
    assert_eq!(child, "LazyDragon_Electric");
    assert!(db.is_unique_combo("LazyDragon", "ElecCat", &child));
}

/// A self-pair is an ordinary table row, not a "breeds true" shortcut. The
/// generator runs it through the game's recipe → rank path, so it only
/// breeds true when that path says so. KingWhale (Panthalus) is IgnoreCombi,
/// which the game skips when it picks a child by breeding rank, so two of
/// them make the nearest breedable pal instead.
#[test]
fn self_pairs_come_from_the_table() {
    let db = load_repo_db();
    for tribe in db.breedable_tribes() {
        let rows = db.forward_all(&tribe, &tribe);
        // Pals outside the formula universe with no self-recipe (unreleased
        // placeholders) have no row at all; everything else resolves.
        if rows.is_empty() {
            assert!(
                matches!(
                    tribe.as_str(),
                    "CandleWitch" | "StrawHatCat" | "VolcanicTurtle"
                ),
                "{tribe} + {tribe} should resolve"
            );
            continue;
        }
        assert_eq!(rows.len(), 1, "{tribe} has one self-pair outcome");
        let expected = match tribe.as_str() {
            "KingWhale" | "WorldTreeDragon" => "DomeArmorDragon",
            // Flower-crowned Gumoss ties Gumoss on rank and loses on table order.
            "PlantSlime_Flower" => "PlantSlime",
            // Golden Chikipi shares ChickenPal’s tribe and rank in 1.1.
            "ChickenPal_Gold" => "ChickenPal",
            other => other,
        };
        assert_eq!(rows[0].child, expected, "{tribe} + {tribe}");
    }
}

#[test]
fn same_species_forward_and_reverse_agree() {
    let db = load_repo_db();
    let tribes = db.breedable_tribes();
    let mut reverse: Vec<(String, String)> = tribes
        .iter()
        .flat_map(|child| {
            db.child_to_parents(child)
                .iter()
                .filter(|p| p.parent_a == p.parent_b)
                .map(|p| (p.parent_a.to_string(), child.clone()))
        })
        .collect();
    let mut forward: Vec<(String, String)> = tribes
        .iter()
        .flat_map(|tribe| {
            db.forward_all(tribe, tribe)
                .into_iter()
                .map(|o| (tribe.clone(), o.child))
        })
        .collect();
    reverse.sort();
    forward.sort();
    assert_eq!(forward, reverse);
}

/// Regression: the C# parser de-dupes `DT_PalMonsterParameter` by tribe, and
/// flower-crowned Gumoss (tribe PlantSlime) collapsed into plain Gumoss, so all
/// 299 of its pairs went missing. The generator restores it from pals.json.
#[test]
fn flower_gumoss_is_a_full_breeding_participant() {
    let db = load_repo_db();
    assert!(db.is_breedable("PlantSlime_Flower"));
    // Same tribe and rank as Gumoss, so every partner gives the same child.
    for other in ["ChickenPal", "Anubis", "SheepBall", "WorldTreeDragon"] {
        assert_eq!(
            db.forward("PlantSlime_Flower", other),
            db.forward("PlantSlime", other),
            "PlantSlime_Flower + {other}"
        );
    }
    assert_eq!(
        db.forward("PlantSlime_Flower", "PlantSlime_Flower")
            .as_deref(),
        Some("PlantSlime")
    );
    assert!(db.reachable("PlantSlime_Flower", "ChickenPal", 5));
}

/// `DT_PalCombiUnique` gates CatMage + FoxMage on parent gender: the male
/// CatMage line yields FoxMage_Dark, the female one CatMage_Fire. Both must
/// survive — a pair-keyed map would drop one.
#[test]
fn gender_gated_unique_combo_keeps_both_children() {
    let db = load_repo_db();
    let all = db.forward_all("CatMage", "FoxMage");
    let mut kids: Vec<&str> = all.iter().map(|o| o.child.as_str()).collect();
    kids.sort_unstable();
    assert_eq!(kids, ["CatMage_Fire", "FoxMage_Dark"]);

    let male_cat = db.forward_gendered("CatMage", Gender::Male, "FoxMage", Gender::Female);
    assert_eq!(male_cat.len(), 1);
    assert_eq!(male_cat[0].child, "FoxMage_Dark");

    let female_cat = db.forward_gendered("CatMage", Gender::Female, "FoxMage", Gender::Male);
    assert_eq!(female_cat.len(), 1);
    assert_eq!(female_cat[0].child, "CatMage_Fire");

    // Reversing the query order moves the gate to the other slot.
    let flipped = db.forward_gendered("FoxMage", Gender::Female, "CatMage", Gender::Male);
    assert_eq!(flipped.len(), 1);
    assert_eq!(flipped[0].child, "FoxMage_Dark");

    assert_eq!(
        db.forward_gendered("CatMage", Gender::Wildcard, "FoxMage", Gender::Wildcard)
            .len(),
        2
    );
}

/// Regression: the generator once read tribe names from the `EPalTribeID`
/// enum, which spells Fuack "Blueplatypus" while its CharacterID (and every
/// save file) uses "BluePlatypus". Save Mode silently dropped every Fuack.
#[test]
fn species_keys_use_character_id_casing() {
    let db = load_repo_db();
    assert!(db.is_breedable("BluePlatypus"));
    assert!(!db.is_breedable("Blueplatypus"));
    assert_eq!(db.min_steps("BluePlatypus", "BluePlatypus"), Some(0));
}

/// Regression: the legacy PST table dropped every formula pair involving an
/// `ignore_combi` pal, so pairs like Bastigor + Chikipi → Felbat reported
/// no child. The flag only bars those pals from being formula *results*
/// (unique-combo children breed only via their combo); they still
/// participate as parents. Verified structurally: every breedable pal must
/// pair with partners other than itself, with the reported combo as one
/// concrete instance.
#[test]
fn formula_pairs_cover_all_breedable_pals() {
    let db = load_repo_db();
    let mut parent_with_partner: std::collections::HashSet<String> =
        std::collections::HashSet::new();
    for tribe in db.breedable_tribes() {
        for pair in db.child_to_parents(&tribe) {
            if pair.parent_a != pair.parent_b {
                parent_with_partner.insert(pair.parent_a.clone());
                parent_with_partner.insert(pair.parent_b.clone());
            }
        }
    }
    // Unreleased placeholders that ship in pal_info but have no breeding
    // data ("Unidentified Pal" entries plus the boss entries whose only rank
    // is the 9999 sentinel).
    let placeholders = [
        "BlackFurDragon",
        "CandleWitch",
        "ElecLion",
        "StrawHatCat",
        "VolcanicTurtle",
    ];
    for tribe in db.breedable_tribes() {
        if placeholders.contains(&tribe.as_str()) {
            continue;
        }
        assert!(
            parent_with_partner.contains(&tribe),
            "{tribe} has no breeding pair with a different partner"
        );
    }

    let rows = db.forward_all("SnowTigerBeastman", "ChickenPal");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].child, "CatVampire");
    assert_eq!(rows[0].combo_type, ComboType::Formula);
    assert!(db.reachable("SnowTigerBeastman", "CatVampire", 1));
}

/// IgnoreCombi pals still take part as parents, but the game skips them when
/// it picks a child by breeding rank. So nothing breeds INTO KingWhale
/// (Panthalus): the only way to get one is to catch it.
#[test]
fn ignore_combi_pals_are_never_formula_results() {
    let db = load_repo_db();
    assert!(db.is_unique_combo("IceHorse", "IceHorse", "IceHorse"));
    for (parents, child) in [
        (("DomeArmorDragon", "WorldTreeDragon"), "KingWhale"),
        (("KingWhale", "WorldTreeDragon"), "KingWhale"),
    ] {
        let got = db.forward(parents.0, parents.1);
        assert_ne!(
            got.as_deref(),
            Some(child),
            "{parents:?} must not give {child}"
        );
    }
    assert_eq!(db.min_steps("ChickenPal", "KingWhale"), None);
    // A recipe can still name an IgnoreCombi pal as its child.
    assert!(db.is_unique_combo("Horus", "Umihebi", "Horus_Water"));
}

#[test]
fn breedable_tribes_sorted_and_nonempty() {
    let db = load_repo_db();
    let tribes = db.breedable_tribes();
    assert!(!tribes.is_empty());
    let names: Vec<String> = tribes.iter().map(|t| db.display_name(t)).collect();
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(names, sorted);
}

#[test]
fn reachable_handles_sentinel_and_self() {
    let db = load_repo_db();
    assert!(db.reachable("Alpaca", "Alpaca", 0));
    if let Some(child) = db.forward("Alpaca", "Deer") {
        assert!(
            db.reachable("Alpaca", &child, 5),
            "Alpaca should reach its own child {child}"
        );
    }
}
