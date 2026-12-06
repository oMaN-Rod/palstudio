use super::*;
use crate::ue::games::palworld::{
    PalBaseCamp, PalCharacterData, PalGroupData, PalGroupVariant, PalGuildGroup, PalTransform,
};
use crate::ue::{Double, MapEntry, Properties, Property, Quat, StructValue, Vector};

const NIL_UUID: &str = "00000000-0000-0000-0000-000000000000";
const PLAYER_ONE: &str = "11111111-1111-1111-1111-111111111111";
const PLAYER_TWO: &str = "22222222-2222-2222-2222-222222222222";
const GUILD_ID: &str = "33333333-3333-3333-3333-333333333333";
const BASE_ID: &str = "44444444-4444-4444-4444-444444444444";
const CONTAINER_ID: &str = "55555555-5555-5555-5555-555555555555";

fn fguid(text: &str) -> crate::ue::FGuid {
    serde_json::from_value(serde_json::Value::String(text.to_string())).unwrap()
}

fn guid_property(text: &str) -> Property {
    Property::Struct(StructValue::Guid(fguid(text)))
}

fn character_entry(
    player_uid: &str,
    instance_id: &str,
    save_parameter: Properties,
) -> MapEntry {
    let mut key_properties = Properties::default();
    key_properties.insert("PlayerUId", guid_property(player_uid));
    key_properties.insert("InstanceId", guid_property(instance_id));

    let mut object = Properties::default();
    object.insert(
        "SaveParameter",
        Property::Struct(StructValue::Struct(save_parameter)),
    );
    let character_data = PalCharacterData {
        object,
        unknown_bytes: [0; 4],
        group_id: crate::ue::FGuid::nil(),
        trailing_bytes: [0; 4],
    };
    let mut value_properties = Properties::default();
    value_properties.insert(
        "RawData",
        Property::Struct(StructValue::Game(crate::ue::PalStruct::CharacterData(character_data))),
    );

    MapEntry {
        key: Property::Struct(StructValue::Struct(key_properties)),
        value: Property::Struct(StructValue::Struct(value_properties)),
    }
}

fn player_character_entry(player_uid: &str, nickname: &str, level: u8) -> MapEntry {
    let mut save_parameter = Properties::default();
    save_parameter.insert("IsPlayer", Property::Bool(true));
    save_parameter.insert("NickName", Property::Str(nickname.to_string()));
    save_parameter.insert("Level", Property::Byte(crate::ue::Byte::Byte(level)));
    character_entry(player_uid, player_uid, save_parameter)
}

fn pal_character_entry(
    owner_uid: &str,
    instance_id: &str,
    container_id: Option<&str>,
) -> MapEntry {
    pal_character_entry_with_slot_key(owner_uid, instance_id, container_id, "SlotId")
}

fn pal_character_entry_with_slot_key(
    owner_uid: &str,
    instance_id: &str,
    container_id: Option<&str>,
    slot_key: &str,
) -> MapEntry {
    let mut save_parameter = Properties::default();
    save_parameter.insert("OwnerPlayerUId", guid_property(owner_uid));
    if let Some(container) = container_id {
        let mut id_properties = Properties::default();
        id_properties.insert("ID", guid_property(container));
        let mut slot_properties = Properties::default();
        slot_properties.insert(
            "ContainerId",
            Property::Struct(StructValue::Struct(id_properties)),
        );
        save_parameter.insert(
            slot_key,
            Property::Struct(StructValue::Struct(slot_properties)),
        );
    }
    character_entry(NIL_UUID, instance_id, save_parameter)
}

fn guild_entry(guild_id: &str, guild: PalGuildGroup) -> MapEntry {
    let mut value_properties = Properties::default();
    value_properties.insert(
        "GroupType",
        Property::Enum("EPalGroupType::Guild".to_string()),
    );
    let group_data = PalGroupData {
        group_id: fguid(guild_id),
        group_name: String::new(),
        individual_character_handle_ids: vec![],
        data: PalGroupVariant::Guild(guild),
    };
    value_properties.insert(
        "RawData",
        Property::Struct(StructValue::Game(crate::ue::PalStruct::GroupData(group_data))),
    );
    MapEntry {
        key: guid_property(guild_id),
        value: Property::Struct(StructValue::Struct(value_properties)),
    }
}

fn guild(
    base_camp_level: i32,
    guild_name: &str,
    admin_player_uid: &str,
    players: &[(&str, i64, &str)],
) -> PalGuildGroup {
    let players: Vec<(Uuid, i64, &str)> = players
        .iter()
        .map(|(uid, last_online, name)| (uid.parse().unwrap(), *last_online, *name))
        .collect();
    guild_tail::pre_update_guild(
        base_camp_level,
        guild_name,
        admin_player_uid.parse().unwrap(),
        &players,
    )
}

fn zero_transform() -> PalTransform {
    PalTransform {
        rotation: Quat {
            x: Double(0.0),
            y: Double(0.0),
            z: Double(0.0),
            w: Double(1.0),
        },
        translation: Vector {
            x: Double(0.0),
            y: Double(0.0),
            z: Double(0.0),
        },
        scale: Vector {
            x: Double(1.0),
            y: Double(1.0),
            z: Double(1.0),
        },
    }
}

fn base_camp_entry(base_id: &str, guild_id: &str, worker_container_id: &str) -> MapEntry {
    let camp = PalBaseCamp {
        id: fguid(base_id),
        name: String::new(),
        state: 0,
        transform: zero_transform(),
        area_range: 0.0,
        group_id_belong_to: fguid(guild_id),
        fast_travel_local_transform: zero_transform(),
        owner_map_object_instance_id: crate::ue::FGuid::nil(),
        trailing_bytes: [0; 4],
    };
    let mut worker_properties = Properties::default();
    worker_properties.insert(
        "RawData",
        Property::Struct(StructValue::Game(crate::ue::PalStruct::WorkerDirector(Box::new(
            crate::ue::PalWorkerDirector {
                id: crate::ue::FGuid::nil(),
                spawn_transform: zero_transform(),
                current_order_type: 0,
                current_battle_type: 0,
                container_id: fguid(worker_container_id),
                trailing_bytes: [0; 4],
            },
        )))),
    );
    let mut value_properties = Properties::default();
    value_properties.insert(
        "RawData",
        Property::Struct(StructValue::Game(crate::ue::PalStruct::BaseCamp(Box::new(camp)))),
    );
    value_properties.insert(
        "WorkerDirector",
        Property::Struct(StructValue::Struct(worker_properties)),
    );
    MapEntry {
        key: guid_property(base_id),
        value: Property::Struct(StructValue::Struct(value_properties)),
    }
}

#[test]
fn test_is_player_and_save_parameter() {
    let player = player_character_entry(PLAYER_ONE, "Tester", 9);
    let pal = pal_character_entry(PLAYER_ONE, PLAYER_TWO, None);
    assert!(is_player_entry(save_parameter(&player).unwrap()));
    assert!(!is_player_entry(save_parameter(&pal).unwrap()));
}

#[test]
fn test_build_player_guild_map() {
    let tail = guild(3, "The Guild", PLAYER_ONE, &[(PLAYER_ONE, 0, "Tester")]);
    let groups = vec![guild_entry(GUILD_ID, tail)];
    let map = build_player_guild_map(&groups);
    assert_eq!(
        GUILD_ID,
        map[&PLAYER_ONE.parse::<uuid::Uuid>().unwrap()].to_string()
    );
}

#[test]
fn test_build_guild_summaries_counts() {
    let tail = guild(
        5,
        "The Guild",
        PLAYER_ONE,
        &[(PLAYER_ONE, 0, "Tester"), (PLAYER_TWO, 0, "Other")],
    );
    let groups = vec![guild_entry(GUILD_ID, tail)];
    let bases = vec![base_camp_entry(BASE_ID, GUILD_ID, CONTAINER_ID)];
    let characters = vec![
        player_character_entry(PLAYER_ONE, "Tester", 9),
        pal_character_entry(
            PLAYER_ONE,
            "aaaaaaaa-0000-0000-0000-000000000001",
            Some(CONTAINER_ID),
        ),
        pal_character_entry(
            PLAYER_ONE,
            "aaaaaaaa-0000-0000-0000-000000000002",
            Some(CONTAINER_ID),
        ),
        pal_character_entry(PLAYER_ONE, "aaaaaaaa-0000-0000-0000-000000000003", None),
    ];

    let (summaries, order) = build_guild_summaries(&groups, Some(&bases), &characters);
    let guild_id = GUILD_ID.parse::<uuid::Uuid>().unwrap();
    let guild = &summaries[&guild_id];
    assert_eq!("The Guild", guild.name);
    assert_eq!(Some(PLAYER_ONE.parse().unwrap()), guild.admin_player_uid);
    assert_eq!(2, guild.player_count);
    assert_eq!(1, guild.base_count);
    assert_eq!(Some(5), guild.level);
    assert_eq!(2, guild.pal_count); // only pals slotted into the base container
    assert!(!guild.loaded);
    assert_eq!(vec![guild_id], order);
}

#[test]
fn guild_pal_count_counts_base_workers_under_both_slot_spellings() {
    let tail = guild(5, "The Guild", PLAYER_ONE, &[(PLAYER_ONE, 0, "Tester")]);
    let groups = vec![guild_entry(GUILD_ID, tail)];
    let bases = vec![base_camp_entry(BASE_ID, GUILD_ID, CONTAINER_ID)];
    let guild_id = GUILD_ID.parse::<uuid::Uuid>().unwrap();

    for slot_key in ["SlotId", "SlotID"] {
        let characters = vec![
            player_character_entry(PLAYER_ONE, "Tester", 9),
            pal_character_entry_with_slot_key(
                PLAYER_ONE,
                "aaaaaaaa-0000-0000-0000-000000000001",
                Some(CONTAINER_ID),
                slot_key,
            ),
        ];

        let (summaries, _order) = build_guild_summaries(&groups, Some(&bases), &characters);

        assert_eq!(
            1, summaries[&guild_id].pal_count,
            "{slot_key}: a base worker must be counted under either spelling"
        );
    }
}

#[test]
fn test_player_summary_fields_without_file_parsing() {
    let characters = vec![
        player_character_entry(PLAYER_ONE, "Tester", 9),
        {
            let mut save_parameter = Properties::default();
            save_parameter.insert("IsPlayer", Property::Bool(true));
            character_entry(PLAYER_TWO, PLAYER_TWO, save_parameter)
        },
        pal_character_entry(PLAYER_ONE, "aaaaaaaa-0000-0000-0000-000000000001", None),
    ];
    let tail = guild(1, "G", PLAYER_ONE, &[(PLAYER_ONE, 0, "Tester")]);
    let groups = vec![guild_entry(GUILD_ID, tail)];

    let guild_map = build_player_guild_map(&groups);
    let owner_counts = build_pal_owner_counts(&characters);
    let players = collect_player_entries(&characters);

    assert_eq!(2, players.len());
    let (first_uid, first_parameters) = &players[0];
    assert_eq!(PLAYER_ONE, first_uid.to_string());
    let first = build_player_summary(
        *first_uid,
        first_parameters,
        &guild_map,
        &owner_counts,
        None,
    );
    assert_eq!("Tester", first.nickname);
    assert_eq!(Some(9), first.level);
    assert_eq!(Some(GUILD_ID.parse().unwrap()), first.guild_id);
    assert_eq!(1, first.pal_count);
    assert!(first.last_online_time.is_none());

    let (second_uid, second_parameters) = &players[1];
    let second = build_player_summary(
        *second_uid,
        second_parameters,
        &guild_map,
        &owner_counts,
        None,
    );
    assert_eq!("Player (22222222)", second.nickname);
    assert_eq!(None, second.level);
    assert_eq!(0, second.pal_count);
}
