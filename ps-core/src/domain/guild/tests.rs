#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::guild::{
        base_container_membership, base_guild_and_container, base_structures,
        count_guild_membership_changes, find_player_guild_id, module_target_container_id,
        rebuild_guild_membership, should_delete_map_object, yaw_from_quat,
    };
    use crate::domain::{guild_tail, pal, world};
    use crate::ue::games::palworld::{PalBaseCamp, PalTransform};
    use crate::ue::{
        ByteArray, Double, MapEntry, Properties, Property, Quat, StructValue, ValueVec, Vector,
    };

    const GUILD_ID: &str = "33333333-3333-3333-3333-333333333333";
    const BASE_ID: &str = "44444444-4444-4444-4444-444444444444";
    const CONTAINER_ID: &str = "55555555-5555-5555-5555-555555555555";

    fn fguid(text: &str) -> crate::ue::FGuid {
        serde_json::from_value(serde_json::Value::String(text.to_string())).unwrap()
    }

    fn guid_property(text: &str) -> Property {
        Property::Struct(StructValue::Guid(fguid(text)))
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

    fn worker_director_property(container_id: &str) -> Property {
        Property::Struct(StructValue::Game(crate::ue::PalStruct::WorkerDirector(Box::new(
            crate::ue::PalWorkerDirector {
                id: crate::ue::FGuid::nil(),
                spawn_transform: zero_transform(),
                current_order_type: 0,
                current_battle_type: 0,
                container_id: fguid(container_id),
                trailing_bytes: [0; 4],
            },
        ))))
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
        worker_properties.insert("RawData", worker_director_property(worker_container_id));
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
    fn base_guild_and_container_resolves_both_ids() {
        let entry = base_camp_entry(BASE_ID, GUILD_ID, CONTAINER_ID);

        let (guild_id, container_id) = base_guild_and_container(&entry).unwrap();

        assert_eq!(GUILD_ID, guild_id.to_string());
        assert_eq!(CONTAINER_ID, container_id.to_string());
    }

    #[test]
    fn base_guild_and_container_returns_none_when_raw_data_is_the_wrong_variant() {
        let mut value_properties = Properties::default();
        value_properties.insert("RawData", Property::Bool(true));
        let entry = MapEntry {
            key: guid_property(BASE_ID),
            value: Property::Struct(StructValue::Struct(value_properties)),
        };

        assert!(base_guild_and_container(&entry).is_none());
    }

    #[test]
    fn base_guild_and_container_returns_none_when_worker_director_is_not_a_typed_struct() {
        let camp = PalBaseCamp {
            id: fguid(BASE_ID),
            name: String::new(),
            state: 0,
            transform: zero_transform(),
            area_range: 0.0,
            group_id_belong_to: fguid(GUILD_ID),
            fast_travel_local_transform: zero_transform(),
            owner_map_object_instance_id: crate::ue::FGuid::nil(),
            trailing_bytes: [0; 4],
        };
        let mut worker_properties = Properties::default();
        worker_properties.insert(
            "RawData",
            Property::Array(ValueVec::Byte(ByteArray::Byte(vec![0u8; 10]))),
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
        let entry = MapEntry {
            key: guid_property(BASE_ID),
            value: Property::Struct(StructValue::Struct(value_properties)),
        };

        assert!(base_guild_and_container(&entry).is_none());
    }

    use crate::session::{SaveKind, SaveSession};
    use crate::ue::games::palworld::PalGroupData;
    use crate::ue::{Header, MapEntry as UMapEntry, PackageVersion, PropertySchemas, Root, Save};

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

    fn guild_group_entry(
        guild_id: &str,
        guild: crate::ue::games::palworld::PalGuildGroup,
    ) -> UMapEntry {
        let mut value_properties = Properties::default();
        value_properties.insert(
            "GroupType",
            Property::Enum("EPalGroupType::Guild".to_string()),
        );
        let group_data = PalGroupData {
            group_id: fguid(guild_id),
            group_name: String::new(),
            individual_character_handle_ids: vec![],
            data: crate::ue::games::palworld::PalGroupVariant::Guild(guild),
        };
        value_properties.insert(
            "RawData",
            Property::Struct(StructValue::Game(crate::ue::PalStruct::GroupData(group_data))),
        );
        UMapEntry {
            key: guid_property(guild_id),
            value: Property::Struct(StructValue::Struct(value_properties)),
        }
    }

    fn session_with_group_map(entries: Vec<UMapEntry>) -> SaveSession {
        let mut world_save_data = Properties::default();
        world_save_data.insert("GroupSaveDataMap", Property::Map(entries));
        let mut root_properties = Properties::default();
        root_properties.insert(
            "worldSaveData",
            Property::Struct(StructValue::Struct(world_save_data)),
        );
        SaveSession::new_for_tests(SaveKind::InMemory, minimal_save(root_properties))
    }

    const PLAYER_ID: &str = "66666666-6666-6666-6666-666666666666";

    #[test]
    fn find_player_guild_id_locates_the_guild_owning_the_player() {
        let tail = guild_tail::pre_update_guild(
            3,
            "The Guild",
            "77777777-7777-7777-7777-777777777777".parse().unwrap(),
            &[(PLAYER_ID.parse().unwrap(), 0, "Tester")],
        );
        let mut session = session_with_group_map(vec![guild_group_entry(GUILD_ID, tail)]);

        let guild_id = find_player_guild_id(&mut session, PLAYER_ID.parse().unwrap()).unwrap();

        assert_eq!(guild_id, Some(GUILD_ID.parse().unwrap()));
        let guild_id_again =
            find_player_guild_id(&mut session, PLAYER_ID.parse().unwrap()).unwrap();
        assert_eq!(guild_id_again, Some(GUILD_ID.parse().unwrap()));
    }

    #[test]
    fn find_player_guild_id_returns_none_for_a_player_in_no_guild() {
        let tail = guild_tail::pre_update_guild(
            1,
            "Other Guild",
            "77777777-7777-7777-7777-777777777777".parse().unwrap(),
            &[(
                "88888888-8888-8888-8888-888888888888".parse().unwrap(),
                0,
                "Someone Else",
            )],
        );
        let mut session = session_with_group_map(vec![guild_group_entry(GUILD_ID, tail)]);

        let guild_id = find_player_guild_id(&mut session, PLAYER_ID.parse().unwrap()).unwrap();

        assert_eq!(guild_id, None);
    }

    /// A `GroupSaveDataMap` entry whose `GroupType` isn't `Guild` must never be scanned for a player match.
    #[test]
    fn find_player_guild_id_ignores_non_guild_groups() {
        let mut value_properties = Properties::default();
        value_properties.insert(
            "GroupType",
            Property::Enum("EPalGroupType::Alliance".to_string()),
        );
        let group_data = PalGroupData {
            group_id: fguid(GUILD_ID),
            group_name: String::new(),
            individual_character_handle_ids: vec![],
            data: crate::ue::games::palworld::PalGroupVariant::Unknown {
                remaining_data: vec![],
            },
        };
        value_properties.insert(
            "RawData",
            Property::Struct(StructValue::Game(crate::ue::PalStruct::GroupData(group_data))),
        );
        let entry = UMapEntry {
            key: guid_property(GUILD_ID),
            value: Property::Struct(StructValue::Struct(value_properties)),
        };
        let mut session = session_with_group_map(vec![entry]);

        let guild_id = find_player_guild_id(&mut session, PLAYER_ID.parse().unwrap()).unwrap();

        assert_eq!(guild_id, None);
    }

    fn slot_save_parameter(slot_key: &str, container_id: uuid::Uuid) -> Properties {
        let mut container_struct = Properties::default();
        container_struct.insert("ID", crate::props::guid_property(container_id));
        let mut slot_struct = Properties::default();
        slot_struct.insert(
            "ContainerId",
            Property::Struct(StructValue::Struct(container_struct)),
        );
        slot_struct.insert("SlotIndex", crate::props::int_property(0));
        let mut save_parameter = Properties::default();
        save_parameter.insert(slot_key, Property::Struct(StructValue::Struct(slot_struct)));
        save_parameter
    }

    /// `"SlotId"` is the spelling world1's 11 pals carry.
    #[test]
    fn base_container_membership_resolves_the_real_slot_id_spelling() {
        let container_id = uuid::Uuid::parse_str(CONTAINER_ID).unwrap();
        let save_parameter = slot_save_parameter("SlotId", container_id);

        assert_eq!(
            base_container_membership(&save_parameter),
            Some(container_id)
        );
    }

    /// `new_pal_entry` writes this spelling on every pal PalStudio creates, and it persists
    /// across save and reload; an older upstream save this reader cannot yet open carries
    /// it too.
    #[test]
    fn base_container_membership_resolves_the_slot_id_uppercase_spelling() {
        let container_id = uuid::Uuid::parse_str(CONTAINER_ID).unwrap();
        let save_parameter = slot_save_parameter("SlotID", container_id);

        assert_eq!(
            base_container_membership(&save_parameter),
            Some(container_id),
            "base-container membership must accept the \"SlotID\" spelling"
        );

        let mut with_character_id = save_parameter;
        with_character_id.insert("CharacterID", crate::props::name_property("SheepBall"));
        let json_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/json");
        let game_data = crate::gamedata::GameData::load(&json_dir).expect("data dir");
        let dto = pal::read_save_parameter_dto(
            &with_character_id,
            uuid::Uuid::nil(),
            false,
            &game_data,
        );
        assert_eq!(
            dto.storage_id, container_id,
            "read_save_parameter_dto checks \"SlotID\" first"
        );
    }

    #[test]
    fn base_container_membership_returns_none_when_no_slot_property_present() {
        let save_parameter = Properties::default();
        assert!(base_container_membership(&save_parameter).is_none());
    }

    fn base_worker_save_parameter(slot_key: &str) -> Properties {
        let mut save_parameter =
            slot_save_parameter(slot_key, CONTAINER_ID.parse().expect("a valid uuid"));
        save_parameter.insert("CharacterID", crate::props::name_property("SheepBall"));
        save_parameter
    }

    fn test_game_data() -> crate::gamedata::GameData {
        let json_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/json");
        crate::gamedata::GameData::load(&json_dir).expect("data dir")
    }

    #[test]
    fn pal_summaries_resolves_base_membership_under_both_slot_spellings() {
        let game_data = test_game_data();

        for slot_key in ["SlotId", "SlotID"] {
            let session = session_with_world(
                vec![guild_owning_the_player()],
                vec![character_entry(
                    PAL_INSTANCE_ID,
                    base_worker_save_parameter(slot_key),
                    fguid(GUILD_ID),
                )],
                vec![base_camp_entry(BASE_ID, GUILD_ID, CONTAINER_ID)],
            );

            let summaries =
                pal::pal_summaries(&session, &game_data).expect("pal summaries");
            let summary = summaries
                .iter()
                .find(|summary| {
                    summary.instance_id == PAL_INSTANCE_ID.parse::<uuid::Uuid>().unwrap()
                })
                .unwrap_or_else(|| panic!("{slot_key}: the pal must appear in the summaries"));

            assert_eq!(
                (summary.guild_id, summary.base_id),
                (
                    Some(GUILD_ID.parse::<uuid::Uuid>().unwrap()),
                    Some(BASE_ID.parse::<uuid::Uuid>().unwrap())
                ),
                "{slot_key}: pal_summaries must place the base worker in its base"
            );
        }
    }

    /// `pal_summaries` and `base_container_membership` answer one question -- which base
    /// a pal works at -- through two separate readers. Pinning them only apart is what
    /// let one be narrowed while the other stayed wide.
    #[test]
    fn pal_summaries_and_base_container_membership_agree_under_both_slot_spellings() {
        let game_data = test_game_data();
        let base_entry = base_camp_entry(BASE_ID, GUILD_ID, CONTAINER_ID);
        let (base_guild_id, worker_container_id) =
            base_guild_and_container(&base_entry).expect("the base has a worker container");
        let base_id: uuid::Uuid = BASE_ID.parse().expect("a valid uuid");

        for slot_key in ["SlotId", "SlotID"] {
            let session = session_with_world(
                vec![guild_owning_the_player()],
                vec![character_entry(
                    PAL_INSTANCE_ID,
                    base_worker_save_parameter(slot_key),
                    fguid(GUILD_ID),
                )],
                vec![base_camp_entry(BASE_ID, GUILD_ID, CONTAINER_ID)],
            );

            let via_membership = base_container_membership(&base_worker_save_parameter(slot_key))
                .filter(|container_id| *container_id == worker_container_id)
                .map(|_| (base_guild_id, base_id));

            let via_summaries = pal::pal_summaries(&session, &game_data)
                .expect("pal summaries")
                .iter()
                .find(|summary| {
                    summary.instance_id == PAL_INSTANCE_ID.parse::<uuid::Uuid>().unwrap()
                })
                .and_then(|summary| summary.guild_id.zip(summary.base_id));

            assert_eq!(
                via_membership, via_summaries,
                "{slot_key}: the two base-membership readers disagree"
            );
            assert_eq!(
                via_summaries,
                Some((base_guild_id, base_id)),
                "{slot_key}: both readers must place the pal in its base"
            );
        }
    }

    #[test]
    fn module_target_container_id_resolves_the_item_container_variant() {
        use crate::ue::games::palworld::{PalMapConcreteModelModule, PalMapConcreteModelModuleData};

        let container_id = uuid::Uuid::parse_str(CONTAINER_ID).unwrap();
        let raw_data = Property::Struct(StructValue::Game(crate::ue::PalStruct::MapConcreteModelModule(
            PalMapConcreteModelModule {
                module_type: "EPalMapObjectConcreteModelModuleType::ItemContainer".to_string(),
                data: PalMapConcreteModelModuleData::ItemContainer {
                    target_container_id: fguid(CONTAINER_ID),
                    slot_attribute_indexes: vec![],
                    all_slot_attribute: vec![],
                    drop_item_at_disposed: 0,
                    usage_type: 0,
                    trailing_bytes: [0; 4],
                },
                custom_version_data: vec![],
            },
        )));

        assert_eq!(module_target_container_id(&raw_data), Some(container_id));
    }

    #[test]
    fn module_target_container_id_returns_none_for_a_non_item_container_module() {
        use crate::ue::games::palworld::{PalMapConcreteModelModule, PalMapConcreteModelModuleData};

        let raw_data = Property::Struct(StructValue::Game(crate::ue::PalStruct::MapConcreteModelModule(
            PalMapConcreteModelModule {
                module_type: "EPalMapObjectConcreteModelModuleType::Energy".to_string(),
                data: PalMapConcreteModelModuleData::Energy,
                custom_version_data: vec![],
            },
        )));

        assert!(module_target_container_id(&raw_data).is_none());
        assert!(module_target_container_id(&Property::Bool(true)).is_none());
    }

    fn zero_map_model(
        group_id_belong_to: &str,
        build_player_uid: &str,
    ) -> crate::ue::games::palworld::PalMapModel {
        crate::ue::games::palworld::PalMapModel {
            instance_id: fguid("00000000-0000-0000-0000-000000000000"),
            concrete_model_instance_id: fguid("00000000-0000-0000-0000-000000000000"),
            base_camp_id_belong_to: fguid("00000000-0000-0000-0000-000000000000"),
            group_id_belong_to: fguid(group_id_belong_to),
            hp: crate::ue::games::palworld::PalMapObjectHp { current: 0, max: 0 },
            initial_transform_cache: zero_transform(),
            repair_work_id: fguid("00000000-0000-0000-0000-000000000000"),
            owner_spawner_level_object_instance_id: fguid("00000000-0000-0000-0000-000000000000"),
            owner_instance_id: fguid("00000000-0000-0000-0000-000000000000"),
            build_player_uid: fguid(build_player_uid),
            interact_restrict_type: 0,
            deterioration_damage: 0.0,
            stage_instance_id_belong_to: crate::ue::games::palworld::PalStageInstanceId {
                id: fguid("00000000-0000-0000-0000-000000000000"),
                valid: 0,
            },
            unknown_bytes: vec![],
        }
    }

    /// A `MapObjectSaveData` element with a real typed `Model.RawData`, and an optional
    /// `ConcreteModel.RawData` for the ItemBooth/PasswordLock cases.
    fn map_object_with_model(
        group_id_belong_to: &str,
        build_player_uid: &str,
        concrete_raw_data: Option<Property>,
        module_map: Option<Vec<MapEntry>>,
    ) -> StructValue {
        let mut model_props = Properties::default();
        model_props.insert(
            "RawData",
            Property::Struct(StructValue::Game(crate::ue::PalStruct::MapModel(Box::new(zero_map_model(
                group_id_belong_to,
                build_player_uid,
            ))))),
        );
        let mut object_props = Properties::default();
        object_props.insert("Model", Property::Struct(StructValue::Struct(model_props)));
        if concrete_raw_data.is_some() || module_map.is_some() {
            let mut concrete_props = Properties::default();
            // Every real `MapObjectSaveData` element carries a `ConcreteModel.RawData`
            // whatever its object type, so callers that only care about `ModuleMap` still
            // get a `BaseModel` fallback: no real save produces an element without one.
            let raw_data = concrete_raw_data.unwrap_or_else(|| {
                Property::Struct(StructValue::Game(crate::ue::PalStruct::MapConcreteModel(Box::new(
                    crate::ue::games::palworld::PalMapConcreteModel {
                        instance_id: fguid(SDM_NIL),
                        model_instance_id: fguid(SDM_NIL),
                        concrete_model_type: "BaseModel".to_string(),
                        model_data: crate::ue::games::palworld::PalMapConcreteModelVariant::Unknown(
                            crate::ue::games::palworld::BaseModel {
                                trailing_bytes: vec![],
                            },
                        ),
                    },
                ))))
            });
            concrete_props.insert("RawData", raw_data);
            if let Some(modules) = module_map {
                concrete_props.insert("ModuleMap", Property::Map(modules));
            }
            object_props.insert(
                "ConcreteModel",
                Property::Struct(StructValue::Struct(concrete_props)),
            );
        }
        StructValue::Struct(object_props)
    }

    fn zero_item_and_num() -> crate::ue::games::palworld::PalItemAndNum {
        crate::ue::games::palworld::PalItemAndNum {
            item_id: crate::ue::games::palworld::PalItemId {
                static_id: String::new(),
                dynamic_id: crate::ue::games::palworld::PalDynamicId {
                    created_world_id: crate::ue::FGuid::nil(),
                    local_id_in_created_world: crate::ue::FGuid::nil(),
                },
            },
            num: 0,
        }
    }

    fn item_booth_concrete_model(private_lock_player_uid: &str, seller_uids: &[&str]) -> Property {
        use crate::ue::games::palworld::{
            PalMapConcreteModelVariant, PalMapObjectItemBoothModel, PalMapObjectItemBoothTradeInfo,
        };
        let trade_infos = seller_uids
            .iter()
            .map(|seller| PalMapObjectItemBoothTradeInfo {
                product: zero_item_and_num(),
                cost: zero_item_and_num(),
                seller_player_uid: fguid(seller),
            })
            .collect();
        Property::Struct(StructValue::Game(crate::ue::PalStruct::MapConcreteModel(Box::new(
            crate::ue::games::palworld::PalMapConcreteModel {
                instance_id: fguid("00000000-0000-0000-0000-000000000000"),
                model_instance_id: fguid("00000000-0000-0000-0000-000000000000"),
                concrete_model_type: "PalMapObjectItemBoothModel".to_string(),
                model_data: PalMapConcreteModelVariant::ItemBooth(PalMapObjectItemBoothModel {
                    leading_bytes: [0; 4],
                    private_lock_player_uid: fguid(private_lock_player_uid),
                    trade_infos,
                    trailing_bytes: [0; 20],
                }),
            },
        ))))
    }

    const SDM_GUILD: &str = "10101010-0000-0000-0000-000000000000";
    const SDM_OTHER_GUILD: &str = "20202020-0000-0000-0000-000000000000";
    const SDM_PLAYER: &str = "30303030-0000-0000-0000-000000000000";
    const SDM_OTHER_PLAYER: &str = "40404040-0000-0000-0000-000000000000";
    const SDM_NIL: &str = "00000000-0000-0000-0000-000000000000";

    #[test]
    fn should_delete_map_object_matches_on_group_id_belong_to() {
        let guild_id: uuid::Uuid = SDM_GUILD.parse().unwrap();
        let object = map_object_with_model(SDM_GUILD, SDM_NIL, None, None);
        assert!(should_delete_map_object(&object, Some(guild_id), &[]));
        let other: uuid::Uuid = SDM_OTHER_GUILD.parse().unwrap();
        assert!(!should_delete_map_object(&object, Some(other), &[]));
        // No guild_id argument at all (player-only delete) must not match on group ownership.
        assert!(!should_delete_map_object(&object, None, &[]));
    }

    #[test]
    fn should_delete_map_object_matches_on_build_player_uid() {
        let player: uuid::Uuid = SDM_PLAYER.parse().unwrap();
        let object = map_object_with_model(SDM_NIL, SDM_PLAYER, None, None);
        assert!(should_delete_map_object(&object, None, &[player]));
        let other: uuid::Uuid = SDM_OTHER_PLAYER.parse().unwrap();
        assert!(!should_delete_map_object(&object, None, &[other]));
    }

    #[test]
    fn should_delete_map_object_matches_on_item_booth_private_lock_owner() {
        let player: uuid::Uuid = SDM_PLAYER.parse().unwrap();
        let concrete = item_booth_concrete_model(SDM_PLAYER, &[]);
        let object = map_object_with_model(SDM_NIL, SDM_NIL, Some(concrete), None);
        assert!(should_delete_map_object(&object, None, &[player]));
    }

    #[test]
    fn should_delete_map_object_matches_on_item_booth_trade_seller() {
        let player: uuid::Uuid = SDM_PLAYER.parse().unwrap();
        let concrete = item_booth_concrete_model(SDM_NIL, &[SDM_OTHER_PLAYER, SDM_PLAYER]);
        let object = map_object_with_model(SDM_NIL, SDM_NIL, Some(concrete), None);
        assert!(should_delete_map_object(&object, None, &[player]));
    }

    /// A map object whose `ConcreteModel.ModuleMap` carries a `PasswordLock` recording the
    /// target player's uid, but matches nothing else, must NOT be deleted -- a lock record
    /// is access, not ownership. Pins that the omission is load-bearing.
    #[test]
    fn should_delete_map_object_never_matches_via_password_lock_module_dead_code() {
        use crate::ue::games::palworld::{
            PalMapConcreteModelModule, PalMapConcreteModelModuleData, PalPlayerLockInfo,
        };
        let player: uuid::Uuid = SDM_PLAYER.parse().unwrap();
        let password_lock_module = PalMapConcreteModelModule {
            module_type: "EPalMapObjectConcreteModelModuleType::PasswordLock".to_string(),
            data: PalMapConcreteModelModuleData::PasswordLock {
                lock_state: 0,
                password: String::new(),
                player_infos: vec![PalPlayerLockInfo {
                    player_uid: fguid(SDM_PLAYER),
                    try_failed_count: 0,
                    try_success_cache: 0,
                }],
                trailing_bytes: [0; 4],
            },
            custom_version_data: vec![],
        };
        let module_entry = MapEntry {
            key: Property::Enum("EPalMapObjectConcreteModelModuleType::PasswordLock".to_string()),
            value: Property::Struct(StructValue::Struct({
                let mut properties = Properties::default();
                properties.insert(
                    "RawData",
                    Property::Struct(StructValue::Game(crate::ue::PalStruct::MapConcreteModelModule(password_lock_module))),
                );
                properties
            })),
        };
        let object = map_object_with_model(SDM_NIL, SDM_NIL, None, Some(vec![module_entry]));

        assert!(
            !should_delete_map_object(&object, None, &[player]),
            "PasswordLock's player_infos must never be consulted"
        );
    }

    #[test]
    fn should_delete_map_object_returns_false_for_an_untyped_map_object() {
        assert!(!should_delete_map_object(
            &StructValue::Guid(crate::ue::FGuid::nil()),
            None,
            &[]
        ));
        let empty = StructValue::Struct(Properties::default());
        assert!(!should_delete_map_object(&empty, None, &[]));
    }

    const OTHER_BASE_ID: &str = "88888888-8888-8888-8888-888888888888";
    const STRUCTURE_INSTANCE_ID: &str = "a1a1a1a1-1111-2222-3333-444444444444";
    const STRUCTURE_BUILDER_ID: &str = "b2b2b2b2-1111-2222-3333-444444444444";

    fn world_level(map_objects: Vec<StructValue>) -> Save {
        let mut world_save_data = Properties::default();
        world_save_data.insert("MapObjectSaveData", Property::Array(ValueVec::Struct(map_objects)));
        let mut root_properties = Properties::default();
        root_properties.insert(
            "worldSaveData",
            Property::Struct(StructValue::Struct(world_save_data)),
        );
        minimal_save(root_properties)
    }

    fn level_with_map_object(
        base_id: &str,
        map_object_id: &str,
        translation: (f64, f64, f64),
    ) -> Save {
        let mut model = zero_map_model(SDM_NIL, STRUCTURE_BUILDER_ID);
        model.instance_id = fguid(STRUCTURE_INSTANCE_ID);
        // `concrete_model_instance_id` deliberately differs from `instance_id`:
        // reading the wrong one must be visible.
        model.concrete_model_instance_id = fguid(OTHER_BASE_ID);
        model.base_camp_id_belong_to = fguid(base_id);
        model.hp = crate::ue::games::palworld::PalMapObjectHp {
            current: 40,
            max: 100,
        };
        model.initial_transform_cache.translation = Vector {
            x: Double(translation.0),
            y: Double(translation.1),
            z: Double(translation.2),
        };
        // Three distinct scale values, so an axis swap in the reader fails.
        model.initial_transform_cache.scale = Vector {
            x: Double(2.0),
            y: Double(3.0),
            z: Double(4.0),
        };

        let mut model_props = Properties::default();
        model_props.insert(
            "RawData",
            Property::Struct(StructValue::Game(crate::ue::PalStruct::MapModel(Box::new(model)))),
        );
        let mut object_props = Properties::default();
        object_props.insert("MapObjectId", Property::Name(map_object_id.to_string()));
        object_props.insert("Model", Property::Struct(StructValue::Struct(model_props)));

        world_level(vec![StructValue::Struct(object_props)])
    }

    #[test]
    fn yaw_from_quat_reads_zero_for_identity() {
        assert_eq!(0.0, yaw_from_quat(0.0, 0.0, 0.0, 1.0));
    }

    #[test]
    fn yaw_from_quat_reads_ninety_degrees_for_quarter_turn_about_z() {
        let half = std::f64::consts::FRAC_PI_4;
        let yaw = yaw_from_quat(0.0, 0.0, half.sin(), half.cos());

        assert!((yaw - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
    }

    #[test]
    fn base_structures_returns_translation_and_scale_for_each_entry() {
        let session = SaveSession::new_for_tests(
            SaveKind::InMemory,
            level_with_map_object(BASE_ID, "PalBoxV2", (100.0, 200.0, 300.0)),
        );

        let structures = base_structures(&session, BASE_ID.parse().unwrap());

        assert_eq!(1, structures.len());
        assert_eq!(STRUCTURE_INSTANCE_ID, structures[0].instance_id);
        assert_eq!("PalBoxV2", structures[0].map_object_id);
        assert_eq!(100.0, structures[0].x);
        assert_eq!(200.0, structures[0].y);
        assert_eq!(300.0, structures[0].z);
        assert_eq!(0.0, structures[0].yaw);
        assert_eq!(2.0, structures[0].scale_x);
        assert_eq!(3.0, structures[0].scale_y);
        assert_eq!(4.0, structures[0].scale_z);
        assert_eq!(40, structures[0].hp_current);
        assert_eq!(100, structures[0].hp_max);
        assert_eq!(STRUCTURE_BUILDER_ID, structures[0].build_player_uid);
    }

    #[test]
    fn base_structures_excludes_entries_belonging_to_another_base() {
        let session = SaveSession::new_for_tests(
            SaveKind::InMemory,
            level_with_map_object(BASE_ID, "PalBoxV2", (0.0, 0.0, 0.0)),
        );

        assert!(base_structures(&session, OTHER_BASE_ID.parse().unwrap()).is_empty());
    }

    #[test]
    fn base_structures_is_empty_when_the_world_has_no_map_objects() {
        let session =
            SaveSession::new_for_tests(SaveKind::InMemory, minimal_save(Properties::default()));

        assert!(base_structures(&session, BASE_ID.parse().unwrap()).is_empty());
    }

    #[test]
    fn base_structures_skips_an_entry_whose_map_object_id_is_missing() {
        let mut model = zero_map_model(SDM_NIL, SDM_NIL);
        model.base_camp_id_belong_to = fguid(BASE_ID);
        let mut model_props = Properties::default();
        model_props.insert(
            "RawData",
            Property::Struct(StructValue::Game(crate::ue::PalStruct::MapModel(Box::new(model)))),
        );
        let mut object_props = Properties::default();
        object_props.insert("Model", Property::Struct(StructValue::Struct(model_props)));
        let session = SaveSession::new_for_tests(
            SaveKind::InMemory,
            world_level(vec![StructValue::Struct(object_props)]),
        );

        assert!(base_structures(&session, BASE_ID.parse().unwrap()).is_empty());
    }

    use crate::ue::games::palworld::PalCharacterData;

    const WRONG_GUILD_ID: &str = "99999999-9999-9999-9999-999999999999";
    const STRANGER_ID: &str = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa";
    const PAL_INSTANCE_ID: &str = "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb";
    const PLAYER_INSTANCE_ID: &str = "cccccccc-cccc-cccc-cccc-cccccccccccc";

    fn character_entry(
        instance_id: &str,
        save_parameter: Properties,
        group_id: crate::ue::FGuid,
    ) -> UMapEntry {
        let mut key_properties = Properties::default();
        key_properties.insert("PlayerUId", guid_property(SDM_NIL));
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
        UMapEntry {
            key: Property::Struct(StructValue::Struct(key_properties)),
            value: Property::Struct(StructValue::Struct(value_properties)),
        }
    }

    fn pal_save_parameter(owner: Option<&str>, container: Option<&str>) -> Properties {
        let mut save_parameter = match container {
            Some(container_id) => {
                slot_save_parameter("SlotId", container_id.parse().expect("a valid uuid"))
            }
            None => Properties::default(),
        };
        save_parameter.insert("CharacterID", crate::props::name_property("SheepBall"));
        if let Some(owner_uid) = owner {
            save_parameter.insert(
                "OwnerPlayerUId",
                crate::props::guid_property(owner_uid.parse().expect("a valid uuid")),
            );
        }
        save_parameter
    }

    fn player_entry(group_id: crate::ue::FGuid) -> UMapEntry {
        let mut save_parameter = Properties::default();
        save_parameter.insert("IsPlayer", crate::props::bool_property(true));
        character_entry(PLAYER_INSTANCE_ID, save_parameter, group_id)
    }

    fn session_with_world(
        group_entries: Vec<UMapEntry>,
        character_entries: Vec<UMapEntry>,
        base_camp_entries: Vec<UMapEntry>,
    ) -> SaveSession {
        let mut world_save_data = Properties::default();
        world_save_data.insert("GroupSaveDataMap", Property::Map(group_entries));
        world_save_data.insert(
            "CharacterSaveParameterMap",
            Property::Map(character_entries),
        );
        world_save_data.insert("BaseCampSaveData", Property::Map(base_camp_entries));
        let mut root_properties = Properties::default();
        root_properties.insert(
            "worldSaveData",
            Property::Struct(StructValue::Struct(world_save_data)),
        );
        SaveSession::new_for_tests(SaveKind::InMemory, minimal_save(root_properties))
    }

    fn guild_owning_the_player() -> UMapEntry {
        let tail = guild_tail::pre_update_guild(
            3,
            "The Guild",
            PLAYER_ID.parse().expect("a valid uuid"),
            &[(PLAYER_ID.parse().expect("a valid uuid"), 0, "Tester")],
        );
        guild_group_entry(GUILD_ID, tail)
    }

    /// A pal owned by a guild member, pointed at the wrong guild, next to a player
    /// entry pointed at the same wrong guild: only the pal may move.
    fn session_with_a_misfiled_pal() -> SaveSession {
        session_with_world(
            vec![guild_owning_the_player()],
            vec![
                player_entry(fguid(WRONG_GUILD_ID)),
                character_entry(
                    PAL_INSTANCE_ID,
                    pal_save_parameter(Some(PLAYER_ID), None),
                    fguid(WRONG_GUILD_ID),
                ),
            ],
            Vec::new(),
        )
    }

    fn pal_group_id(session: &SaveSession) -> crate::ue::FGuid {
        let entries = world::character_map(&session.level).expect("character map");
        let entry = entries
            .iter()
            .find(|entry| !world::entry_is_player(entry))
            .expect("a pal");
        world::entry_character_data(entry).expect("character data").group_id
    }

    #[test]
    fn rebuild_guild_membership_moves_a_pal_to_its_owner_s_guild() {
        let mut session = session_with_a_misfiled_pal();

        let (reassigned, unresolved) =
            rebuild_guild_membership(&mut session).expect("rebuild");

        assert_eq!(reassigned, 1);
        assert_eq!(unresolved, 0);
        assert_eq!(pal_group_id(&session), fguid(GUILD_ID));

        let entries = world::character_map(&session.level).expect("character map");
        let player = entries
            .iter()
            .find(|entry| world::entry_is_player(entry))
            .expect("a player");
        assert_eq!(
            world::entry_character_data(player).expect("character data").group_id,
            fguid(WRONG_GUILD_ID),
            "a player entry is never a rebuild target"
        );
    }

    #[test]
    fn rebuild_guild_membership_leaves_an_unresolvable_pal_exactly_as_it_was() {
        let mut session = session_with_world(
            vec![guild_owning_the_player()],
            vec![character_entry(
                PAL_INSTANCE_ID,
                pal_save_parameter(Some(STRANGER_ID), Some(CONTAINER_ID)),
                fguid(WRONG_GUILD_ID),
            )],
            Vec::new(),
        );
        let before = pal_group_id(&session);

        let (reassigned, unresolved) =
            rebuild_guild_membership(&mut session).expect("rebuild");

        assert_eq!(reassigned, 0);
        assert_eq!(unresolved, 1, "the pal must be counted, not silently passed over");
        assert_eq!(
            pal_group_id(&session),
            before,
            "an unresolvable pal must never be orphaned or moved"
        );
    }

    #[test]
    fn rebuild_guild_membership_uses_the_base_container_when_a_pal_has_no_owner() {
        let mut session = session_with_world(
            vec![guild_owning_the_player()],
            vec![character_entry(
                PAL_INSTANCE_ID,
                pal_save_parameter(None, Some(CONTAINER_ID)),
                crate::ue::FGuid::nil(),
            )],
            vec![base_camp_entry(BASE_ID, GUILD_ID, CONTAINER_ID)],
        );

        let (reassigned, unresolved) =
            rebuild_guild_membership(&mut session).expect("rebuild");

        assert_eq!(unresolved, 0, "a base worker resolves through its worker container");
        assert_eq!(reassigned, 1);
        assert_eq!(pal_group_id(&session), fguid(GUILD_ID));
    }

    /// The owning player's guild outranks the base whose container holds the pal.
    #[test]
    fn rebuild_guild_membership_prefers_the_owner_over_the_holding_base() {
        let mut session = session_with_world(
            vec![guild_owning_the_player()],
            vec![character_entry(
                PAL_INSTANCE_ID,
                pal_save_parameter(Some(PLAYER_ID), Some(CONTAINER_ID)),
                crate::ue::FGuid::nil(),
            )],
            vec![base_camp_entry(BASE_ID, WRONG_GUILD_ID, CONTAINER_ID)],
        );

        let (reassigned, _) = rebuild_guild_membership(&mut session).expect("rebuild");

        assert_eq!(reassigned, 1);
        assert_eq!(pal_group_id(&session), fguid(GUILD_ID));
    }

    #[test]
    fn rebuild_guild_membership_is_idempotent() {
        let mut session = session_with_a_misfiled_pal();

        let (first, _) = rebuild_guild_membership(&mut session).expect("rebuild");
        assert_eq!(first, 1, "the fixture must move on the first pass, or nothing is proven");
        let (second, _) = rebuild_guild_membership(&mut session).expect("rebuild");

        assert_eq!(second, 0, "a correct save must not be rewritten, {first} changed on the first pass");
    }

    #[test]
    fn count_guild_membership_changes_predicts_the_rebuild_without_writing() {
        let mut session = session_with_a_misfiled_pal();
        let before = pal_group_id(&session);

        let predicted = count_guild_membership_changes(&mut session).expect("count");

        assert_eq!(predicted, (1, 0));
        assert_eq!(pal_group_id(&session), before, "counting must write nothing");

        let actual = rebuild_guild_membership(&mut session).expect("rebuild");
        assert_eq!(predicted, actual, "a dry run must predict exactly what the write does");

        assert_eq!(
            count_guild_membership_changes(&mut session).expect("count"),
            (0, 0),
            "the prediction must converge with the write"
        );
    }

    #[test]
    fn count_guild_membership_changes_predicts_an_unresolvable_pal_too() {
        let mut session = session_with_world(
            vec![guild_owning_the_player()],
            vec![
                character_entry(
                    PAL_INSTANCE_ID,
                    pal_save_parameter(Some(PLAYER_ID), None),
                    fguid(WRONG_GUILD_ID),
                ),
                character_entry(
                    STRANGER_ID,
                    pal_save_parameter(Some(STRANGER_ID), None),
                    fguid(WRONG_GUILD_ID),
                ),
            ],
            Vec::new(),
        );

        assert_eq!(
            count_guild_membership_changes(&mut session).expect("count"),
            (1, 1)
        );
        assert_eq!(rebuild_guild_membership(&mut session).expect("rebuild"), (1, 1));
    }

    fn guild_group_keyed(guild_id: &str) -> UMapEntry {
        let tail = guild_tail::pre_update_guild(
            1,
            "Nameless",
            PLAYER_ID.parse().expect("a valid uuid"),
            &[(PLAYER_ID.parse().expect("a valid uuid"), 0, "Tester")],
        );
        guild_group_entry(guild_id, tail)
    }

    /// A base camp detached from its guild carries the nil guid, and writing that back is
    /// orphaning: the next cleanup run deletes the pal.
    #[test]
    fn rebuild_guild_membership_never_writes_a_nil_guild_from_a_detached_base() {
        let mut session = session_with_world(
            vec![guild_owning_the_player()],
            vec![character_entry(
                PAL_INSTANCE_ID,
                pal_save_parameter(None, Some(CONTAINER_ID)),
                fguid(WRONG_GUILD_ID),
            )],
            vec![base_camp_entry(BASE_ID, SDM_NIL, CONTAINER_ID)],
        );

        let (reassigned, unresolved) =
            rebuild_guild_membership(&mut session).expect("rebuild");

        assert_eq!(
            pal_group_id(&session),
            fguid(WRONG_GUILD_ID),
            "a nil guid is orphaning, never a guild to reassign a pal to"
        );
        assert_eq!(unresolved, 1, "a base belonging to no guild resolves to nothing");
        assert_eq!(reassigned, 0);
    }

    /// The same hole through the other source: a guild group keyed by the nil guid maps
    /// its members to nil, so a pal owned by one must not follow it there.
    #[test]
    fn rebuild_guild_membership_never_writes_a_nil_guild_from_a_nil_keyed_guild_group() {
        let mut session = session_with_world(
            vec![guild_group_keyed(SDM_NIL)],
            vec![character_entry(
                PAL_INSTANCE_ID,
                pal_save_parameter(Some(PLAYER_ID), None),
                fguid(WRONG_GUILD_ID),
            )],
            Vec::new(),
        );

        let (reassigned, unresolved) =
            rebuild_guild_membership(&mut session).expect("rebuild");

        assert_eq!(
            pal_group_id(&session),
            fguid(WRONG_GUILD_ID),
            "a nil guid is orphaning, never a guild to reassign a pal to"
        );
        assert_eq!(unresolved, 1);
        assert_eq!(reassigned, 0);
    }

    /// A nil first source is a failed source, not an answer, so the holding base still
    /// gets its turn rather than the pal going straight to `unresolved`.
    #[test]
    fn rebuild_guild_membership_falls_through_to_the_base_when_the_owners_guild_is_nil() {
        let mut session = session_with_world(
            vec![guild_group_keyed(SDM_NIL)],
            vec![character_entry(
                PAL_INSTANCE_ID,
                pal_save_parameter(Some(PLAYER_ID), Some(CONTAINER_ID)),
                crate::ue::FGuid::nil(),
            )],
            vec![base_camp_entry(BASE_ID, GUILD_ID, CONTAINER_ID)],
        );

        let (reassigned, unresolved) =
            rebuild_guild_membership(&mut session).expect("rebuild");

        assert_eq!(unresolved, 0);
        assert_eq!(reassigned, 1);
        assert_eq!(pal_group_id(&session), fguid(GUILD_ID));
    }
}
