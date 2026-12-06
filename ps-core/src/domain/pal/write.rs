use super::*;
use crate::ue::ValueVec;

/// Every marker `heal_save_parameter` clears. A superset of `SICK_MARKERS`,
/// which is the narrower set that makes a pal *report* as sick.
const PAL_SICK_TYPES: [&str; 5] = [
    "PalReviveTimer",
    "PhysicalHealth",
    "WorkerSick",
    "HungerType",
    "SanityValue",
];

/// Sets `name`, or removes it entirely when `None` -- a pal property at its
/// default value is absent from the save, not written as zero.
fn set_or_remove(save_parameter: &mut Properties, name: &str, property: Option<Property>) {
    match property {
        Some(value) => {
            save_parameter.insert(name, value);
        }
        None => {
            save_parameter.0.shift_remove(&PropertyKey::from(name));
        }
    }
}

/// A recognized species' `max_full_stomach`, else the flat 300.0 default.
pub fn max_stomach_for(character_id: &str, game_data: &GameData) -> f64 {
    let keys = known_pal_keys(game_data);
    let pal_key = format_character_key(character_id, keys);
    pal_data_for(&pal_key, game_data)
        .and_then(|pal_data| pal_data.pointer("/max_full_stomach"))
        .and_then(|value| value.as_f64())
        .unwrap_or(300.0)
}

pub fn heal_save_parameter(
    save_parameter: &mut Properties,
    character_id: &str,
    game_data: &GameData,
) {
    for marker in PAL_SICK_TYPES {
        save_parameter.0.shift_remove(&PropertyKey::from(marker));
    }
    save_parameter.insert("SanityValue", props::float_property(100.0));
    save_parameter.insert(
        "FullStomach",
        props::float_property(max_stomach_for(character_id, game_data) as f32),
    );
}

/// Applies every writable field of `dto` onto an existing pal/player `SaveParameter` bag.
///
/// - `group_id` is NOT applied: it lives in `PalCharacterData`, a sibling of
///   `SaveParameter` this signature cannot reach. Callers owning the whole `MapEntry`
///   must write it themselves.
/// - `dto.is_boss` is never read. It is caller-supplied and can be stale (echoed back
///   after `character_id` changed), which would wrongly re-add the `BOSS_` prefix.
///   Boss-ness is re-derived below from `character_id` and `is_lucky`.
/// - Byte- and i32-width fields are saturated, never wrapped: a wrapped value would
///   silently corrupt the save.
pub fn apply_pal_dto(
    save_parameter: &mut Properties,
    dto: &crate::dto::pal::PalDto,
    is_dps: bool,
    game_data: &GameData,
) {
    if let Some(owner_uid) = dto.owner_uid {
        save_parameter.insert("OwnerPlayerUId", props::guid_property(owner_uid));
    }
    save_parameter.insert("CharacterID", props::name_property(&dto.character_id));

    // `is_lucky: None` means "leave IsRarePal untouched", not "false".
    if let Some(is_lucky) = dto.is_lucky {
        if is_lucky {
            save_parameter.insert("IsRarePal", props::bool_property(true));
        } else {
            save_parameter
                .0
                .shift_remove(&PropertyKey::from("IsRarePal"));
        }
    }

    if let Some(is_awakened) = dto.is_awakened {
        set_or_remove(
            save_parameter,
            "bIsAwakening",
            is_awakened.then(|| props::bool_property(true)),
        );
    }
    if let Some(is_imported) = dto.is_imported {
        set_or_remove(
            save_parameter,
            "bImportedCharacter",
            is_imported.then(|| props::bool_property(true)),
        );
    }

    save_parameter.insert("Gender", props::enum_property(&dto.gender.prefixed()));

    // Soul-upgrade ranks are absent from the save at 0, not written as 0.
    for (name, value) in [
        ("Rank_HP", dto.rank_hp),
        ("Rank_Attack", dto.rank_attack),
        ("Rank_Defence", dto.rank_defense),
        ("Rank_CraftSpeed", dto.rank_craftspeed),
    ] {
        set_or_remove(
            save_parameter,
            name,
            (value != 0).then(|| props::byte_property(value.clamp(0, 255) as u8)),
        );
    }

    save_parameter.insert(
        "Talent_HP",
        props::byte_property(dto.talent_hp.clamp(0, 255) as u8),
    );
    save_parameter.insert(
        "Talent_Shot",
        props::byte_property(dto.talent_shot.clamp(0, 255) as u8),
    );
    save_parameter.insert(
        "Talent_Defense",
        props::byte_property(dto.talent_defense.clamp(0, 255) as u8),
    );

    set_or_remove(
        save_parameter,
        "Rank",
        (dto.rank != 0).then(|| props::byte_property(dto.rank.clamp(0, 255) as u8)),
    );
    // Level 1 is the default and is stored as an absent property.
    set_or_remove(
        save_parameter,
        "Level",
        (dto.level > 1).then(|| props::byte_property(dto.level.clamp(0, 255) as u8)),
    );
    set_or_remove(
        save_parameter,
        "Exp",
        (dto.exp != 0).then(|| props::int64_property(dto.exp)),
    );

    if let Some(nickname) = &dto.nickname {
        save_parameter.insert("NickName", props::str_property(nickname));
    }
    if is_dps {
        if let Some(filtered) = &dto.filtered_nickname {
            save_parameter.insert("FilteredNickName", props::str_property(filtered));
        }
    }

    // Overwritten again by heal() below for non-DPS pals.
    save_parameter.insert("FullStomach", props::float_property(dto.stomach as f32));

    // Storage moves are SlotIndex-only: `dto.storage_id` is inert, a pal's ContainerId is
    // never reassigned here (that goes through `move_pal`). Real saves spell the key
    // "SlotId" but pals this module creates spell it "SlotID", so both are accepted.
    let slot_key = if save_parameter.0.contains_key(&PropertyKey::from("SlotID")) {
        "SlotID"
    } else {
        "SlotId"
    };
    if let Some(slot_struct) = save_parameter
        .0
        .get_mut(&PropertyKey::from(slot_key))
        .and_then(props::struct_props_mut)
    {
        slot_struct.insert(
            "SlotIndex",
            props::int_property(dto.storage_slot.clamp(i32::MIN as i64, i32::MAX as i64) as i32),
        );
    }

    set_or_remove(
        save_parameter,
        "MasteredWaza",
        (!dto.learned_skills.is_empty())
            .then(|| props::enum_array_property(dto.learned_skills.clone())),
    );
    save_parameter.insert(
        "EquipWaza",
        props::enum_array_property(dto.active_skills.clone()),
    );
    save_parameter.insert(
        "PassiveSkillList",
        props::name_array_property(dto.passive_skills.clone()),
    );

    // Overwritten again by heal() below for non-DPS pals.
    save_parameter.insert("SanityValue", props::float_property(dto.sanity as f32));

    // Zero-rank and unrecognized work-suitability keys are dropped: an unknown
    // `EPalWorkSuitability::` variant must never reach the save.
    let non_zero_known: Vec<(&String, &i64)> = dto
        .work_suitability
        .iter()
        .filter(|(name, rank)| **rank != 0 && WORK_SUITABILITIES.contains(&name.as_str()))
        .collect();
    // Remove-then-append, not in-place insert: the property must end up at the
    // END of the bag. An `IndexMap` insert would keep its original position and
    // change the byte layout of the resaved file.
    save_parameter
        .0
        .shift_remove(&PropertyKey::from("GotWorkSuitabilityAddRankList"));
    if !non_zero_known.is_empty() {
        let mut rank_structs = Vec::new();
        for (work_name, rank) in non_zero_known {
            let mut rank_props = Properties::default();
            rank_props.insert(
                "WorkSuitability",
                props::enum_property(&format!("EPalWorkSuitability::{work_name}")),
            );
            rank_props.insert("Rank", props::int_property(*rank as i32));
            rank_structs.push(StructValue::Struct(rank_props));
        }
        save_parameter.insert(
            "GotWorkSuitabilityAddRankList",
            Property::Array(ValueVec::Struct(rank_structs)),
        );
    }

    save_parameter.insert(
        "FriendshipPoint",
        props::int_property(dto.friendship_point.clamp(i32::MIN as i64, i32::MAX as i64) as i32),
    );

    // Hp is always recomputed from the state just written, so `dto.hp` never survives this
    // call. `IsRarePal` is read back off the save rather than the DTO: `is_lucky: None`
    // leaves the save's flag in place, and the boost multiplier must reflect that flag.
    let current_is_lucky = param(save_parameter, "IsRarePal")
        .and_then(props::as_bool)
        .unwrap_or(false);
    let current_is_awakened = param(save_parameter, "bIsAwakening")
        .and_then(props::as_bool)
        .unwrap_or(false);
    let boosted = dto.character_id.to_uppercase().starts_with("BOSS_") || current_is_lucky;
    let max_hp = max_hp_for(dto, boosted, current_is_awakened, game_data);
    save_parameter.insert("Hp", props::fixed_point64_property(max_hp));
    // Drop the older "HP" spelling: it is now redundant with the "Hp" written
    // above, and leaving both would let the stale one win on the next read.
    save_parameter.0.shift_remove(&PropertyKey::from("HP"));
    if !is_dps {
        heal_save_parameter(save_parameter, &dto.character_id, game_data);
    }

    // Case-insensitive, because every other read of this prefix is: testing it
    // exactly here would see `Boss_Foxparks` as unprefixed and prepend a second
    // prefix. Taking a prefix off is the caller's job -- it hands us an already
    // stripped `character_id` -- so there is no removal branch to pair with this.
    let current_id = dto.character_id.clone();
    let has_boss_prefix = current_id
        .get(..5)
        .is_some_and(|p| p.eq_ignore_ascii_case("BOSS_"));
    if !has_boss_prefix && dto.is_lucky.unwrap_or(false) {
        save_parameter.insert(
            "CharacterID",
            props::name_property(&format!("BOSS_{current_id}")),
        );
    }
}

/// Status keys as the save spells them (Japanese); includes capture rate.
pub const STATUS_NAMES: [&str; 6] = [
    "最大HP",
    "最大SP",
    "攻撃力",
    "所持重量",
    "捕獲率",
    "作業速度",
];
/// Same as `STATUS_NAMES` without capture rate.
pub const EX_STATUS_NAMES: [&str; 5] = ["最大HP", "最大SP", "攻撃力", "所持重量", "作業速度"];

pub(crate) fn status_point_structs(names: &[&str]) -> Property {
    let mut values = Vec::new();
    for status_name in names {
        let mut status_props = Properties::default();
        status_props.insert("StatusName", props::name_property(status_name));
        status_props.insert("StatusPoint", props::int_property(0));
        values.push(StructValue::Struct(status_props));
    }
    Property::Array(ValueVec::Struct(values))
}

/// `OwnedTime` for a freshly created pal: a fixed UE tick count, not "now".
/// `uesave`'s `StructValue::DateTime` is a bare `u64` of ticks, so a wrong
/// value here compiles fine and silently writes a bogus "owned since" date.
const PAL_OWNED_TIME_TICKS: u64 = 638_486_453_957_560_000;

/// Opaque UE custom-version-guid metadata. Every real character-map entry
/// carries this as a sibling of `RawData`, so a new pal entry must too.
const CUSTOM_VERSION_DATA: [u8; 24] = [
    1, 0, 0, 0, 108, 246, 252, 15, 153, 72, 144, 17, 248, 156, 96, 177, 94, 71, 70, 74, 1, 0, 0, 0,
];

/// Builds a complete `CharacterSaveParameterMap` entry for a freshly created pal. The
/// caller must insert it into the map and call `ensure_pal_property_schemas`.
#[allow(clippy::too_many_arguments)]
pub fn new_pal_entry(
    character_id: &str,
    instance_id: uuid::Uuid,
    owner_uid: uuid::Uuid,
    container_id: uuid::Uuid,
    slot_index: i32,
    group_id: Option<uuid::Uuid>,
    nickname: &str,
    game_data: &GameData,
) -> MapEntry {
    let mut save_parameter = Properties::default();
    save_parameter.insert("CharacterID", props::name_property(character_id));
    save_parameter.insert("Gender", props::enum_property("EPalGenderType::Female"));
    save_parameter.insert("Level", props::byte_property(1));
    save_parameter.insert("Exp", props::int64_property(0));
    save_parameter.insert("NickName", props::str_property(nickname));
    save_parameter.insert("EquipWaza", props::enum_array_property(vec![]));
    save_parameter.insert("MasteredWaza", props::enum_array_property(vec![]));
    // Placeholder HP for a brand-new pal; real saves spell this key "Hp".
    save_parameter.insert("Hp", props::fixed_point64_property(545_000));
    save_parameter.insert("Talent_HP", props::byte_property(50));
    save_parameter.insert("Talent_Shot", props::byte_property(50));
    save_parameter.insert("Talent_Defense", props::byte_property(50));
    // A new pal starts with a full stomach, which is species-specific.
    save_parameter.insert(
        "FullStomach",
        props::float_property(max_stomach_for(character_id, game_data) as f32),
    );
    save_parameter.insert("PassiveSkillList", props::name_array_property(vec![]));
    save_parameter.insert(
        "OwnedTime",
        Property::Struct(StructValue::DateTime(PAL_OWNED_TIME_TICKS)),
    );
    save_parameter.insert("OwnerPlayerUId", props::guid_property(owner_uid));
    save_parameter.insert(
        "OldOwnerPlayerUIds",
        Property::Array(ValueVec::Struct(vec![StructValue::Guid(
            props::uuid_to_guid(owner_uid),
        )])),
    );

    let mut container_struct = Properties::default();
    container_struct.insert("ID", props::guid_property(container_id));
    let mut slot_struct = Properties::default();
    slot_struct.insert(
        "ContainerId",
        Property::Struct(StructValue::Struct(container_struct)),
    );
    slot_struct.insert("SlotIndex", props::int_property(slot_index));
    // All-caps "SlotID"; readers check this spelling before "SlotId".
    save_parameter.insert("SlotID", Property::Struct(StructValue::Struct(slot_struct)));

    save_parameter.insert("GotStatusPointList", status_point_structs(&STATUS_NAMES));
    save_parameter.insert(
        "GotExStatusPointList",
        status_point_structs(&EX_STATUS_NAMES),
    );
    save_parameter.insert(
        "LastJumpedLocation",
        Property::Struct(StructValue::Vector(crate::ue::Vector {
            x: crate::ue::Double(0.0),
            y: crate::ue::Double(0.0),
            z: crate::ue::Double(7088.5),
        })),
    );

    let mut object_props = Properties::default();
    object_props.insert(
        "SaveParameter",
        Property::Struct(StructValue::Struct(save_parameter)),
    );

    let character_data = crate::ue::games::palworld::PalCharacterData {
        object: object_props,
        unknown_bytes: [0, 0, 0, 0],
        group_id: props::uuid_to_guid(group_id.unwrap_or(props::EMPTY_UUID)),
        trailing_bytes: [0, 0, 0, 0],
    };

    let mut key_props = Properties::default();
    key_props.insert("PlayerUId", props::guid_property(props::EMPTY_UUID));
    key_props.insert("InstanceId", props::guid_property(instance_id));
    key_props.insert("DebugName", props::str_property(""));

    let mut value_props = Properties::default();
    value_props.insert(
        "RawData",
        Property::Struct(StructValue::Game(crate::ue::PalStruct::CharacterData(
            character_data,
        ))),
    );
    value_props.insert(
        "CustomVersionData",
        Property::Array(ValueVec::Byte(crate::ue::ByteArray::Byte(
            CUSTOM_VERSION_DATA.to_vec(),
        ))),
    );

    MapEntry {
        key: Property::Struct(StructValue::Struct(key_props)),
        value: Property::Struct(StructValue::Struct(value_props)),
    }
}

pub const LEVEL_SAVE_PARAMETER_PREFIX: &str =
    "worldSaveData.CharacterSaveParameterMap.RawData.SaveParameter";
/// `_dps.sav` and `GlobalPalStorage.sav` share one slot layout.
pub const SLOT_SAVE_PARAMETER_PREFIX: &str = "SaveParameterArray.SaveParameter";

/// Every `SaveParameter` property this app can write, with the tag `uesave` records for it.
///
/// A property at its default value is absent from a Palworld save, and `uesave` schemas
/// only what it read, so a write must not depend on what the file happened to carry:
/// every name is registered up front rather than discovered.
///
/// `IsRarePal`/`IsPlayer` are `Other(BoolProperty)` because `PropertyTagDataPartial` has no
/// `Bool`. Nested struct leaves are paths of their own (`Hp` is not enough -- `Hp.Value`
/// too), as are array element fields, which no save records while the array is empty.
pub(crate) fn save_parameter_schemas() -> Vec<(String, crate::ue::PropertyTagDataPartial)> {
    use crate::ue::{PropertyTagDataPartial as Data, PropertyType, StructType};

    let byte = || Data::Byte(None);
    let other = |t: PropertyType| Data::Other(t);
    // Resolve the name the way the READER does rather than hand-picking a `StructType`:
    // a Palworld game struct becomes a `StructType::Game`, anything else a plain named
    // struct. Guessing wrong makes uesave write the payload with the wrong codec.
    let named_struct = |name: &str| Data::Struct {
        struct_type: crate::ue::struct_type_for(name),
        id: crate::ue::FGuid::nil(),
    };
    let plain_struct = |struct_type: StructType| Data::Struct {
        struct_type,
        id: crate::ue::FGuid::nil(),
    };
    let struct_array = |name: &str| Data::Array(Box::new(named_struct(name)));

    let mut entries: Vec<(String, Data)> = vec![
        ("CharacterID".into(), other(PropertyType::NameProperty)),
        ("Gender".into(), Data::Enum("EPalGenderType".into(), None)),
        ("IsRarePal".into(), other(PropertyType::BoolProperty)),
        ("bIsAwakening".into(), other(PropertyType::BoolProperty)),
        (
            "bImportedCharacter".into(),
            other(PropertyType::BoolProperty),
        ),
        ("IsPlayer".into(), other(PropertyType::BoolProperty)),
        ("Level".into(), byte()),
        ("Rank".into(), byte()),
        ("Rank_HP".into(), byte()),
        ("Rank_Attack".into(), byte()),
        ("Rank_Defence".into(), byte()),
        ("Rank_CraftSpeed".into(), byte()),
        ("Talent_HP".into(), byte()),
        ("Talent_Shot".into(), byte()),
        ("Talent_Defense".into(), byte()),
        ("Exp".into(), other(PropertyType::Int64Property)),
        ("FriendshipPoint".into(), other(PropertyType::IntProperty)),
        ("SanityValue".into(), other(PropertyType::FloatProperty)),
        ("FullStomach".into(), other(PropertyType::FloatProperty)),
        ("NickName".into(), other(PropertyType::StrProperty)),
        ("FilteredNickName".into(), other(PropertyType::StrProperty)),
        // Written as "Hp" on every path, even on a save that spells it "HP".
        ("Hp".into(), named_struct("FixedPoint64")),
        ("Hp.Value".into(), other(PropertyType::Int64Property)),
        ("OwnedTime".into(), plain_struct(StructType::DateTime)),
        ("OwnerPlayerUId".into(), plain_struct(StructType::Guid)),
        (
            "OldOwnerPlayerUIds".into(),
            Data::Array(Box::new(plain_struct(StructType::Guid))),
        ),
        (
            "LastJumpedLocation".into(),
            plain_struct(StructType::Vector),
        ),
        (
            "EquipWaza".into(),
            Data::Array(Box::new(Data::Enum(String::new(), None))),
        ),
        (
            "MasteredWaza".into(),
            Data::Array(Box::new(Data::Enum(String::new(), None))),
        ),
        (
            "PassiveSkillList".into(),
            Data::Array(Box::new(other(PropertyType::NameProperty))),
        ),
        (
            "GotWorkSuitabilityAddRankList".into(),
            struct_array("PalWorkSuitabilityInfo"),
        ),
        (
            "GotWorkSuitabilityAddRankList.WorkSuitability".into(),
            Data::Enum("EPalWorkSuitability".into(), None),
        ),
        (
            "GotWorkSuitabilityAddRankList.Rank".into(),
            other(PropertyType::IntProperty),
        ),
        // An egg's SaveParameter carries this; a pal's may not.
        (
            "FoodRegeneEffectInfo".into(),
            named_struct("PalFoodRegeneInfo"),
        ),
        (
            "FoodRegeneEffectInfo.EffectTime".into(),
            other(PropertyType::IntProperty),
        ),
    ];

    // Both lists share the element struct; their rows are created from scratch.
    for list in ["GotStatusPointList", "GotExStatusPointList"] {
        entries.push((list.into(), struct_array("PalGotStatusPoint")));
        entries.push((
            format!("{list}.StatusName"),
            other(PropertyType::NameProperty),
        ));
        entries.push((
            format!("{list}.StatusPoint"),
            other(PropertyType::IntProperty),
        ));
    }

    // Real saves spell the slot key "SlotId"; `new_pal_entry` writes "SlotID".
    for slot in ["SlotId", "SlotID"] {
        entries.push((slot.into(), named_struct("PalCharacterSlotId")));
        entries.push((
            format!("{slot}.ContainerId"),
            named_struct("PalContainerId"),
        ));
        entries.push((
            format!("{slot}.ContainerId.ID"),
            plain_struct(StructType::Guid),
        ));
        entries.push((
            format!("{slot}.SlotIndex"),
            other(PropertyType::IntProperty),
        ));
    }

    entries
}

/// Never overwrites a tag the real save recorded, so a file keeps its own on-disk shape.
pub fn ensure_save_parameter_schemas(save: &mut crate::ue::Save, prefix: &str) {
    for (name, data) in save_parameter_schemas() {
        props::ensure_schema(
            save,
            format!("{prefix}.{name}"),
            crate::ue::PropertyTagPartial { id: None, data },
        );
    }
}

pub fn ensure_pal_property_schemas(level: &mut crate::ue::Save) {
    ensure_save_parameter_schemas(level, LEVEL_SAVE_PARAMETER_PREFIX);
}

pub fn ensure_slot_pal_schemas(save: &mut crate::ue::Save) {
    ensure_save_parameter_schemas(save, SLOT_SAVE_PARAMETER_PREFIX);
}
