use super::*;
use crate::domain::containers::items::{
    container_slots_mut, raw_container_slot, raw_item_slot_index_and_static_id,
};
use crate::ue::PropertyKey;

#[test]
fn apply_item_container_dto_adds_a_new_dynamic_item_and_invalidates_the_cache() {
    let container_id = uuid::Uuid::parse_str("11111111-0000-0000-0000-000000000000").unwrap();
    let mut session = session_with_item_container(container_id, 10, vec![], vec![]);
    // Warm the cache with the pre-edit state, so the assertions prove the stale index is discarded.
    session.caches.dynamic_item_index = Some(world::build_dynamic_item_index(&session.level));
    assert!(session
        .caches
        .dynamic_item_index
        .as_ref()
        .unwrap()
        .is_empty());

    let local_id = uuid::Uuid::parse_str("22222222-0000-0000-0000-000000000000").unwrap();
    let dto = ItemContainerDto {
        id: container_id,
        r#type: "CommonContainer".to_string(),
        slots: vec![slot_dto(
            0,
            1,
            "SFBow_5",
            Some(weapon_dynamic_item_dto(local_id)),
        )],
        key: None,
        slot_num: 0,
    };
    apply_item_container_dto(&mut session, container_id, &dto, None).unwrap();

    assert!(
        session.caches.dynamic_item_index.is_none(),
        "a structural add must invalidate the cache"
    );
    let rebuilt = world::build_dynamic_item_index(&session.level);
    assert_eq!(
        rebuilt.get(&local_id),
        Some(&0),
        "the new dynamic item must actually be resolvable at its real position"
    );
    let values = world::dynamic_item_values(&session.level).unwrap();
    assert_eq!(values.len(), 1);
}

#[test]
fn apply_item_container_dto_removes_a_dynamic_item_and_invalidates_the_cache() {
    let container_id = uuid::Uuid::nil();
    let local_id = uuid::Uuid::parse_str("33333333-0000-0000-0000-000000000000").unwrap();
    let slot = item_container_slot(0, 1, "SFBow_5", local_id);
    let weapon = dynamic_item_entry(
        local_id,
        "SFBow_5",
        crate::ue::games::palworld::PalDynamicItemType::Weapon {
            leading_bytes: [0; 4],
            durability: 80.0,
            remaining_bullets: 12,
            passive_skill_list: vec![],
            unknown_str: None,
            trailing_bytes: [0; 4],
        },
    );
    let mut session = session_with_item_container(container_id, 10, vec![slot], vec![weapon]);
    session.caches.dynamic_item_index = Some(world::build_dynamic_item_index(&session.level));
    assert_eq!(
        session
            .caches
            .dynamic_item_index
            .as_ref()
            .unwrap()
            .get(&local_id),
        Some(&0)
    );

    let dto = ItemContainerDto {
        id: container_id,
        r#type: "CommonContainer".to_string(),
        slots: vec![slot_dto(0, 1, "SFBow_5", None)],
        key: None,
        slot_num: 0,
    };
    apply_item_container_dto(&mut session, container_id, &dto, None).unwrap();

    assert!(
        session.caches.dynamic_item_index.is_none(),
        "a structural removal must invalidate the cache"
    );
    let rebuilt = world::build_dynamic_item_index(&session.level);
    assert!(
        !rebuilt.contains_key(&local_id),
        "the removed dynamic item must actually be gone, not merely absent from a stale cache"
    );
    assert!(world::dynamic_item_values(&session.level)
        .unwrap()
        .is_empty());
}

#[test]
fn plain_items_replace_dynamic_slots_without_leaving_dangling_ids() {
    use crate::ue::games::palworld::PalDynamicItemType;

    let container_id = uuid::Uuid::nil();
    let weapon_id = uuid::Uuid::from_u128(1);
    let egg_id = uuid::Uuid::from_u128(2);
    let other_slot = item_container_slot(2, 7, "Stone", props::EMPTY_UUID);
    let slots = vec![
        item_container_slot(0, 1, "SFBow_5", weapon_id),
        item_container_slot(1, 1, "EggSheepBall", egg_id),
        other_slot.clone(),
    ];
    let records = vec![
        dynamic_item_entry(
            weapon_id,
            "SFBow_5",
            PalDynamicItemType::Weapon {
                leading_bytes: [0; 4],
                durability: 80.0,
                remaining_bullets: 12,
                passive_skill_list: vec![],
                unknown_str: None,
                trailing_bytes: [0; 4],
            },
        ),
        dynamic_item_entry(
            egg_id,
            "EggSheepBall",
            PalDynamicItemType::Egg {
                leading_bytes: [0; 4],
                character_id: "SheepBall".to_string(),
                object: Properties::default(),
                trailing_bytes: [0; 28],
            },
        ),
    ];
    let mut session = session_with_item_container(container_id, 10, slots, records);
    for slot in &mut container_slots_mut(&mut session.level, 0).unwrap()[..2] {
        let StructValue::Struct(props) = slot else {
            panic!("expected slot properties");
        };
        let Some(Property::Struct(StructValue::Game(crate::ue::PalStruct::ItemContainerSlots(
            raw,
        )))) = props.0.get_mut(&PropertyKey::from("RawData"))
        else {
            panic!("expected raw slot data");
        };
        raw.item.dynamic_id.created_world_id = props::uuid_to_guid(uuid::Uuid::from_u128(3));
    }
    let data = game_data();
    let mut dto = read_common_container(&mut session, &data, container_id);
    dto.slots = vec![slot_dto(0, 12, "Wood", None), slot_dto(1, 4, "Fiber", None)];

    apply_item_container_dto(&mut session, container_id, &dto, None).unwrap();

    let reread = read_common_container(&mut session, &data, container_id);
    assert_eq!(reread.slots.len(), 3);
    for expected in &dto.slots {
        let slot = reread
            .slots
            .iter()
            .find(|slot| slot.slot_index == expected.slot_index)
            .unwrap();
        assert_eq!(slot.static_id, expected.static_id);
        assert_eq!(slot.count, expected.count);
        assert_eq!(slot.local_id, Some(props::EMPTY_UUID));
        assert!(slot.dynamic_item.is_none());
    }
    assert!(world::dynamic_item_values(&session.level).unwrap().is_empty());

    let raw_slots = container_slots_mut(&mut session.level, 0).unwrap();
    for slot_index in [0, 1] {
        let raw = raw_slots
            .iter()
            .find_map(|slot| raw_container_slot(slot, slot_index))
            .unwrap();
        assert_eq!(raw.item.dynamic_id.created_world_id, crate::ue::FGuid::nil());
        assert_eq!(
            raw.item.dynamic_id.local_id_in_created_world,
            crate::ue::FGuid::nil()
        );
    }
    assert_eq!(raw_slots[2], other_slot);
}

#[test]
fn apply_item_container_dtos_removes_many_dynamic_items_without_a_rebuild_per_removal() {
    const N: usize = 4000;
    let mut containers = Vec::with_capacity(N);
    let mut dynamic_items = Vec::with_capacity(N);
    let mut batch = Vec::with_capacity(N);
    for i in 0..N {
        let container_id =
            uuid::Uuid::from_u128(0x1000_0000_0000_0000_0000_0000_0000_0000 + i as u128);
        let local_id = uuid::Uuid::from_u128(0x2000_0000_0000_0000_0000_0000_0000_0000 + i as u128);
        let slot = item_container_slot(0, 1, "SFBow_5", local_id);
        let weapon = dynamic_item_entry(
            local_id,
            "SFBow_5",
            crate::ue::games::palworld::PalDynamicItemType::Weapon {
                leading_bytes: [0; 4],
                durability: 80.0,
                remaining_bullets: 12,
                passive_skill_list: vec![],
                unknown_str: None,
                trailing_bytes: [0; 4],
            },
        );
        containers.push((container_id, 1, vec![slot]));
        dynamic_items.push(weapon);
        batch.push((
            container_id,
            ItemContainerDto {
                id: container_id,
                r#type: "CommonContainer".to_string(),
                slots: vec![slot_dto(0, 1, "SFBow_5", None)],
                key: None,
                slot_num: 0,
            },
        ));
    }
    let save = save_with_item_containers(containers, dynamic_items);
    let mut session = SaveSession::new_for_tests(SaveKind::InMemory, save);

    let start = std::time::Instant::now();
    apply_item_container_dtos(&mut session, &batch).unwrap();
    let elapsed = start.elapsed();

    assert!(world::dynamic_item_values(&session.level)
        .unwrap()
        .is_empty());
    assert!(
        elapsed < std::time::Duration::from_millis(1500),
        "removing {N} dynamic items across a batch of {N} containers took {elapsed:?}; \
         a per-removal index rebuild makes this cost O(N^2)"
    );
}

/// Each `AdditionalInventory_*` slot in an essential container grows its
/// paired common container by 3 slots over the base 42, capped at 4.
#[test]
fn apply_item_container_dto_essential_resizes_the_paired_common_container() {
    let common_id = uuid::Uuid::parse_str("44444444-0000-0000-0000-000000000000").unwrap();
    let essential_id = uuid::Uuid::parse_str("55555555-0000-0000-0000-000000000000").unwrap();

    let mut key_common = Properties::default();
    key_common.insert("ID", guid_property(common_id));
    let mut value_common = Properties::default();
    value_common.insert("SlotNum", props::int_property(42));
    value_common.insert("Slots", Property::Array(ValueVec::Struct(vec![])));

    let mut key_essential = Properties::default();
    key_essential.insert("ID", guid_property(essential_id));
    let mut value_essential = Properties::default();
    value_essential.insert("SlotNum", props::int_property(5));
    value_essential.insert("Slots", Property::Array(ValueVec::Struct(vec![])));

    let mut world_save_data = Properties::default();
    world_save_data.insert(
        "ItemContainerSaveData",
        Property::Map(vec![
            crate::ue::MapEntry {
                key: struct_property(key_common),
                value: struct_property(value_common),
            },
            crate::ue::MapEntry {
                key: struct_property(key_essential),
                value: struct_property(value_essential),
            },
        ]),
    );
    world_save_data.insert(
        "DynamicItemSaveData",
        Property::Array(ValueVec::Struct(vec![])),
    );
    let mut root_properties = Properties::default();
    root_properties.insert("worldSaveData", struct_property(world_save_data));
    let mut session = SaveSession::new_for_tests(SaveKind::InMemory, minimal_save(root_properties));

    let dto = ItemContainerDto {
        id: essential_id,
        r#type: "EssentialContainer".to_string(),
        slots: vec![
            slot_dto(0, 1, "AdditionalInventory_1", None),
            slot_dto(1, 1, "AdditionalInventory_2", None),
        ],
        key: None,
        slot_num: 5,
    };
    apply_item_container_dto(&mut session, essential_id, &dto, Some(common_id)).unwrap();

    let entries = world::item_container_map(&session.level).unwrap();
    let common_entry = entries
        .iter()
        .find(|entry| {
            props::struct_props(&entry.key)
                .and_then(|key| props::get(key, &["ID"]))
                .and_then(props::as_uuid)
                == Some(common_id)
        })
        .unwrap();
    let common_value = props::struct_props(&common_entry.value).unwrap();
    let slot_num = props::get(common_value, &["SlotNum"])
        .and_then(props::as_i32)
        .unwrap();
    assert_eq!(slot_num, 42 + 2 * 3, "42 + min(2,4)*3 = 48");
}

#[test]
fn apply_item_container_dto_essential_resize_truncates_excess_common_slots() {
    let common_id = uuid::Uuid::parse_str("66666666-0000-0000-0000-000000000000").unwrap();
    let essential_id = uuid::Uuid::parse_str("77777777-0000-0000-0000-000000000000").unwrap();

    let common_slots: Vec<StructValue> = (0..45)
        .map(|index| item_container_slot(index, 1, "Wood", props::EMPTY_UUID))
        .collect();
    let mut key_common = Properties::default();
    key_common.insert("ID", guid_property(common_id));
    let mut value_common = Properties::default();
    value_common.insert("SlotNum", props::int_property(45));
    value_common.insert("Slots", Property::Array(ValueVec::Struct(common_slots)));

    let mut key_essential = Properties::default();
    key_essential.insert("ID", guid_property(essential_id));
    let mut value_essential = Properties::default();
    value_essential.insert("SlotNum", props::int_property(0));
    value_essential.insert("Slots", Property::Array(ValueVec::Struct(vec![])));

    let mut world_save_data = Properties::default();
    world_save_data.insert(
        "ItemContainerSaveData",
        Property::Map(vec![
            crate::ue::MapEntry {
                key: struct_property(key_common),
                value: struct_property(value_common),
            },
            crate::ue::MapEntry {
                key: struct_property(key_essential),
                value: struct_property(value_essential),
            },
        ]),
    );
    world_save_data.insert(
        "DynamicItemSaveData",
        Property::Array(ValueVec::Struct(vec![])),
    );
    let mut root_properties = Properties::default();
    root_properties.insert("worldSaveData", struct_property(world_save_data));
    let mut session = SaveSession::new_for_tests(SaveKind::InMemory, minimal_save(root_properties));

    // No AdditionalInventory_ slots at all -> target size 42, below the
    // 45 the common container currently has.
    let dto = ItemContainerDto {
        id: essential_id,
        r#type: "EssentialContainer".to_string(),
        slots: vec![],
        key: None,
        slot_num: 0,
    };
    apply_item_container_dto(&mut session, essential_id, &dto, Some(common_id)).unwrap();

    let entries = world::item_container_map(&session.level).unwrap();
    let common_entry = entries
        .iter()
        .find(|entry| {
            props::struct_props(&entry.key)
                .and_then(|key| props::get(key, &["ID"]))
                .and_then(props::as_uuid)
                == Some(common_id)
        })
        .unwrap();
    let common_value = props::struct_props(&common_entry.value).unwrap();
    let remaining_slots = props::get(common_value, &["Slots"])
        .and_then(props::struct_values)
        .unwrap();
    assert_eq!(remaining_slots.len(), 42);
}

#[test]
fn apply_item_container_dto_essential_resize_retains_by_slot_index_not_position() {
    let common_id = uuid::Uuid::parse_str("88888888-0000-0000-0000-000000000000").unwrap();
    let essential_id = uuid::Uuid::parse_str("99999999-0000-0000-0000-000000000000").unwrap();

    let common_slots: Vec<StructValue> = (0..45)
        .map(|position| {
            let slot_index = 44 - position;
            item_container_slot(slot_index, 1, "Wood", props::EMPTY_UUID)
        })
        .collect();
    let mut key_common = Properties::default();
    key_common.insert("ID", guid_property(common_id));
    let mut value_common = Properties::default();
    value_common.insert("SlotNum", props::int_property(45));
    value_common.insert("Slots", Property::Array(ValueVec::Struct(common_slots)));

    let mut key_essential = Properties::default();
    key_essential.insert("ID", guid_property(essential_id));
    let mut value_essential = Properties::default();
    value_essential.insert("SlotNum", props::int_property(0));
    value_essential.insert("Slots", Property::Array(ValueVec::Struct(vec![])));

    let mut world_save_data = Properties::default();
    world_save_data.insert(
        "ItemContainerSaveData",
        Property::Map(vec![
            crate::ue::MapEntry {
                key: struct_property(key_common),
                value: struct_property(value_common),
            },
            crate::ue::MapEntry {
                key: struct_property(key_essential),
                value: struct_property(value_essential),
            },
        ]),
    );
    world_save_data.insert(
        "DynamicItemSaveData",
        Property::Array(ValueVec::Struct(vec![])),
    );
    let mut root_properties = Properties::default();
    root_properties.insert("worldSaveData", struct_property(world_save_data));
    let mut session = SaveSession::new_for_tests(SaveKind::InMemory, minimal_save(root_properties));

    let dto = ItemContainerDto {
        id: essential_id,
        r#type: "EssentialContainer".to_string(),
        slots: vec![],
        key: None,
        slot_num: 0,
    };
    apply_item_container_dto(&mut session, essential_id, &dto, Some(common_id)).unwrap();

    let entries = world::item_container_map(&session.level).unwrap();
    let common_entry = entries
        .iter()
        .find(|entry| {
            props::struct_props(&entry.key)
                .and_then(|key| props::get(key, &["ID"]))
                .and_then(props::as_uuid)
                == Some(common_id)
        })
        .unwrap();
    let common_value = props::struct_props(&common_entry.value).unwrap();
    let remaining_slots = props::get(common_value, &["Slots"])
        .and_then(props::struct_values)
        .unwrap();

    let mut remaining_indices: Vec<i32> = remaining_slots
        .iter()
        .filter_map(raw_item_slot_index_and_static_id)
        .map(|(slot_index, _)| slot_index)
        .collect();
    remaining_indices.sort_unstable();

    assert_eq!(remaining_indices, (0..42).collect::<Vec<i32>>());
}

#[test]
fn apply_item_container_dto_removes_a_slot_whose_static_id_is_none() {
    let container_id = uuid::Uuid::nil();
    let slot = item_container_slot(0, 1, "Wood", props::EMPTY_UUID);
    let mut session = session_with_item_container(container_id, 10, vec![slot], vec![]);
    let dto = ItemContainerDto {
        id: container_id,
        r#type: "CommonContainer".to_string(),
        slots: vec![slot_dto(0, 0, "None", None)],
        key: None,
        slot_num: 10,
    };
    apply_item_container_dto(&mut session, container_id, &dto, None).unwrap();

    let entries = world::item_container_map(&session.level).unwrap();
    let value_props = props::struct_props(&entries[0].value).unwrap();
    let slots = props::get(value_props, &["Slots"])
        .and_then(props::struct_values)
        .unwrap();
    assert!(slots.is_empty());
}

#[test]
fn apply_item_container_dto_unknown_container_id_is_a_no_op() {
    let mut session = session_with_item_container(uuid::Uuid::nil(), 5, vec![], vec![]);
    let unknown = uuid::Uuid::parse_str("88888888-0000-0000-0000-000000000000").unwrap();
    let dto = ItemContainerDto {
        id: unknown,
        r#type: "CommonContainer".to_string(),
        slots: vec![slot_dto(0, 1, "Wood", None)],
        key: None,
        slot_num: 5,
    };
    apply_item_container_dto(&mut session, unknown, &dto, None).unwrap();
    let entries = world::item_container_map(&session.level).unwrap();
    let value_props = props::struct_props(&entries[0].value).unwrap();
    assert!(props::get(value_props, &["Slots"])
        .and_then(props::struct_values)
        .unwrap()
        .is_empty());
}

#[test]
fn apply_item_container_dto_new_egg_modified_rebuilds_embedded_save_parameter() {
    let container_id = uuid::Uuid::nil();
    let mut session = session_with_item_container(container_id, 10, vec![], vec![]);
    let egg_dto = DynamicItemDto {
        local_id: props::EMPTY_UUID, // unset -> a fresh uuid is minted
        modified: true,
        character_id: Some("SheepBall".to_string()),
        character_key: None,
        durability: None,
        passive_skill_list: None,
        remaining_bullets: None,
        r#type: Some("egg".to_string()),
        static_id: None,
        gender: Some(PalGender::Male),
        active_skills: Some(vec!["EPalWazaID::Move_Fire".to_string()]),
        learned_skills: Some(vec!["EPalWazaID::Move_Water".to_string()]),
        passive_skills: Some(vec!["Rare".to_string()]),
        talent_hp: Some(70),
        talent_shot: Some(60),
        talent_defense: Some(50),
    };
    let dto = ItemContainerDto {
        id: container_id,
        r#type: "CommonContainer".to_string(),
        slots: vec![slot_dto(0, 1, "EggSheepBall", Some(egg_dto))],
        key: None,
        slot_num: 10,
    };
    apply_item_container_dto(&mut session, container_id, &dto, None).unwrap();

    let reread = read_common_container(&mut session, &game_data(), container_id);
    let item = reread.slots[0].dynamic_item.as_ref().expect("egg resolves");
    assert_ne!(item.local_id, props::EMPTY_UUID);
    assert_eq!(item.r#type, Some("egg".to_string()));
    assert_eq!(item.character_id, Some("SheepBall".to_string()));
    assert_eq!(item.gender, Some(PalGender::Male));
    assert_eq!(item.talent_hp, Some(70));
    assert_eq!(item.talent_shot, Some(60));
    assert_eq!(item.talent_defense, Some(50));
    assert_eq!(
        item.active_skills,
        Some(vec!["EPalWazaID::Move_Fire".to_string()])
    );
    assert_eq!(
        item.learned_skills,
        Some(vec!["EPalWazaID::Move_Water".to_string()])
    );
    assert_eq!(item.passive_skills, Some(vec!["Rare".to_string()]));
}

#[test]
fn apply_item_container_dto_existing_egg_unmodified_preserves_embedded_save_parameter() {
    let container_id = uuid::Uuid::nil();
    let local_id = uuid::Uuid::parse_str("aaaaaaab-0000-0000-0000-000000000000").unwrap();
    let slot = item_container_slot(0, 1, "EggSheepBall", local_id);

    let mut save_parameter = Properties::default();
    save_parameter.insert("Gender", props::enum_property("EPalGenderType::Female"));
    save_parameter.insert("Talent_HP", props::byte_property(30));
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
    let mut session = session_with_item_container(container_id, 10, vec![slot], vec![egg]);

    let egg_dto = DynamicItemDto {
        local_id,
        modified: false,
        character_id: Some("SheepBall".to_string()),
        character_key: None,
        durability: None,
        passive_skill_list: None,
        remaining_bullets: None,
        r#type: Some("egg".to_string()),
        static_id: None,
        gender: Some(PalGender::Male),
        active_skills: None,
        learned_skills: None,
        passive_skills: None,
        talent_hp: Some(99),
        talent_shot: None,
        talent_defense: None,
    };
    let dto = ItemContainerDto {
        id: container_id,
        r#type: "CommonContainer".to_string(),
        slots: vec![slot_dto(0, 1, "EggSheepBall", Some(egg_dto))],
        key: None,
        slot_num: 10,
    };
    apply_item_container_dto(&mut session, container_id, &dto, None).unwrap();

    let mut caches = WorldCaches::default();
    let data = game_data();
    let reread = read_item_container(
        &session.level,
        &mut caches,
        &data,
        container_id,
        "CommonContainer",
        None,
    )
    .unwrap();
    let item = reread.slots[0].dynamic_item.as_ref().unwrap();
    assert_eq!(
        item.gender,
        Some(crate::dto::pal::PalGender::Female),
        "unmodified egg must keep its ORIGINAL embedded gender, not the DTO's"
    );
    assert_eq!(item.talent_hp, Some(30));
}

#[test]
fn apply_base_dto_accepts_the_owned_container_and_rejects_the_foreign_one() {
    let base_id = uuid::Uuid::parse_str("bbbbbbbb-0000-0000-0000-000000000000").unwrap();
    let owned_container_id = uuid::Uuid::parse_str("dddddddd-0000-0000-0000-000000000000").unwrap();
    let foreign_container_id =
        uuid::Uuid::parse_str("cccccccc-0000-0000-0000-000000000000").unwrap();
    let mut session = session_with_base_owning_one_of_two_containers(
        base_id,
        owned_container_id,
        foreign_container_id,
    );

    let mut storage_containers = crate::dto::ordered_map::OrderedMap::new();
    storage_containers.insert(
        owned_container_id,
        ItemContainerDto {
            id: owned_container_id,
            r#type: "BaseContainer".to_string(),
            slots: vec![slot_dto(0, 5, "Wood", None)],
            key: None,
            slot_num: 5,
        },
    );
    storage_containers.insert(
        foreign_container_id,
        ItemContainerDto {
            id: foreign_container_id,
            r#type: "BaseContainer".to_string(),
            slots: vec![slot_dto(0, 1, "Wood", None)],
            key: None,
            slot_num: 5,
        },
    );
    let base_dto = BaseDto {
        pals: crate::dto::ordered_map::OrderedMap::new(),
        container_id: None,
        slot_count: None,
        storage_containers,
        pal_container: None,
        id: base_id,
        name: None,
        location: None,
        area_range: None,
    };
    apply_base_dto(&mut session, base_id, &base_dto).unwrap();

    let entries = world::item_container_map(&session.level).unwrap();
    let owned_slots = entries
        .iter()
        .find(|entry| {
            props::struct_props(&entry.key)
                .and_then(|key| props::get(key, &["ID"]))
                .and_then(props::as_uuid)
                == Some(owned_container_id)
        })
        .and_then(|entry| props::struct_props(&entry.value))
        .and_then(|value_props| props::get(value_props, &["Slots"]))
        .and_then(props::struct_values)
        .unwrap();
    assert_eq!(
        owned_slots.len(),
        1,
        "the container this base genuinely owns must actually be mutated"
    );
    let raw = raw_container_slot(&owned_slots[0], 0).expect("real slot written");
    assert_eq!(raw.count, 5, "the real edit's content must have landed");
    assert_eq!(raw.item.static_id, "Wood");

    let foreign_slots = entries
        .iter()
        .find(|entry| {
            props::struct_props(&entry.key)
                .and_then(|key| props::get(key, &["ID"]))
                .and_then(props::as_uuid)
                == Some(foreign_container_id)
        })
        .and_then(|entry| props::struct_props(&entry.value))
        .and_then(|value_props| props::get(value_props, &["Slots"]))
        .and_then(props::struct_values)
        .unwrap();
    assert!(
        foreign_slots.is_empty(),
        "a container id outside this base's real storage set must never be mutated, \
         even when a genuinely-owned container is edited in the SAME call"
    );
}
