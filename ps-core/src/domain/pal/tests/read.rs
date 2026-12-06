use super::*;

#[test]
fn update_dps_pals_applies_the_dto_onto_the_matching_slot() {
    let data = game_data();
    let owner_id = uuid::Uuid::parse_str("11111111-0000-0000-0000-000000000000").unwrap();
    let instance_id = uuid::Uuid::parse_str("22222222-0000-0000-0000-000000000000").unwrap();
    let mut session = session_with_one_dps_slot(owner_id, "SheepBall", instance_id);

    let mut source = read_save_parameter_dto(
        &{
            let mut props = Properties::default();
            props.insert("CharacterID", props::name_property("SheepBall"));
            props
        },
        instance_id,
        true,
        &data,
    );
    source.owner_uid = Some(owner_id);
    source.nickname = Some("DPS Edited".to_string());
    source.level = 40;
    let mut modified: OrderedMap<i32, PalDto> = OrderedMap::new();
    modified.insert(0, source);

    let captured = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let sink = captured.clone();
    let progress: crate::progress::ProgressSink =
        std::sync::Arc::new(move |message: &str| sink.lock().unwrap().push(message.into()));
    update_dps_pals(&mut session, &data, &modified, &progress).unwrap();

    let messages = captured.lock().unwrap();
    assert!(messages[0].starts_with("Updating DPS pal "));
    assert_eq!(
        messages.last().map(String::as_str),
        Some("Saving changes to file")
    );

    let dps_save = session.loaded_players[&owner_id].dps.as_ref().unwrap();
    let slots = props::struct_values(
        dps_save
            .root
            .properties
            .0
            .get(&PropertyKey::from("SaveParameterArray"))
            .unwrap(),
    )
    .unwrap();
    let updated = pal_dto_from_dps_slot(&slots[0], &data).expect("slot still readable");
    assert_eq!(updated.nickname.as_deref(), Some("DPS Edited"));
    assert_eq!(updated.level, 40);
    assert_eq!(updated.character_id, "SheepBall");
}

#[test]
fn update_dps_pals_skips_an_unresolvable_owner_without_panicking() {
    let data = game_data();
    let owner_id = uuid::Uuid::parse_str("33333333-0000-0000-0000-000000000000").unwrap();
    let instance_id = uuid::Uuid::parse_str("44444444-0000-0000-0000-000000000000").unwrap();
    let mut session = session_with_one_dps_slot(owner_id, "SheepBall", instance_id);

    let mut source = read_save_parameter_dto(
        &{
            let mut props = Properties::default();
            props.insert("CharacterID", props::name_property("SheepBall"));
            props
        },
        instance_id,
        true,
        &data,
    );
    source.owner_uid = None; // never resolves to a loaded player
    let mut modified: OrderedMap<i32, PalDto> = OrderedMap::new();
    modified.insert(0, source);

    update_dps_pals(
        &mut session,
        &data,
        &modified,
        &crate::progress::null_progress(),
    )
    .unwrap();
}

#[test]
fn known_pal_keys_loads_the_real_pals_json_key_set() {
    let data = game_data();
    let keys = known_pal_keys(&data);
    // pals.json spells it "Sheepball", not "SheepBall".
    assert!(
        keys.contains("Sheepball"),
        "pals.json must have a Sheepball entry"
    );
}

#[test]
fn read_save_parameter_dto_reads_a_well_formed_pal() {
    let data = game_data();
    let mut save_parameter = Properties::default();
    save_parameter.insert("CharacterID", Property::Name("SheepBall".to_string()));
    save_parameter.insert("Level", Property::Byte(Byte::Byte(12)));
    save_parameter.insert("NickName", Property::Str("Wooly".to_string()));
    let instance_id = uuid::Uuid::parse_str("11111111-2222-3333-4444-555555555555").unwrap();

    let dto = read_save_parameter_dto(&save_parameter, instance_id, false, &data);

    assert_eq!(dto.character_id, "SheepBall");
    assert_eq!(dto.character_key, "sheepball");
    assert_eq!(dto.level, 12);
    assert_eq!(dto.nickname.as_deref(), Some("Wooly"));
    assert_eq!(dto.is_boss, Some(false));
    assert_eq!(dto.gender, PalGender::Female); // default when Gender absent
}

#[test]
fn read_save_parameter_dto_boss_prefixed_character_id_is_boss_unless_lucky() {
    let data = game_data();
    let mut save_parameter = Properties::default();
    save_parameter.insert("CharacterID", Property::Name("BOSS_SheepBall".to_string()));
    let instance_id = uuid::Uuid::nil();

    let boss_dto = read_save_parameter_dto(&save_parameter, instance_id, false, &data);
    assert_eq!(boss_dto.is_boss, Some(true));

    save_parameter.insert("IsRarePal", Property::Bool(true));
    let lucky_dto = read_save_parameter_dto(&save_parameter, instance_id, false, &data);
    assert_eq!(
        lucky_dto.is_boss,
        Some(false),
        "is_boss is false when is_lucky is true"
    );
    assert_eq!(lucky_dto.is_lucky, Some(true));
}

#[test]
fn read_save_parameter_dto_reads_awakened_and_imported_flags() {
    let data = game_data();
    let mut save_parameter = Properties::default();
    save_parameter.insert("CharacterID", Property::Name("SheepBall".to_string()));
    save_parameter.insert("bIsAwakening", Property::Bool(true));
    save_parameter.insert("bImportedCharacter", Property::Bool(true));

    let dto = read_save_parameter_dto(&save_parameter, uuid::Uuid::nil(), false, &data);

    assert_eq!(dto.is_awakened, Some(true));
    assert_eq!(dto.is_imported, Some(true));
}

#[test]
fn read_save_parameter_dto_absent_flags_read_as_some_false() {
    let data = game_data();
    let mut save_parameter = Properties::default();
    save_parameter.insert("CharacterID", Property::Name("SheepBall".to_string()));

    let dto = read_save_parameter_dto(&save_parameter, uuid::Uuid::nil(), false, &data);

    assert_eq!(dto.is_awakened, Some(false));
    assert_eq!(dto.is_imported, Some(false));
}

#[test]
fn save_parameter_schemas_registers_both_new_bool_flags() {
    let names: Vec<String> = save_parameter_schemas()
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert!(names.contains(&"bIsAwakening".to_string()));
    assert!(names.contains(&"bImportedCharacter".to_string()));
}

#[test]
fn read_save_parameter_dto_is_sick_ignores_hunger_and_sanity_markers() {
    let data = game_data();
    let instance_id = uuid::Uuid::nil();

    let mut only_hunger_and_sanity = Properties::default();
    only_hunger_and_sanity.insert("HungerType", Property::Bool(true));
    only_hunger_and_sanity.insert("SanityValue", Property::Float(crate::ue::Float(50.0)));
    let dto = read_save_parameter_dto(&only_hunger_and_sanity, instance_id, false, &data);
    assert!(
        !dto.is_sick,
        "HungerType/SanityValue alone must not mark a pal sick"
    );

    let mut with_real_marker = Properties::default();
    with_real_marker.insert("WorkerSick", Property::Bool(true));
    let sick_dto = read_save_parameter_dto(&with_real_marker, instance_id, false, &data);
    assert!(sick_dto.is_sick);
}

#[test]
fn read_save_parameter_dto_is_sick_always_false_for_dps_pals() {
    let data = game_data();
    let mut save_parameter = Properties::default();
    save_parameter.insert("WorkerSick", Property::Bool(true));
    let instance_id = uuid::Uuid::nil();

    let dto = read_save_parameter_dto(&save_parameter, instance_id, true, &data);
    assert!(!dto.is_sick, "DPS pals are never marked sick");
}

#[test]
fn read_save_parameter_dto_filtered_nickname_only_populated_for_dps() {
    let data = game_data();
    let mut save_parameter = Properties::default();
    save_parameter.insert("FilteredNickName", Property::Str("Clean".to_string()));
    let instance_id = uuid::Uuid::nil();

    let level_dto = read_save_parameter_dto(&save_parameter, instance_id, false, &data);
    assert!(level_dto.filtered_nickname.is_none());

    let dps_dto = read_save_parameter_dto(&save_parameter, instance_id, true, &data);
    assert_eq!(dps_dto.filtered_nickname.as_deref(), Some("Clean"));
}

#[test]
fn read_save_parameter_dto_slot_id_prefers_uppercase_spelling() {
    let data = game_data();
    let mut id_properties = Properties::default();
    id_properties.insert("ID", guid_property("aaaaaaaa-0000-0000-0000-000000000001"));
    let mut slot_properties = Properties::default();
    slot_properties.insert(
        "ContainerId",
        Property::Struct(StructValue::Struct(id_properties)),
    );
    slot_properties.insert("SlotIndex", Property::Int(7));
    let mut save_parameter = Properties::default();
    save_parameter.insert(
        "SlotID",
        Property::Struct(StructValue::Struct(slot_properties)),
    );

    let dto = read_save_parameter_dto(&save_parameter, uuid::Uuid::nil(), false, &data);
    assert_eq!(dto.storage_slot, 7);
    assert_eq!(
        dto.storage_id.to_string(),
        "aaaaaaaa-0000-0000-0000-000000000001"
    );
}

#[test]
fn known_pal_keys_returns_empty_set_when_pals_json_is_absent_or_not_an_object() {
    let empty_dir = tempfile::tempdir().unwrap();
    let data_without_pals = GameData::load(empty_dir.path()).unwrap();
    assert!(known_pal_keys(&data_without_pals).is_empty());

    let wrong_shape_dir = tempfile::tempdir().unwrap();
    std::fs::write(wrong_shape_dir.path().join("pals.json"), "[1, 2, 3]").unwrap();
    let data_with_wrong_shape = GameData::load(wrong_shape_dir.path()).unwrap();
    assert!(known_pal_keys(&data_with_wrong_shape).is_empty());
}

#[test]
fn pal_dto_from_entry_resolves_group_id_only_when_non_nil() {
    let data = game_data();
    let mut save_parameter = Properties::default();
    save_parameter.insert("CharacterID", Property::Name("SheepBall".to_string()));

    let nil_group_entry = character_entry(
        "11111111-2222-3333-4444-555555555555",
        save_parameter.clone(),
        crate::ue::FGuid::nil(),
    );
    let dto = pal_dto_from_entry(&nil_group_entry, &data).unwrap();
    assert!(dto.group_id.is_none());

    let real_group_entry = character_entry(
        "11111111-2222-3333-4444-555555555555",
        save_parameter,
        fguid("99999999-1111-2222-3333-444444444444"),
    );
    let dto = pal_dto_from_entry(&real_group_entry, &data).unwrap();
    assert_eq!(
        dto.group_id.map(|id| id.to_string()),
        Some("99999999-1111-2222-3333-444444444444".to_string())
    );
}

#[test]
fn pal_dto_from_entry_returns_none_when_instance_id_is_unresolvable() {
    let data = game_data();
    let entry = MapEntry {
        key: Property::Bool(true), // not a struct with an InstanceId field
        value: Property::Bool(true),
    };
    assert!(pal_dto_from_entry(&entry, &data).is_none());
}

#[test]
fn pal_dto_from_dps_slot_reads_instance_id_from_nested_struct() {
    let data = game_data();
    let mut save_parameter = Properties::default();
    save_parameter.insert("CharacterID", Property::Name("SheepBall".to_string()));

    let mut inner_instance_id = Properties::default();
    inner_instance_id.insert(
        "InstanceId",
        guid_property("22222222-3333-4444-5555-666666666666"),
    );
    let mut slot_properties = Properties::default();
    slot_properties.insert(
        "SaveParameter",
        Property::Struct(StructValue::Struct(save_parameter)),
    );
    slot_properties.insert(
        "InstanceId",
        Property::Struct(StructValue::Struct(inner_instance_id)),
    );
    let slot = StructValue::Struct(slot_properties);

    let dto = pal_dto_from_dps_slot(&slot, &data).unwrap();
    assert_eq!(
        dto.instance_id.to_string(),
        "22222222-3333-4444-5555-666666666666"
    );
    assert_eq!(dto.character_id, "SheepBall");
}

#[test]
fn pal_dto_from_dps_slot_returns_none_for_a_non_struct_slot() {
    let data = game_data();
    assert!(pal_dto_from_dps_slot(&StructValue::Guid(crate::ue::FGuid::nil()), &data).is_none());
}

#[test]
fn max_hp_for_falls_back_to_hp_when_character_id_is_unrecognized() {
    let data = game_data();
    let dto = PalDto {
        instance_id: uuid::Uuid::nil(),
        character_id: "TotallyMadeUpCreature".to_string(),
        character_key: String::new(),
        owner_uid: None,
        is_lucky: Some(false),
        is_boss: Some(false),
        is_predator: false,
        is_awakened: None,
        is_imported: None,
        is_tower: false,
        gender: PalGender::Female,
        nickname: None,
        filtered_nickname: None,
        group_id: None,
        stomach: 150.0,
        sanity: 100.0,
        hp: 12345,
        level: 10,
        exp: 0,
        rank: 1,
        rank_hp: 0,
        rank_attack: 0,
        rank_defense: 0,
        rank_craftspeed: 0,
        talent_hp: 0,
        talent_shot: 0,
        talent_defense: 0,
        max_hp: 0,
        storage_slot: 0,
        storage_id: props::EMPTY_UUID,
        learned_skills: vec![],
        active_skills: vec![],
        passive_skills: vec![],
        work_suitability: Default::default(),
        is_sick: false,
        friendship_point: 0,
    };
    assert_eq!(max_hp_for(&dto, false, false, &data), 12345);
}

#[test]
fn max_hp_for_applies_the_awakening_multiplier() {
    let data = game_data();
    let mut dto = sample_pal_dto();
    dto.character_id = "SheepBall".to_string();
    dto.level = 10;
    dto.rank = 1;
    dto.rank_hp = 0;
    dto.talent_hp = 0;

    // Sheepball scaling.hp is 70: floor(500 + 5*10 + 70*0.5*10) = 900.
    assert_eq!(max_hp_for(&dto, false, false, &data), 900_000);
    assert_eq!(max_hp_for(&dto, false, true, &data), 990_000);
}

#[test]
fn read_save_parameter_dto_stomach_guards_against_nan_using_pal_data_fallback() {
    // "Anubis" has max_full_stomach 540 in pals.json -- deliberately not Alpaca (150,
    // which collides with the missing-key flat default) and not 300 (the unrecognized
    // fallback), so this proves the pal_data lookup ran rather than either default.
    let data = game_data();
    let mut save_parameter = Properties::default();
    save_parameter.insert("CharacterID", Property::Name("Anubis".to_string()));
    save_parameter.insert("FullStomach", Property::Float(crate::ue::Float(f32::NAN)));
    let instance_id = uuid::Uuid::nil();

    let dto = read_save_parameter_dto(&save_parameter, instance_id, false, &data);

    assert_eq!(
        dto.stomach, 540.0,
        "NaN FullStomach on a recognized pal must fall back to pals.json's max_full_stomach"
    );

    // The wire-visible consequence: serde_json has no NaN literal and would emit `null`.
    let serialized = serde_json::to_value(&dto).unwrap();
    assert_eq!(
        serialized["stomach"],
        serde_json::json!(540.0),
        "a NaN FullStomach must never reach the wire as null"
    );
}

#[test]
fn read_save_parameter_dto_stomach_guards_against_infinity_using_flat_default_for_an_unrecognized_pal(
) {
    // The guard checks `is_finite()`, so Infinity is caught as well as NaN.
    let data = game_data();
    let mut save_parameter = Properties::default();
    save_parameter.insert(
        "CharacterID",
        Property::Name("TotallyMadeUpCreature".to_string()),
    );
    save_parameter.insert(
        "FullStomach",
        Property::Float(crate::ue::Float(f32::INFINITY)),
    );
    let instance_id = uuid::Uuid::nil();

    let dto = read_save_parameter_dto(&save_parameter, instance_id, false, &data);

    assert_eq!(
        dto.stomach, 300.0,
        "non-finite FullStomach on an unrecognized pal must fall back to the flat 300.0 default"
    );
}

#[test]
fn read_save_parameter_dto_stomach_missing_key_still_defaults_to_150_not_the_pal_data_fallback() {
    // An absent FullStomach defaults to 150.0; only a present-but-invalid one falls
    // back to the species max. "Anubis" has max_full_stomach 540, so getting 150.0 here
    // proves the missing-key path uses the flat default and never consults pal_data.
    let data = game_data();
    let mut save_parameter = Properties::default();
    save_parameter.insert("CharacterID", Property::Name("Anubis".to_string()));
    let instance_id = uuid::Uuid::nil();

    let dto = read_save_parameter_dto(&save_parameter, instance_id, false, &data);

    assert_eq!(dto.stomach, 150.0);
}

fn sample_pal_dto() -> PalDto {
    let mut work_suitability = OrderedMap::new();
    work_suitability.insert("Handcraft".to_string(), 2);
    PalDto {
        instance_id: uuid::Uuid::nil(),
        character_id: "SheepBall".to_string(),
        character_key: "sheepball".to_string(),
        owner_uid: None,
        is_lucky: Some(false),
        is_boss: Some(false),
        is_predator: false,
        is_awakened: Some(false),
        is_imported: Some(false),
        is_tower: false,
        gender: PalGender::Female,
        nickname: None,
        filtered_nickname: None,
        group_id: None,
        stomach: 150.0,
        sanity: 100.0,
        hp: 12345,
        level: 10,
        exp: 0,
        rank: 1,
        rank_hp: 0,
        rank_attack: 0,
        rank_defense: 0,
        rank_craftspeed: 0,
        talent_hp: 0,
        talent_shot: 0,
        talent_defense: 0,
        max_hp: 0,
        storage_slot: 0,
        storage_id: props::EMPTY_UUID,
        learned_skills: vec![],
        active_skills: vec![],
        passive_skills: vec![],
        work_suitability,
        is_sick: false,
        friendship_point: 0,
    }
}

#[test]
fn apply_pal_dto_writes_removes_and_preserves_the_awakened_flag() {
    let data = game_data();
    let mut dto = sample_pal_dto();

    let mut writes_it = Properties::default();
    dto.is_awakened = Some(true);
    apply_pal_dto(&mut writes_it, &dto, false, &data);
    assert_eq!(
        param(&writes_it, "bIsAwakening").and_then(props::as_bool),
        Some(true)
    );

    let mut removes_it = Properties::default();
    removes_it.insert("bIsAwakening", Property::Bool(true));
    dto.is_awakened = Some(false);
    apply_pal_dto(&mut removes_it, &dto, false, &data);
    assert!(
        param(&removes_it, "bIsAwakening").is_none(),
        "Some(false) removes"
    );

    let mut leaves_it = Properties::default();
    leaves_it.insert("bIsAwakening", Property::Bool(true));
    dto.is_awakened = None;
    apply_pal_dto(&mut leaves_it, &dto, false, &data);
    assert_eq!(
        param(&leaves_it, "bIsAwakening").and_then(props::as_bool),
        Some(true),
        "None leaves the save's existing flag alone"
    );
}

#[test]
fn apply_pal_dto_writes_awakened_boosted_hp() {
    let data = game_data();
    let mut dto = sample_pal_dto();

    dto.is_awakened = Some(false);
    let mut unawakened = Properties::default();
    apply_pal_dto(&mut unawakened, &dto, false, &data);
    let unawakened_hp = param(&unawakened, "Hp")
        .and_then(props::fixed_point64)
        .unwrap();

    dto.is_awakened = Some(true);
    let mut awakened = Properties::default();
    apply_pal_dto(&mut awakened, &dto, false, &data);
    let awakened_hp = param(&awakened, "Hp")
        .and_then(props::fixed_point64)
        .unwrap();

    let expected =
        (((unawakened_hp / 1000) as f64) * AWAKENING_STATUS_MULTIPLY).floor() as i64 * 1000;
    assert_eq!(
        awakened_hp, expected,
        "bIsAwakening must be read back off the save (not the DTO) before Hp is computed"
    );
}

#[test]
fn apply_pal_dto_writes_removes_and_preserves_the_imported_flag() {
    let data = game_data();
    let mut dto = sample_pal_dto();

    let mut writes_it = Properties::default();
    dto.is_imported = Some(true);
    apply_pal_dto(&mut writes_it, &dto, false, &data);
    assert_eq!(
        param(&writes_it, "bImportedCharacter").and_then(props::as_bool),
        Some(true)
    );

    let mut removes_it = Properties::default();
    removes_it.insert("bImportedCharacter", Property::Bool(true));
    dto.is_imported = Some(false);
    apply_pal_dto(&mut removes_it, &dto, false, &data);
    assert!(
        param(&removes_it, "bImportedCharacter").is_none(),
        "Some(false) removes"
    );

    let mut leaves_it = Properties::default();
    leaves_it.insert("bImportedCharacter", Property::Bool(true));
    dto.is_imported = None;
    apply_pal_dto(&mut leaves_it, &dto, false, &data);
    assert_eq!(
        param(&leaves_it, "bImportedCharacter").and_then(props::as_bool),
        Some(true),
        "None leaves the save's existing flag alone"
    );
}
