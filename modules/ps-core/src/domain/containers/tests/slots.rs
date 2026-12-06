use super::*;

#[test]
fn container_slots_are_sparse_and_addressed_by_slot_index() {
    let data = game_data();
    let mut session = load_fixture_session("v1_relics");
    let ids: Vec<uuid::Uuid> = world::build_item_container_index(&session.level)
        .keys()
        .copied()
        .collect();

    let mut saw_sparse = false;
    for id in ids {
        let Some(dto) =
            read_item_container(&session.level, &mut session.caches, &data, id, "", None)
        else {
            continue;
        };
        if dto.slots.len() < dto.slot_num as usize {
            saw_sparse = true;
        }
        for (position, slot) in dto.slots.iter().enumerate() {
            if slot.slot_index as usize != position {
                saw_sparse = true;
            }
        }
    }
    assert!(
        saw_sparse,
        "no container in the fixture is sparse; the resize design assumes sparse storage"
    );
}

fn occupied_slot_indexes(dto: &ItemContainerDto) -> Vec<i32> {
    dto.slots
        .iter()
        .filter(|slot| {
            let static_id = slot.static_id.as_deref();
            static_id.is_some() && static_id != Some("") && static_id != Some("None")
        })
        .map(|slot| slot.slot_index)
        .collect()
}

#[test]
fn growing_a_container_raises_slot_num_without_adding_entries() {
    let game_data = game_data();
    let mut session = load_fixture_session("v1_relics");
    let id = uuid::Uuid::parse_str("38bbf73f-4634-efcc-0a61-05a94660c594").unwrap();
    let before = read_item_container(
        &session.level,
        &mut session.caches,
        &game_data,
        id,
        "",
        None,
    )
    .expect("resolves");
    assert!(
        !occupied_slot_indexes(&before).is_empty(),
        "fixture precondition: container must have at least one occupied slot"
    );
    let target = before.slot_num + 10;

    let outcome = set_container_slot_count(&mut session, id, target).expect("resizes");
    assert!(
        matches!(outcome, SlotCountOutcome::Resized { .. }),
        "{outcome:?}"
    );

    let after = read_item_container(
        &session.level,
        &mut session.caches,
        &game_data,
        id,
        "",
        None,
    )
    .expect("resolves");
    assert_eq!(after.slot_num, target);
    assert_eq!(
        after.slots.len(),
        before.slots.len(),
        "growing must not invent slot entries — an empty slot has no entry"
    );
}

#[test]
fn shrinking_below_an_occupied_slot_is_refused_and_changes_nothing() {
    let game_data = game_data();
    let mut session = load_fixture_session("v1_relics");
    let id = uuid::Uuid::parse_str("ee60c32f-42c6-9360-ac62-5aa680bd2f42").unwrap();
    let before = read_item_container(
        &session.level,
        &mut session.caches,
        &game_data,
        id,
        "",
        None,
    )
    .expect("resolves");
    assert!(
        before
            .slots
            .iter()
            .enumerate()
            .any(|(position, slot)| slot.slot_index as usize != position),
        "fixture precondition: needs an entry whose slot_index differs from its array \
         position, or this test cannot distinguish index-based filtering from position-based \
         filtering"
    );
    let highest = occupied_slot_indexes(&before)
        .into_iter()
        .max()
        .expect("fixture precondition: container has at least one occupied slot");
    assert!(
        highest > 0,
        "fixture precondition: highest occupied slot_index must be greater than 0"
    );
    let target = 5;
    assert!(
        target <= highest,
        "fixture precondition: target must fall at or below the highest occupied slot_index"
    );

    let outcome = set_container_slot_count(&mut session, id, target)
        .expect("returns an outcome rather than erroring");
    assert!(
        matches!(outcome, SlotCountOutcome::RefusedWouldDestroy { .. }),
        "{outcome:?}"
    );

    let after = read_item_container(
        &session.level,
        &mut session.caches,
        &game_data,
        id,
        "",
        None,
    )
    .expect("resolves");
    assert_eq!(
        after.slot_num, before.slot_num,
        "a refused resize must not write SlotNum"
    );
    assert_eq!(
        after.slots.len(),
        before.slots.len(),
        "a refused resize must not drop entries"
    );
}

#[test]
fn shrinking_above_every_occupied_slot_succeeds_and_keeps_the_items() {
    let game_data = game_data();
    let mut session = load_fixture_session("v1_relics");
    let id = uuid::Uuid::parse_str("aa1a3081-4c17-304d-9db4-839bc66c0835").unwrap();
    let before = read_item_container(
        &session.level,
        &mut session.caches,
        &game_data,
        id,
        "",
        None,
    )
    .expect("resolves");
    let highest = occupied_slot_indexes(&before)
        .into_iter()
        .max()
        .expect("fixture precondition: container has at least one occupied slot");
    let target = highest + 1;
    assert!(
        target < before.slot_num,
        "fixture precondition: container must have headroom to shrink into"
    );

    let outcome = set_container_slot_count(&mut session, id, target).expect("resizes");
    assert!(
        matches!(outcome, SlotCountOutcome::Resized { .. }),
        "{outcome:?}"
    );

    let after = read_item_container(
        &session.level,
        &mut session.caches,
        &game_data,
        id,
        "",
        None,
    )
    .expect("resolves");
    assert_eq!(after.slot_num, target);
    assert_eq!(
        after.slots.len(),
        before.slots.len(),
        "no occupied slot may be lost"
    );
}

#[test]
fn repair_dangling_dynamic_items_mints_an_entry_for_a_slot_whose_record_is_gone() {
    let container_id = uuid::Uuid::nil();
    let (mut session, dangling_local_id) = session_with_a_dangling_slot(container_id, "SFBow_5");
    let game_data = game_data();

    assert_eq!(count_dangling_dynamic_items(&session).expect("count"), 1);
    assert!(
        read_common_container(&mut session, &game_data, container_id)
            .slots
            .is_empty(),
        "precondition: the broken slot is invisible to the reader before the repair"
    );

    let minted = repair_dangling_dynamic_items(&mut session, &game_data).expect("repair");
    assert_eq!(minted, 1);
    assert_eq!(
        count_dangling_dynamic_items(&session).expect("count"),
        0,
        "the command must converge in one run"
    );

    let dto = read_common_container(&mut session, &game_data, container_id);
    assert_eq!(
        dto.slots.len(),
        1,
        "the repaired slot must survive the reader"
    );
    assert_eq!(dto.slots[0].static_id, Some("SFBow_5".to_string()));
    let record = dto.slots[0]
        .dynamic_item
        .as_ref()
        .expect("the repaired slot carries a record");
    assert_eq!(record.local_id, dangling_local_id);
    assert_eq!(record.static_id, Some("SFBow_5".to_string()));
    assert_eq!(
        record.r#type,
        Some("weapon".to_string()),
        "the minted record's type comes from the item's own catalog entry"
    );
    assert_eq!(
        (record.durability, record.remaining_bullets),
        (Some(0.0), Some(0)),
        "a repaired weapon comes back at the minted defaults; its condition is not invented"
    );
    assert_eq!(record.passive_skill_list, Some(Vec::new()));
}

#[test]
fn repair_dangling_dynamic_items_recovers_a_slot_whose_item_the_catalog_does_not_list() {
    let container_id = uuid::Uuid::nil();
    let (mut session, _) = session_with_a_dangling_slot(container_id, "SomeWeapon");
    let game_data = game_data();

    assert_eq!(
        repair_dangling_dynamic_items(&mut session, &game_data).expect("repair"),
        1
    );

    let dto = read_common_container(&mut session, &game_data, container_id);
    assert_eq!(
        dto.slots.len(),
        1,
        "an item the catalog does not list must still be recovered"
    );
    let record = dto.slots[0]
        .dynamic_item
        .as_ref()
        .expect("the repaired slot carries a record");
    assert_eq!(
        record.r#type,
        Some("unknown".to_string()),
        "an undeterminable type mints a record with no condition payload at all"
    );
}

#[test]
fn repair_dangling_dynamic_items_ignores_a_slot_with_no_record_at_all() {
    let container_id = uuid::Uuid::nil();
    let slot = item_container_slot(0, 5, "Wood", props::EMPTY_UUID);
    let mut session = session_with_item_container(container_id, 10, vec![slot], vec![]);
    let game_data = game_data();

    assert_eq!(count_dangling_dynamic_items(&session).expect("count"), 0);
    assert_eq!(
        repair_dangling_dynamic_items(&mut session, &game_data).expect("repair"),
        0
    );
    assert!(
        world::dynamic_item_values(&session.level)
            .expect("values")
            .is_empty(),
        "a stackable item's nil id means no record exists to repair"
    );
    assert_eq!(
        read_common_container(&mut session, &game_data, container_id)
            .slots
            .len(),
        1,
        "the untouched slot must still read back"
    );
}

#[test]
fn repair_dangling_dynamic_items_leaves_an_intact_record_untouched() {
    let container_id = uuid::Uuid::nil();
    let local_id = uuid::Uuid::parse_str("aaaaaaaa-0000-0000-0000-000000000000").unwrap();
    let slot = item_container_slot(0, 1, "SFBow_5", local_id);
    let weapon = dynamic_item_entry(
        local_id,
        "SFBow_5",
        crate::ue::games::palworld::PalDynamicItemType::Weapon {
            leading_bytes: [0; 4],
            durability: 80.5,
            remaining_bullets: 12,
            passive_skill_list: vec!["Rare".to_string()],
            unknown_str: None,
            trailing_bytes: [0; 4],
        },
    );
    let mut session = session_with_item_container(container_id, 10, vec![slot], vec![weapon]);
    let game_data = game_data();

    let before = world::dynamic_item_values(&session.level)
        .expect("values")
        .clone();
    assert_eq!(count_dangling_dynamic_items(&session).expect("count"), 0);
    assert_eq!(
        repair_dangling_dynamic_items(&mut session, &game_data).expect("repair"),
        0
    );
    let after = world::dynamic_item_values(&session.level).expect("values");
    assert_eq!(
        before.len(),
        after.len(),
        "no entry may be added or removed"
    );
    assert_eq!(&before, after, "an intact record must not be rewritten");
}

/// The dry run's prediction and the real run's mint have to be the same
/// number: a prediction that under-reports is a silent item loss, not a
/// failing test. Two slots share one broken id here, so a per-slot count
/// would over-report by one against the entries actually appended.
#[test]
fn count_dangling_dynamic_items_predicts_exactly_what_repair_mints() {
    let container_id = uuid::Uuid::nil();
    let intact_id = uuid::Uuid::parse_str("aaaaaaaa-0000-0000-0000-000000000000").unwrap();
    let broken_id = uuid::Uuid::parse_str(DANGLING_LOCAL_ID).unwrap();
    let other_broken_id = uuid::Uuid::parse_str("eeeeeeee-0000-0000-0000-000000000000").unwrap();
    let weapon = dynamic_item_entry(
        intact_id,
        "SFBow_5",
        crate::ue::games::palworld::PalDynamicItemType::Weapon {
            leading_bytes: [0; 4],
            durability: 80.5,
            remaining_bullets: 12,
            passive_skill_list: Vec::new(),
            unknown_str: None,
            trailing_bytes: [0; 4],
        },
    );
    let slots = vec![
        item_container_slot(0, 1, "SFBow_5", intact_id),
        item_container_slot(1, 99, "Wood", props::EMPTY_UUID),
        item_container_slot(2, 1, "SFBow_5", broken_id),
        item_container_slot(3, 1, "SFBow_5", broken_id),
        item_container_slot(4, 1, "PalSphere", other_broken_id),
    ];
    let mut session = session_with_item_container(container_id, 10, slots, vec![weapon]);
    let game_data = game_data();

    let predicted = count_dangling_dynamic_items(&session).expect("count");
    assert_eq!(
        predicted, 2,
        "two distinct broken ids, not three broken slots"
    );

    let before = world::dynamic_item_values(&session.level)
        .expect("values")
        .len();
    let minted = repair_dangling_dynamic_items(&mut session, &game_data).expect("repair");
    let after = world::dynamic_item_values(&session.level)
        .expect("values")
        .len();

    assert_eq!(
        minted, predicted,
        "the dry run must predict what the real run mints"
    );
    assert_eq!(
        after - before,
        minted,
        "every minted record must be an entry actually added to the save"
    );
    assert_eq!(
        read_common_container(&mut session, &game_data, container_id)
            .slots
            .len(),
        5,
        "every slot must read back once the links are restored"
    );
}

#[test]
fn repair_dangling_dynamic_items_uses_a_freshly_built_index_not_a_stale_cache() {
    let container_id = uuid::Uuid::nil();
    let local_id = uuid::Uuid::parse_str("aaaaaaaa-0000-0000-0000-000000000000").unwrap();
    let slot = item_container_slot(0, 1, "SFBow_5", local_id);
    let weapon = dynamic_item_entry(
        local_id,
        "SFBow_5",
        crate::ue::games::palworld::PalDynamicItemType::Armor {
            leading_bytes: [0; 4],
            durability: 10.0,
            trailing_bytes: [0; 4],
        },
    );
    let mut session = session_with_item_container(container_id, 10, vec![slot], vec![weapon]);
    session.caches.dynamic_item_index = Some(std::collections::HashMap::new());
    let game_data = game_data();

    assert_eq!(
        count_dangling_dynamic_items(&session).expect("count"),
        0,
        "an emptied cache must not make an intact record look missing"
    );
    assert_eq!(
        repair_dangling_dynamic_items(&mut session, &game_data).expect("repair"),
        0
    );
    assert_eq!(
        world::dynamic_item_values(&session.level)
            .expect("values")
            .len(),
        1
    );
}

/// The shape this command exists for is a save whose whole
/// `DynamicItemSaveData` array went missing, so every equipment slot in it
/// dangles at once. Minting one entry at a time through a path that drops
/// the dynamic-item index makes that case cost one full rebuild per slot.
#[test]
fn repair_dangling_dynamic_items_mints_many_records_without_a_rebuild_per_mint() {
    const N: usize = 4000;
    let container_id = uuid::Uuid::nil();
    let slots = (0..N)
        .map(|i| {
            let local_id =
                uuid::Uuid::from_u128(0x2000_0000_0000_0000_0000_0000_0000_0000 + i as u128);
            item_container_slot(i as i32, 1, "SFBow_5", local_id)
        })
        .collect();
    let mut session = session_with_item_container(container_id, N as i32, slots, vec![]);
    let game_data = game_data();

    let start = std::time::Instant::now();
    let minted = repair_dangling_dynamic_items(&mut session, &game_data).expect("repair");
    let elapsed = start.elapsed();

    assert_eq!(minted, N);
    assert!(
        elapsed < std::time::Duration::from_millis(1500),
        "repairing {N} dangling links took {elapsed:?}; a per-mint index rebuild makes this \
         cost O(N^2)"
    );
}

/// The corpus fixture is intact -- it carries no dangling link at all -- so
/// what this pins is the false-positive side: a sweep that misread a nil id,
/// or resolved records against the wrong index, would mint records for a
/// real save's thousands of healthy slots.
#[test]
fn the_corpus_fixture_has_no_dangling_links_and_the_sweep_mints_nothing() {
    let mut session = load_fixture_session("v1_relics");
    let game_data = game_data();

    let before = world::dynamic_item_values(&session.level)
        .expect("values")
        .len();
    assert!(
        before > 0,
        "fixture precondition: the corpus must hold dynamic items, or this proves nothing"
    );

    assert_eq!(count_dangling_dynamic_items(&session).expect("count"), 0);
    assert_eq!(
        repair_dangling_dynamic_items(&mut session, &game_data).expect("repair"),
        0
    );
    assert_eq!(
        world::dynamic_item_values(&session.level)
            .expect("values")
            .len(),
        before,
        "an intact save must come out byte-for-byte as long as it went in"
    );
}
