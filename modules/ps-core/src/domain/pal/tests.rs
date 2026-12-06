use super::*;
use crate::ue::games::palworld::PalCharacterData;
use crate::ue::ValueVec;
use crate::ue::{Byte, Properties, Property, StructValue};

fn game_data() -> GameData {
    let json_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/json");
    GameData::load(&json_dir).expect("data dir")
}

fn fguid(text: &str) -> crate::ue::FGuid {
    serde_json::from_value(serde_json::Value::String(text.to_string())).unwrap()
}

fn guid_property(text: &str) -> Property {
    Property::Struct(StructValue::Guid(fguid(text)))
}

fn character_entry(
    instance_id: &str,
    save_parameter: Properties,
    group_id: crate::ue::FGuid,
) -> MapEntry {
    let mut key_properties = Properties::default();
    key_properties.insert(
        "PlayerUId",
        guid_property("00000000-0000-0000-0000-000000000000"),
    );
    key_properties.insert("InstanceId", guid_property(instance_id));

    let mut object = Properties::default();
    object.insert(
        "SaveParameter",
        Property::Struct(StructValue::Struct(save_parameter)),
    );
    let character_data = PalCharacterData {
        object,
        unknown_bytes: [0; 4],
        group_id,
        trailing_bytes: [0; 4],
    };
    let mut value_properties = Properties::default();
    value_properties.insert(
        "RawData",
        Property::Struct(StructValue::Game(crate::ue::PalStruct::CharacterData(
            character_data,
        ))),
    );

    MapEntry {
        key: Property::Struct(StructValue::Struct(key_properties)),
        value: Property::Struct(StructValue::Struct(value_properties)),
    }
}

/// No fixture save carries a `_dps.sav`, so this synthetic session is `update_dps_pals`' only coverage.
fn session_with_one_dps_slot(
    owner_id: uuid::Uuid,
    character_id: &str,
    instance_id: uuid::Uuid,
) -> SaveSession {
    let mut save_parameter = Properties::default();
    save_parameter.insert("CharacterID", props::name_property(character_id));
    save_parameter.insert("Gender", props::enum_property("EPalGenderType::Female"));
    save_parameter.insert("Level", props::byte_property(1));
    let mut id_struct = Properties::default();
    id_struct.insert("InstanceId", props::guid_property(instance_id));
    let mut slot_props = Properties::default();
    slot_props.insert(
        "InstanceId",
        Property::Struct(StructValue::Struct(id_struct)),
    );
    slot_props.insert(
        "SaveParameter",
        Property::Struct(StructValue::Struct(save_parameter)),
    );
    let mut dps_root_properties = Properties::default();
    dps_root_properties.insert(
        "SaveParameterArray",
        Property::Array(ValueVec::Struct(vec![StructValue::Struct(slot_props)])),
    );
    let dps_save = crate::ue::Save {
        header: crate::ue::Header {
            magic: 0,
            save_game_version: 0,
            package_version: crate::ue::PackageVersion { ue4: 0, ue5: None },
            engine_version_major: 0,
            engine_version_minor: 0,
            engine_version_patch: 0,
            engine_version_build: 0,
            engine_version: String::new(),
            custom_version: None,
        },
        schemas: crate::ue::PropertySchemas::default(),
        root: crate::ue::Root {
            save_game_type: String::new(),
            properties: dps_root_properties,
        },
        extra: Vec::new(),
    };
    let level = crate::ue::Save {
        header: crate::ue::Header {
            magic: 0,
            save_game_version: 0,
            package_version: crate::ue::PackageVersion { ue4: 0, ue5: None },
            engine_version_major: 0,
            engine_version_minor: 0,
            engine_version_patch: 0,
            engine_version_build: 0,
            engine_version: String::new(),
            custom_version: None,
        },
        schemas: crate::ue::PropertySchemas::default(),
        root: crate::ue::Root {
            save_game_type: String::new(),
            properties: Properties::default(),
        },
        extra: Vec::new(),
    };
    let mut session = SaveSession::new_for_tests(crate::session::SaveKind::InMemory, level);
    session.loaded_players.insert(
        owner_id,
        crate::session::LoadedPlayer {
            uid: owner_id,
            sav: {
                let mut sav = crate::ue::Save {
                    header: crate::ue::Header {
                        magic: 0,
                        save_game_version: 0,
                        package_version: crate::ue::PackageVersion { ue4: 0, ue5: None },
                        engine_version_major: 0,
                        engine_version_minor: 0,
                        engine_version_patch: 0,
                        engine_version_build: 0,
                        engine_version: String::new(),
                        custom_version: None,
                    },
                    schemas: crate::ue::PropertySchemas::default(),
                    root: crate::ue::Root {
                        save_game_type: String::new(),
                        properties: Properties::default(),
                    },
                    extra: Vec::new(),
                };
                let mut save_data = Properties::default();
                sav.root.properties.insert(
                    "SaveData",
                    Property::Struct(StructValue::Struct(std::mem::take(&mut save_data))),
                );
                sav
            },
            dps: Some(dps_save),
        },
    );
    session
}

fn empty_save() -> crate::ue::Save {
    crate::ue::Save {
        header: crate::ue::Header {
            magic: 0,
            save_game_version: 0,
            package_version: crate::ue::PackageVersion { ue4: 0, ue5: None },
            engine_version_major: 0,
            engine_version_minor: 0,
            engine_version_patch: 0,
            engine_version_build: 0,
            engine_version: String::new(),
            custom_version: None,
        },
        schemas: crate::ue::PropertySchemas::default(),
        root: crate::ue::Root {
            save_game_type: String::new(),
            properties: Properties::default(),
        },
        extra: Vec::new(),
    }
}

fn slot_property(container_id: uuid::Uuid, index: i32) -> Property {
    let mut container = Properties::default();
    container.insert("ID", props::guid_property(container_id));
    let mut slot = Properties::default();
    slot.insert(
        "ContainerId",
        Property::Struct(StructValue::Struct(container)),
    );
    slot.insert("SlotIndex", props::int_property(index));
    Property::Struct(StructValue::Struct(slot))
}

fn player_sav_with_containers(pal_box: uuid::Uuid, party: uuid::Uuid) -> crate::ue::Save {
    let make = |id: uuid::Uuid| {
        let mut inner = Properties::default();
        inner.insert("ID", props::guid_property(id));
        Property::Struct(StructValue::Struct(inner))
    };
    let mut save_data = Properties::default();
    save_data.insert("PalStorageContainerId", make(pal_box));
    save_data.insert("OtomoCharacterContainerId", make(party));
    let mut sav = empty_save();
    sav.root
        .properties
        .insert("SaveData", Property::Struct(StructValue::Struct(save_data)));
    sav
}

const RESTORE_PLAYER: &str = "11111111-1111-1111-1111-111111111111";
const RESTORE_PAL_BOX: &str = "22222222-2222-2222-2222-222222222222";
const RESTORE_PARTY: &str = "33333333-3333-3333-3333-333333333333";
const RESTORE_FIRST_PAL: &str = "44444444-4444-4444-4444-444444444444";
const RESTORE_SECOND_PAL: &str = "55555555-5555-5555-5555-555555555555";

/// One player, one pal in its pal box and one in its party, both owned.
fn session_with_owned_pals() -> (SaveSession, GameData) {
    let player_id: uuid::Uuid = RESTORE_PLAYER.parse().expect("player uid");
    let pal_box: uuid::Uuid = RESTORE_PAL_BOX.parse().expect("pal box id");
    let party: uuid::Uuid = RESTORE_PARTY.parse().expect("party id");

    let mut player_parameter = Properties::default();
    player_parameter.insert("IsPlayer", props::bool_property(true));
    player_parameter.insert("CharacterID", props::name_property("Player"));
    player_parameter.insert("PhysicalHealth", props::enum_property("EPalStatusHP::Bad"));

    let mut entries = vec![character_entry(
        RESTORE_PLAYER,
        player_parameter,
        fguid("00000000-0000-0000-0000-000000000000"),
    )];

    for (instance_id, container_id) in [(RESTORE_FIRST_PAL, pal_box), (RESTORE_SECOND_PAL, party)] {
        let mut save_parameter = Properties::default();
        save_parameter.insert("CharacterID", props::name_property("SheepBall"));
        save_parameter.insert("Gender", props::enum_property("EPalGenderType::Female"));
        save_parameter.insert("Level", props::byte_property(10));
        save_parameter.insert("Talent_HP", props::byte_property(50));
        save_parameter.insert("OwnerPlayerUId", props::guid_property(player_id));
        save_parameter.insert("Hp", props::fixed_point64_property(1));
        save_parameter.insert("SlotID", slot_property(container_id, 0));
        entries.push(character_entry(
            instance_id,
            save_parameter,
            fguid("00000000-0000-0000-0000-000000000000"),
        ));
    }

    let mut world_save_data = Properties::default();
    world_save_data.insert("CharacterSaveParameterMap", Property::Map(entries));
    let mut level = empty_save();
    level.root.properties.insert(
        "worldSaveData",
        Property::Struct(StructValue::Struct(world_save_data)),
    );

    let mut session = SaveSession::new_for_tests(crate::session::SaveKind::InMemory, level);
    session.loaded_players.insert(
        player_id,
        crate::session::LoadedPlayer::new(
            player_id,
            player_sav_with_containers(pal_box, party),
            None,
        ),
    );
    session.player_summaries.insert(
        player_id,
        crate::dto::summary::PlayerSummary {
            uid: player_id,
            nickname: "Tester".to_string(),
            level: Some(1),
            guild_id: None,
            pal_count: 2,
            last_online_time: None,
            loaded: true,
        },
    );
    (session, game_data())
}

fn pal_parameters(session: &SaveSession, instance_id: uuid::Uuid) -> &Properties {
    world::character_map(&session.level)
        .expect("character map")
        .iter()
        .find(|entry| world::entry_instance_id(entry) == Some(instance_id))
        .and_then(world::entry_save_parameter)
        .expect("the entry is still there")
}

fn pal_parameters_mut(session: &mut SaveSession, instance_id: uuid::Uuid) -> &mut Properties {
    world::character_map_mut(&mut session.level)
        .expect("character map")
        .iter_mut()
        .find(|entry| world::entry_instance_id(entry) == Some(instance_id))
        .and_then(world::entry_save_parameter_mut)
        .expect("the entry is there")
}

fn restore_pal_id(text: &str) -> uuid::Uuid {
    text.parse().expect("a pal id")
}

mod read;
mod restore;
