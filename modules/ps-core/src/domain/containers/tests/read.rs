use super::*;

#[test]
fn read_character_container_decodes_size_and_slots() {
    let container_id = uuid::Uuid::parse_str("11111111-2222-3333-4444-555555555555").unwrap();
    let pal_id = uuid::Uuid::parse_str("aaaaaaaa-2222-3333-4444-555555555555").unwrap();
    let save = save_with_one_container(container_id, 5, vec![(2, pal_id)]);

    let view = read_character_container(&save, 0).expect("readable");
    assert_eq!(view.container_id, container_id);
    assert_eq!(view.size, 5);
    assert_eq!(view.slots.len(), 1);
    assert_eq!(view.slots[0].slot_index, 2);
    assert_eq!(view.slots[0].pal_id, Some(pal_id));
}

#[test]
fn read_character_container_returns_none_for_missing_entry_index() {
    let container_id = uuid::Uuid::nil();
    let save = save_with_one_container(container_id, 5, vec![]);
    assert!(read_character_container(&save, 99).is_none());
}

#[test]
fn add_pal_assigns_the_first_free_slot_when_no_slot_requested() {
    let container_id = uuid::Uuid::parse_str("11111111-2222-3333-4444-555555555555").unwrap();
    let existing_pal = uuid::Uuid::parse_str("aaaaaaaa-2222-3333-4444-555555555555").unwrap();
    let mut save = save_with_one_container(container_id, 3, vec![(0, existing_pal)]);

    let new_pal = uuid::Uuid::parse_str("bbbbbbbb-2222-3333-4444-555555555555").unwrap();
    let assigned = character_container_add_pal(&mut save, 0, new_pal, None).unwrap();

    assert_eq!(
        assigned,
        Some(1),
        "slot 0 taken, slot 1 is the first free index"
    );
    let view = read_character_container(&save, 0).unwrap();
    assert_eq!(view.slots.len(), 2);
    assert!(view
        .slots
        .iter()
        .any(|slot| slot.pal_id == Some(new_pal) && slot.slot_index == 1));
}

#[test]
fn add_pal_honors_an_explicit_requested_slot() {
    let container_id = uuid::Uuid::nil();
    let mut save = save_with_one_container(container_id, 5, vec![]);
    let pal_id = uuid::Uuid::parse_str("cccccccc-2222-3333-4444-555555555555").unwrap();

    let assigned = character_container_add_pal(&mut save, 0, pal_id, Some(4)).unwrap();

    assert_eq!(assigned, Some(4));
    let view = read_character_container(&save, 0).unwrap();
    assert_eq!(view.slots[0].slot_index, 4);
}

#[test]
fn add_pal_returns_none_when_the_container_is_full() {
    let container_id = uuid::Uuid::nil();
    let occupant_a = uuid::Uuid::parse_str("aaaaaaaa-0000-0000-0000-000000000000").unwrap();
    let occupant_b = uuid::Uuid::parse_str("bbbbbbbb-0000-0000-0000-000000000000").unwrap();
    let mut save = save_with_one_container(container_id, 2, vec![(0, occupant_a), (1, occupant_b)]);

    let new_pal = uuid::Uuid::parse_str("cccccccc-0000-0000-0000-000000000000").unwrap();
    let assigned = character_container_add_pal(&mut save, 0, new_pal, None).unwrap();

    assert_eq!(
        assigned, None,
        "size == occupied slots: full container returns None"
    );
    assert_eq!(
        read_character_container(&save, 0).unwrap().slots.len(),
        2,
        "a full container must not gain a slot"
    );
}

#[test]
fn remove_pal_removes_only_the_first_matching_slot() {
    let container_id = uuid::Uuid::nil();
    let pal_id = uuid::Uuid::parse_str("dddddddd-0000-0000-0000-000000000000").unwrap();
    let other_pal = uuid::Uuid::parse_str("eeeeeeee-0000-0000-0000-000000000000").unwrap();
    let mut save = save_with_one_container(container_id, 5, vec![(0, pal_id), (1, other_pal)]);

    character_container_remove_pal(&mut save, 0, pal_id).unwrap();

    let view = read_character_container(&save, 0).unwrap();
    assert_eq!(view.slots.len(), 1);
    assert_eq!(view.slots[0].pal_id, Some(other_pal));
}

#[test]
fn remove_pal_absent_pal_id_is_a_silent_no_op() {
    let container_id = uuid::Uuid::nil();
    let pal_id = uuid::Uuid::parse_str("dddddddd-0000-0000-0000-000000000000").unwrap();
    let mut save = save_with_one_container(container_id, 5, vec![(0, pal_id)]);

    let absent = uuid::Uuid::parse_str("ffffffff-0000-0000-0000-000000000000").unwrap();
    character_container_remove_pal(&mut save, 0, absent).unwrap();

    assert_eq!(read_character_container(&save, 0).unwrap().slots.len(), 1);
}

/// Pins the module invariant: slot mutations never move a container's position in `CharacterContainerSaveData`.
#[test]
fn container_position_in_the_map_is_stable_across_add_and_remove() {
    let first_id = uuid::Uuid::parse_str("11111111-0000-0000-0000-000000000000").unwrap();
    let second_id = uuid::Uuid::parse_str("22222222-0000-0000-0000-000000000000").unwrap();

    let mut first_key = Properties::default();
    first_key.insert("ID", guid_property(first_id));
    let mut first_value = Properties::default();
    first_value.insert("SlotNum", props::int_property(5));
    first_value.insert("Slots", Property::Array(ValueVec::Struct(vec![])));

    let mut second_key = Properties::default();
    second_key.insert("ID", guid_property(second_id));
    let mut second_value = Properties::default();
    second_value.insert("SlotNum", props::int_property(5));
    second_value.insert("Slots", Property::Array(ValueVec::Struct(vec![])));

    let mut world_save_data = Properties::default();
    world_save_data.insert(
        "CharacterContainerSaveData",
        Property::Map(vec![
            crate::ue::MapEntry {
                key: struct_property(first_key),
                value: struct_property(first_value),
            },
            crate::ue::MapEntry {
                key: struct_property(second_key),
                value: struct_property(second_value),
            },
        ]),
    );
    let mut root_properties = Properties::default();
    root_properties.insert("worldSaveData", struct_property(world_save_data));
    let mut save = minimal_save(root_properties);

    let before = world::build_character_container_index(&save);
    assert_eq!(before.get(&second_id), Some(&1));

    let pal_id = uuid::Uuid::parse_str("33333333-0000-0000-0000-000000000000").unwrap();
    character_container_add_pal(&mut save, 0, pal_id, None).unwrap();
    character_container_remove_pal(&mut save, 0, pal_id).unwrap();

    let after = world::build_character_container_index(&save);
    assert_eq!(
        after.get(&second_id),
        Some(&1),
        "mutating container 0's Slots must never move container 1's position"
    );
}

#[test]
fn read_item_container_reads_slot_num_type_and_key() {
    let container_id = uuid::Uuid::parse_str("11111111-2222-3333-4444-555555555555").unwrap();
    let save = save_with_item_container(container_id, 42, vec![], vec![]);
    let mut caches = WorldCaches::default();
    let data = game_data();

    let dto = read_item_container(
        &save,
        &mut caches,
        &data,
        container_id,
        "CommonContainer",
        Some("SomeKey".to_string()),
    )
    .expect("container resolves");

    assert_eq!(dto.id, container_id);
    assert_eq!(dto.r#type, "CommonContainer");
    assert_eq!(dto.slot_num, 42);
    assert_eq!(dto.key, Some("SomeKey".to_string()));
    assert!(dto.slots.is_empty());
}

#[test]
fn read_item_container_returns_none_for_an_unknown_container_id() {
    let save = save_with_item_container(uuid::Uuid::nil(), 1, vec![], vec![]);
    let mut caches = WorldCaches::default();
    let data = game_data();

    assert!(read_item_container(
        &save,
        &mut caches,
        &data,
        uuid::Uuid::parse_str("99999999-2222-3333-4444-555555555555").unwrap(),
        "CommonContainer",
        None,
    )
    .is_none());
}

#[test]
fn read_item_container_keeps_a_slot_with_no_dynamic_item_reference() {
    let container_id = uuid::Uuid::nil();
    let slot = item_container_slot(0, 5, "Wood", props::EMPTY_UUID);
    let save = save_with_item_container(container_id, 10, vec![slot], vec![]);
    let mut caches = WorldCaches::default();
    let data = game_data();

    let dto = read_item_container(
        &save,
        &mut caches,
        &data,
        container_id,
        "CommonContainer",
        None,
    )
    .unwrap();

    assert_eq!(dto.slots.len(), 1);
    assert_eq!(dto.slots[0].static_id, Some("Wood".to_string()));
    assert_eq!(dto.slots[0].count, 5);
    // A plain stackable item's `local_id` is the raw nil UUID, not null.
    assert_eq!(dto.slots[0].local_id, Some(props::EMPTY_UUID));
    assert_eq!(
        serde_json::to_value(&dto.slots[0]).unwrap()["local_id"],
        serde_json::json!("00000000-0000-0000-0000-000000000000"),
        "a plain slot's local_id must serialize as the nil UUID string, not null"
    );
    assert!(dto.slots[0].dynamic_item.is_none());
}

#[test]
fn read_item_container_drops_a_slot_whose_dynamic_item_is_missing() {
    let container_id = uuid::Uuid::nil();
    let dangling_local_id = uuid::Uuid::parse_str("dddddddd-0000-0000-0000-000000000000").unwrap();
    let slot = item_container_slot(0, 1, "SomeWeapon", dangling_local_id);
    let save = save_with_item_container(container_id, 10, vec![slot], vec![]);
    let mut caches = WorldCaches::default();
    let data = game_data();

    let dto = read_item_container(
        &save,
        &mut caches,
        &data,
        container_id,
        "CommonContainer",
        None,
    )
    .unwrap();

    assert!(
        dto.slots.is_empty(),
        "a slot with a dangling dynamic-item reference must be dropped, not kept with dynamic_item: None"
    );
}

#[test]
fn read_item_container_resolves_a_weapon_dynamic_item() {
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
    let save = save_with_item_container(container_id, 10, vec![slot], vec![weapon]);
    let mut caches = WorldCaches::default();
    let data = game_data();

    let dto = read_item_container(
        &save,
        &mut caches,
        &data,
        container_id,
        "WeaponLoadOutContainer",
        None,
    )
    .unwrap();

    assert_eq!(dto.slots.len(), 1);
    let item = dto.slots[0].dynamic_item.as_ref().expect("weapon resolves");
    assert_eq!(item.local_id, local_id);
    assert_eq!(item.static_id, Some("SFBow_5".to_string()));
    assert_eq!(item.r#type, Some("weapon".to_string()));
    assert_eq!(item.durability, Some(80.5));
    assert_eq!(item.remaining_bullets, Some(12));
    assert_eq!(item.passive_skill_list, Some(vec!["Rare".to_string()]));
    assert!(item.character_id.is_none());
    assert!(item.gender.is_none());
}

#[test]
fn read_item_container_resolves_an_armor_dynamic_item() {
    let container_id = uuid::Uuid::nil();
    let local_id = uuid::Uuid::parse_str("bbbbbbbb-0000-0000-0000-000000000000").unwrap();
    let slot = item_container_slot(0, 1, "HeadEquip041", local_id);
    let armor = dynamic_item_entry(
        local_id,
        "HeadEquip041",
        crate::ue::games::palworld::PalDynamicItemType::Armor {
            leading_bytes: [0; 4],
            durability: 42.0,
            trailing_bytes: [0; 4],
        },
    );
    let save = save_with_item_container(container_id, 10, vec![slot], vec![armor]);
    let mut caches = WorldCaches::default();
    let data = game_data();

    let dto = read_item_container(
        &save,
        &mut caches,
        &data,
        container_id,
        "PlayerEquipArmorContainer",
        None,
    )
    .unwrap();

    let item = dto.slots[0].dynamic_item.as_ref().expect("armor resolves");
    assert_eq!(item.r#type, Some("armor".to_string()));
    assert_eq!(item.durability, Some(42.0));
    assert!(item.remaining_bullets.is_none());
    assert!(item.passive_skill_list.is_none());
}

#[test]
fn read_item_container_resolves_an_unknown_dynamic_item() {
    let container_id = uuid::Uuid::nil();
    let local_id = uuid::Uuid::parse_str("cccccccc-0000-0000-0000-000000000000").unwrap();
    let slot = item_container_slot(0, 1, "Weird", local_id);
    let unknown = dynamic_item_entry(
        local_id,
        "Weird",
        crate::ue::games::palworld::PalDynamicItemType::Unknown {
            trailer: vec![1, 2, 3],
        },
    );
    let save = save_with_item_container(container_id, 10, vec![slot], vec![unknown]);
    let mut caches = WorldCaches::default();
    let data = game_data();

    let dto = read_item_container(
        &save,
        &mut caches,
        &data,
        container_id,
        "CommonContainer",
        None,
    )
    .unwrap();

    let item = dto.slots[0]
        .dynamic_item
        .as_ref()
        .expect("unknown item still resolves");
    assert_eq!(item.r#type, Some("unknown".to_string()));
    assert_eq!(item.static_id, Some("Weird".to_string()));
    assert!(item.durability.is_none());
}

#[test]
fn read_item_container_resolves_an_egg_dynamic_item_with_embedded_save_parameter() {
    let container_id = uuid::Uuid::nil();
    let local_id = uuid::Uuid::parse_str("eeeeeeee-0000-0000-0000-000000000000").unwrap();
    let slot = item_container_slot(0, 1, "EggSheepBall", local_id);

    let mut save_parameter = Properties::default();
    save_parameter.insert("Gender", props::enum_property("EPalGenderType::Male"));
    save_parameter.insert("Talent_HP", props::byte_property(70));
    save_parameter.insert("Talent_Shot", props::byte_property(60));
    save_parameter.insert("Talent_Defense", props::byte_property(50));
    save_parameter.insert(
        "EquipWaza",
        props::enum_array_property(vec!["EPalWazaID::Move_Fire".to_string()]),
    );
    let mut object = Properties::default();
    object.insert("SaveParameter", struct_property(save_parameter));

    let egg = dynamic_item_entry(
        local_id,
        "EggSheepBall",
        crate::ue::games::palworld::PalDynamicItemType::Egg {
            leading_bytes: [0; 4],
            character_id: "SheepBall".to_string(),
            object,
            trailing_bytes: [0; 28],
        },
    );
    let save = save_with_item_container(container_id, 10, vec![slot], vec![egg]);
    let mut caches = WorldCaches::default();
    let data = game_data();

    let dto = read_item_container(
        &save,
        &mut caches,
        &data,
        container_id,
        "CommonContainer",
        None,
    )
    .unwrap();

    let item = dto.slots[0].dynamic_item.as_ref().expect("egg resolves");
    assert_eq!(item.r#type, Some("egg".to_string()));
    assert_eq!(item.character_id, Some("SheepBall".to_string()));
    assert_eq!(item.character_key, Some("sheepball".to_string()));
    assert_eq!(item.gender, Some(crate::dto::pal::PalGender::Male));
    assert_eq!(item.talent_hp, Some(70));
    assert_eq!(item.talent_shot, Some(60));
    assert_eq!(item.talent_defense, Some(50));
    assert_eq!(
        item.active_skills,
        Some(vec!["EPalWazaID::Move_Fire".to_string()])
    );
    assert!(item.durability.is_none());
    assert!(item.remaining_bullets.is_none());
}

#[test]
fn read_item_container_egg_without_save_parameter_leaves_stats_none() {
    let container_id = uuid::Uuid::nil();
    let local_id = uuid::Uuid::parse_str("fffffffa-0000-0000-0000-000000000000").unwrap();
    let slot = item_container_slot(0, 1, "EggSheepBall", local_id);
    let egg = dynamic_item_entry(
        local_id,
        "EggSheepBall",
        crate::ue::games::palworld::PalDynamicItemType::Egg {
            leading_bytes: [0; 4],
            character_id: "SheepBall".to_string(),
            object: Properties::default(),
            trailing_bytes: [0; 28],
        },
    );
    let save = save_with_item_container(container_id, 10, vec![slot], vec![egg]);
    let mut caches = WorldCaches::default();
    let data = game_data();

    let dto = read_item_container(
        &save,
        &mut caches,
        &data,
        container_id,
        "CommonContainer",
        None,
    )
    .unwrap();

    let item = dto.slots[0].dynamic_item.as_ref().unwrap();
    assert_eq!(item.character_id, Some("SheepBall".to_string()));
    assert!(item.gender.is_none());
    assert!(item.talent_hp.is_none());
    assert!(item.active_skills.is_none());
}
