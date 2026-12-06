use super::*;
use crate::domain::world;
use crate::dto::container::{DynamicItemDto, ItemContainerDto, ItemContainerSlotDto};
use crate::dto::guild::BaseDto;
use crate::dto::pal::PalGender;
use crate::gamedata::GameData;
use crate::props;
use crate::session::{SaveKind, SaveSession, WorldCaches};
use crate::ue::{Header, PackageVersion, PropertySchemas, Root, Save, ValueVec};
use crate::ue::{Properties, Property, StructValue};

fn minimal_save(properties: Properties) -> Save {
    Save {
        header: Header {
            magic: 0,
            save_game_version: 0,
            package_version: PackageVersion { ue4: 0, ue5: None },
            engine_version_major: 0,
            engine_version_minor: 0,
            engine_version_patch: 0,
            engine_version_build: 0,
            engine_version: String::new(),
            custom_version: None,
        },
        schemas: PropertySchemas::default(),
        root: Root {
            save_game_type: String::new(),
            properties,
        },
        extra: Vec::new(),
    }
}

fn struct_property(properties: Properties) -> Property {
    Property::Struct(StructValue::Struct(properties))
}

fn guid_property(value: uuid::Uuid) -> Property {
    Property::Struct(StructValue::Guid(props::uuid_to_guid(value)))
}

fn container_slot(slot_index: i32, pal_id: uuid::Uuid) -> StructValue {
    let mut slot_props = Properties::default();
    slot_props.insert("SlotIndex", props::int_property(slot_index));
    slot_props.insert(
        "RawData",
        Property::Struct(StructValue::Game(crate::ue::PalStruct::CharacterContainer(
            crate::ue::games::palworld::PalCharacterContainer {
                player_uid: props::uuid_to_guid(props::EMPTY_UUID),
                instance_id: props::uuid_to_guid(pal_id),
                permission_tribe_id: 0,
                trailing_bytes: None,
            },
        ))),
    );
    StructValue::Struct(slot_props)
}

fn save_with_one_container(
    container_id: uuid::Uuid,
    size: i32,
    occupants: Vec<(i32, uuid::Uuid)>,
) -> Save {
    let mut key_props = Properties::default();
    key_props.insert("ID", guid_property(container_id));

    let mut value_props = Properties::default();
    value_props.insert("SlotNum", props::int_property(size));
    let slots: Vec<StructValue> = occupants
        .into_iter()
        .map(|(slot_index, pal_id)| container_slot(slot_index, pal_id))
        .collect();
    value_props.insert("Slots", Property::Array(ValueVec::Struct(slots)));

    let mut world_save_data = Properties::default();
    world_save_data.insert(
        "CharacterContainerSaveData",
        Property::Map(vec![crate::ue::MapEntry {
            key: struct_property(key_props),
            value: struct_property(value_props),
        }]),
    );
    let mut root_properties = Properties::default();
    root_properties.insert("worldSaveData", struct_property(world_save_data));
    minimal_save(root_properties)
}

fn game_data() -> GameData {
    let json_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/json");
    GameData::load(&json_dir).expect("data dir")
}

fn item_container_slot(
    slot_index: i32,
    count: i32,
    static_id: &str,
    local_id: uuid::Uuid,
) -> StructValue {
    let mut slot_props = Properties::default();
    slot_props.insert(
        "RawData",
        Property::Struct(StructValue::Game(crate::ue::PalStruct::ItemContainerSlots(
            crate::ue::games::palworld::PalItemContainerSlot {
                slot_index,
                count,
                item: crate::ue::games::palworld::PalItemId {
                    static_id: static_id.to_string(),
                    dynamic_id: crate::ue::games::palworld::PalDynamicId {
                        created_world_id: crate::ue::FGuid::nil(),
                        local_id_in_created_world: props::uuid_to_guid(local_id),
                    },
                },
                trailing_bytes: Vec::new(),
            },
        ))),
    );
    StructValue::Struct(slot_props)
}

fn dynamic_item_entry(
    local_id: uuid::Uuid,
    static_id: &str,
    item_type: crate::ue::games::palworld::PalDynamicItemType<crate::ue::Arch>,
) -> StructValue {
    let dynamic_item = crate::ue::games::palworld::PalDynamicItem {
        id: crate::ue::games::palworld::PalDynamicId {
            created_world_id: crate::ue::FGuid::nil(),
            local_id_in_created_world: props::uuid_to_guid(local_id),
        },
        static_id: static_id.to_string(),
        item_type,
    };
    let mut item_props = Properties::default();
    item_props.insert(
        "RawData",
        Property::Struct(StructValue::Game(crate::ue::PalStruct::DynamicItem(
            Box::new(dynamic_item),
        ))),
    );
    StructValue::Struct(item_props)
}

fn save_with_item_container(
    container_id: uuid::Uuid,
    slot_num: i32,
    slots: Vec<StructValue>,
    dynamic_items: Vec<StructValue>,
) -> Save {
    let mut key_props = Properties::default();
    key_props.insert("ID", guid_property(container_id));
    let mut value_props = Properties::default();
    value_props.insert("SlotNum", props::int_property(slot_num));
    value_props.insert("Slots", Property::Array(ValueVec::Struct(slots)));

    let mut world_save_data = Properties::default();
    world_save_data.insert(
        "ItemContainerSaveData",
        Property::Map(vec![crate::ue::MapEntry {
            key: struct_property(key_props),
            value: struct_property(value_props),
        }]),
    );
    world_save_data.insert(
        "DynamicItemSaveData",
        Property::Array(ValueVec::Struct(dynamic_items)),
    );
    let mut root_properties = Properties::default();
    root_properties.insert("worldSaveData", struct_property(world_save_data));
    minimal_save(root_properties)
}

fn save_with_item_containers(
    containers: Vec<(uuid::Uuid, i32, Vec<StructValue>)>,
    dynamic_items: Vec<StructValue>,
) -> Save {
    let entries = containers
        .into_iter()
        .map(|(container_id, slot_num, slots)| {
            let mut key_props = Properties::default();
            key_props.insert("ID", guid_property(container_id));
            let mut value_props = Properties::default();
            value_props.insert("SlotNum", props::int_property(slot_num));
            value_props.insert("Slots", Property::Array(ValueVec::Struct(slots)));
            crate::ue::MapEntry {
                key: struct_property(key_props),
                value: struct_property(value_props),
            }
        })
        .collect();

    let mut world_save_data = Properties::default();
    world_save_data.insert("ItemContainerSaveData", Property::Map(entries));
    world_save_data.insert(
        "DynamicItemSaveData",
        Property::Array(ValueVec::Struct(dynamic_items)),
    );
    let mut root_properties = Properties::default();
    root_properties.insert("worldSaveData", struct_property(world_save_data));
    minimal_save(root_properties)
}

fn session_with_item_container(
    container_id: uuid::Uuid,
    slot_num: i32,
    slots: Vec<StructValue>,
    dynamic_items: Vec<StructValue>,
) -> SaveSession {
    let save = save_with_item_container(container_id, slot_num, slots, dynamic_items);
    SaveSession::new_for_tests(SaveKind::InMemory, save)
}

fn slot_dto(
    slot_index: i32,
    count: i32,
    static_id: &str,
    dynamic_item: Option<DynamicItemDto>,
) -> ItemContainerSlotDto {
    ItemContainerSlotDto {
        dynamic_item,
        slot_index,
        count,
        static_id: Some(static_id.to_string()),
        local_id: None,
    }
}

fn weapon_dynamic_item_dto(local_id: uuid::Uuid) -> DynamicItemDto {
    DynamicItemDto {
        local_id,
        modified: false,
        character_id: None,
        character_key: None,
        durability: Some(75.0),
        passive_skill_list: Some(vec!["Rare".to_string()]),
        remaining_bullets: Some(20),
        r#type: Some("weapon".to_string()),
        static_id: None,
        gender: None,
        active_skills: None,
        learned_skills: None,
        passive_skills: None,
        talent_hp: None,
        talent_shot: None,
        talent_defense: None,
    }
}

fn zero_map_transform() -> crate::ue::games::palworld::PalTransform {
    crate::ue::games::palworld::PalTransform {
        rotation: crate::ue::Quat {
            x: crate::ue::Double(0.0),
            y: crate::ue::Double(0.0),
            z: crate::ue::Double(0.0),
            w: crate::ue::Double(1.0),
        },
        translation: crate::ue::Vector {
            x: crate::ue::Double(0.0),
            y: crate::ue::Double(0.0),
            z: crate::ue::Double(0.0),
        },
        scale: crate::ue::Vector {
            x: crate::ue::Double(1.0),
            y: crate::ue::Double(1.0),
            z: crate::ue::Double(1.0),
        },
    }
}

/// One `MapObjectSaveData` element linking `base_id` to `container_id` via an
/// `ItemContainer` module -- the shape `guild::base_storage_container_ids` enumerates.
fn map_object_owning_container(base_id: uuid::Uuid, container_id: uuid::Uuid) -> StructValue {
    let model = crate::ue::games::palworld::PalMapModel {
        instance_id: crate::ue::FGuid::nil(),
        concrete_model_instance_id: crate::ue::FGuid::nil(),
        base_camp_id_belong_to: props::uuid_to_guid(base_id),
        group_id_belong_to: crate::ue::FGuid::nil(),
        hp: crate::ue::games::palworld::PalMapObjectHp { current: 0, max: 0 },
        initial_transform_cache: zero_map_transform(),
        repair_work_id: crate::ue::FGuid::nil(),
        owner_spawner_level_object_instance_id: crate::ue::FGuid::nil(),
        owner_instance_id: crate::ue::FGuid::nil(),
        build_player_uid: crate::ue::FGuid::nil(),
        interact_restrict_type: 0,
        deterioration_damage: 0.0,
        stage_instance_id_belong_to: crate::ue::games::palworld::PalStageInstanceId {
            id: crate::ue::FGuid::nil(),
            valid: 0,
        },
        unknown_bytes: vec![],
    };
    let mut model_props = Properties::default();
    model_props.insert(
        "RawData",
        Property::Struct(StructValue::Game(crate::ue::PalStruct::MapModel(Box::new(
            model,
        )))),
    );

    let module = crate::ue::games::palworld::PalMapConcreteModelModule {
        module_type: "EPalMapObjectConcreteModelModuleType::ItemContainer".to_string(),
        data: crate::ue::games::palworld::PalMapConcreteModelModuleData::ItemContainer {
            target_container_id: props::uuid_to_guid(container_id),
            slot_attribute_indexes: vec![],
            all_slot_attribute: vec![],
            drop_item_at_disposed: 0,
            usage_type: 0,
            trailing_bytes: [0; 4],
        },
        custom_version_data: vec![],
    };
    let mut module_value_props = Properties::default();
    module_value_props.insert(
        "RawData",
        Property::Struct(StructValue::Game(
            crate::ue::PalStruct::MapConcreteModelModule(module),
        )),
    );
    let module_entries = vec![crate::ue::MapEntry {
        key: Property::Enum("EPalMapObjectConcreteModelModuleType::ItemContainer".to_string()),
        value: Property::Struct(StructValue::Struct(module_value_props)),
    }];
    let mut concrete_props = Properties::default();
    concrete_props.insert("ModuleMap", Property::Map(module_entries));

    let mut object_props = Properties::default();
    object_props.insert("Model", Property::Struct(StructValue::Struct(model_props)));
    object_props.insert(
        "ConcreteModel",
        Property::Struct(StructValue::Struct(concrete_props)),
    );
    StructValue::Struct(object_props)
}

/// Two item containers: one linked to `base_id` by a `MapObjectSaveData` module, one
/// with no link -- a positive and a negative for the membership check in one fixture.
fn session_with_base_owning_one_of_two_containers(
    base_id: uuid::Uuid,
    owned_container_id: uuid::Uuid,
    foreign_container_id: uuid::Uuid,
) -> SaveSession {
    let mut key_owned = Properties::default();
    key_owned.insert("ID", guid_property(owned_container_id));
    let mut value_owned = Properties::default();
    value_owned.insert("SlotNum", props::int_property(5));
    value_owned.insert("Slots", Property::Array(ValueVec::Struct(vec![])));

    let mut key_foreign = Properties::default();
    key_foreign.insert("ID", guid_property(foreign_container_id));
    let mut value_foreign = Properties::default();
    value_foreign.insert("SlotNum", props::int_property(5));
    value_foreign.insert("Slots", Property::Array(ValueVec::Struct(vec![])));

    let mut world_save_data = Properties::default();
    world_save_data.insert(
        "ItemContainerSaveData",
        Property::Map(vec![
            crate::ue::MapEntry {
                key: struct_property(key_owned),
                value: struct_property(value_owned),
            },
            crate::ue::MapEntry {
                key: struct_property(key_foreign),
                value: struct_property(value_foreign),
            },
        ]),
    );
    world_save_data.insert(
        "DynamicItemSaveData",
        Property::Array(ValueVec::Struct(vec![])),
    );
    world_save_data.insert(
        "MapObjectSaveData",
        Property::Array(ValueVec::Struct(vec![map_object_owning_container(
            base_id,
            owned_container_id,
        )])),
    );
    let mut root_properties = Properties::default();
    root_properties.insert("worldSaveData", struct_property(world_save_data));
    SaveSession::new_for_tests(SaveKind::InMemory, minimal_save(root_properties))
}

fn load_fixture_session(name: &str) -> SaveSession {
    let save_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/saves")
        .join(name);
    let level_sav_bytes =
        std::fs::read(save_dir.join("Level.sav")).expect("read fixture Level.sav");
    let level_meta_bytes = std::fs::read(save_dir.join("LevelMeta.sav")).ok();

    let mut player_file_refs: std::collections::BTreeMap<
        uuid::Uuid,
        crate::session::PlayerFileData,
    > = std::collections::BTreeMap::new();
    if let Ok(entries) = std::fs::read_dir(save_dir.join("Players")) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|ext| ext != "sav") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let (uid_part, is_dps) = match stem.strip_suffix("_dps") {
                Some(base) => (base, true),
                None => (stem, false),
            };
            let Ok(uid) = uid_part.parse::<uuid::Uuid>() else {
                continue;
            };
            let file_ref =
                player_file_refs
                    .entry(uid)
                    .or_insert(crate::session::PlayerFileData::Paths {
                        sav: None,
                        dps: None,
                    });
            if let crate::session::PlayerFileData::Paths { sav, dps } = file_ref {
                if is_dps {
                    *dps = Some(path);
                } else {
                    *sav = Some(path);
                }
            }
        }
    }

    SaveSession::load(
        crate::session::SaveKind::Steam {
            level_path: save_dir.join("Level.sav"),
        },
        save_dir.to_string_lossy().into_owned(),
        "steam",
        &level_sav_bytes,
        level_meta_bytes.as_deref(),
        None,
        player_file_refs,
        None,
        true,
        &crate::progress::null_progress(),
    )
    .expect("load fixture session")
}

const DANGLING_LOCAL_ID: &str = "dddddddd-0000-0000-0000-000000000000";

/// One slot whose `local_id_in_created_world` is non-nil while the
/// `DynamicItemSaveData` array is empty: exactly the shape
/// `read_item_container_drops_a_slot_whose_dynamic_item_is_missing` builds.
fn session_with_a_dangling_slot(
    container_id: uuid::Uuid,
    static_id: &str,
) -> (SaveSession, uuid::Uuid) {
    let dangling_local_id = uuid::Uuid::parse_str(DANGLING_LOCAL_ID).unwrap();
    let slot = item_container_slot(0, 1, static_id, dangling_local_id);
    (
        session_with_item_container(container_id, 10, vec![slot], vec![]),
        dangling_local_id,
    )
}

fn read_common_container(
    session: &mut SaveSession,
    game_data: &GameData,
    container_id: uuid::Uuid,
) -> ItemContainerDto {
    read_item_container(
        &session.level,
        &mut session.caches,
        game_data,
        container_id,
        "CommonContainer",
        None,
    )
    .expect("the container resolves")
}

mod apply;
mod read;
mod slots;
