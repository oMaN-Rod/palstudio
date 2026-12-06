use super::*;
use crate::domain::world;
use crate::dto::container::DynamicItemDto;
use crate::dto::pal::PalGender;
use crate::error::CoreError;
use crate::gamedata::GameData;
use crate::props;
use crate::session::SaveSession;
use crate::ue::{ByteArray, Properties, Property, PropertyKey, StructValue, ValueVec};

/// `CustomVersionData` for a freshly created weapon/armor dynamic item.
const DYNAMIC_ITEM_WEAPON_ARMOR_CUSTOM_VERSION_DATA: [u8; 24] = [
    1, 0, 0, 0, 56, 11, 0, 222, 73, 73, 215, 206, 151, 223, 45, 153, 192, 193, 195, 105, 1, 0, 0, 0,
];
/// `CustomVersionData` for a freshly created egg dynamic item — a second GUID
/// entry longer than the weapon/armor payload.
const DYNAMIC_ITEM_EGG_CUSTOM_VERSION_DATA: [u8; 44] = [
    2, 0, 0, 0, 56, 11, 0, 222, 73, 73, 215, 206, 151, 223, 45, 153, 192, 193, 195, 105, 1, 0, 0,
    0, 108, 246, 252, 15, 153, 72, 144, 17, 248, 156, 96, 177, 94, 71, 70, 74, 1, 0, 0, 0,
];

/// Removes the `DynamicItemSaveData` entry at `local_id`. Invalidates `dynamic_item_index`
/// immediately, never deferred: the removal shifts every later entry's position, so a
/// further lookup in the same caller must not resolve through the now-stale index.
pub(crate) fn remove_dynamic_item(
    session: &mut SaveSession,
    local_id: uuid::Uuid,
) -> Result<(), CoreError> {
    if session.caches.dynamic_item_index.is_none() {
        session.caches.dynamic_item_index = Some(world::build_dynamic_item_index(&session.level));
    }
    let Some(position) = session
        .caches
        .dynamic_item_index
        .as_ref()
        .expect("just built")
        .get(&local_id)
        .copied()
    else {
        return Ok(());
    };
    let values = world::dynamic_item_values_mut(&mut session.level)?;
    if position < values.len() {
        values.remove(position);
    }
    session.caches.dynamic_item_index = None;
    Ok(())
}

pub(crate) fn remove_dynamic_items(
    session: &mut SaveSession,
    local_ids: &[uuid::Uuid],
) -> Result<(), CoreError> {
    if local_ids.is_empty() {
        return Ok(());
    }
    let wanted: std::collections::HashSet<uuid::Uuid> = local_ids.iter().copied().collect();
    let values = world::dynamic_item_values_mut(&mut session.level)?;
    values.retain(|value| {
        let StructValue::Struct(item_props) = value else {
            return true;
        };
        let Some(Property::Struct(StructValue::Game(crate::ue::PalStruct::DynamicItem(
            dynamic_item,
        )))) = props::get(item_props, &["RawData"])
        else {
            return true;
        };
        !wanted.contains(&props::guid_to_uuid(
            &dynamic_item.id.local_id_in_created_world,
        ))
    });
    session.caches.dynamic_item_index = None;
    Ok(())
}

fn existing_item_type(
    values: &[StructValue],
    position: usize,
) -> Option<&crate::ue::games::palworld::PalDynamicItemType<crate::ue::Arch>> {
    let StructValue::Struct(item_props) = values.get(position)? else {
        return None;
    };
    match item_props.0.get(&PropertyKey::from("RawData")) {
        Some(Property::Struct(StructValue::Game(crate::ue::PalStruct::DynamicItem(existing)))) => {
            Some(&existing.item_type)
        }
        _ => None,
    }
}

/// Builds the `{"SaveParameter": {...}}` bag an egg dynamic item's `object`
/// field carries. `Hp` 545000 / `FullStomach` 400.0 are the game's own egg
/// defaults, deliberately different from a hatched pal's (545000 / 300.0).
fn build_egg_save_parameter(dto: &DynamicItemDto) -> Properties {
    let mut save_parameter = Properties::default();
    save_parameter.insert(
        "CharacterID",
        props::name_property(dto.character_id.as_deref().unwrap_or_default()),
    );
    let gender = dto.gender.unwrap_or(PalGender::Female);
    save_parameter.insert("Gender", props::enum_property(&gender.prefixed()));
    save_parameter.insert(
        "EquipWaza",
        props::enum_array_property(dto.active_skills.clone().unwrap_or_default()),
    );
    save_parameter.insert(
        "MasteredWaza",
        props::enum_array_property(dto.learned_skills.clone().unwrap_or_default()),
    );
    save_parameter.insert("Hp", props::fixed_point64_property(545_000));
    save_parameter.insert(
        "Talent_HP",
        props::byte_property(dto.talent_hp.unwrap_or(0).clamp(0, 255) as u8),
    );
    save_parameter.insert(
        "Talent_Shot",
        props::byte_property(dto.talent_shot.unwrap_or(0).clamp(0, 255) as u8),
    );
    save_parameter.insert(
        "Talent_Defense",
        props::byte_property(dto.talent_defense.unwrap_or(0).clamp(0, 255) as u8),
    );
    save_parameter.insert("FullStomach", props::float_property(400.0));
    save_parameter.insert(
        "PassiveSkillList",
        props::name_array_property(dto.passive_skills.clone().unwrap_or_default()),
    );
    let mut food_regen = Properties::default();
    food_regen.insert("EffectTime", props::int_property(2));
    save_parameter.insert(
        "FoodRegeneEffectInfo",
        Property::Struct(StructValue::Struct(food_regen)),
    );
    let mut object = Properties::default();
    object.insert(
        "SaveParameter",
        Property::Struct(StructValue::Struct(save_parameter)),
    );
    object
}

/// `existing` is the current variant at this local id, if any. Its opaque leading/trailing
/// bytes are carried over only when the type is unchanged: each variant's byte arrays have
/// a different fixed length, so reusing them across a type change encodes a wrong-length
/// payload and corrupts the save. A type change (or a new item) zero-fills them.
fn build_dynamic_item_type(
    dto: &DynamicItemDto,
    existing: Option<&crate::ue::games::palworld::PalDynamicItemType<crate::ue::Arch>>,
) -> crate::ue::games::palworld::PalDynamicItemType<crate::ue::Arch> {
    use crate::ue::games::palworld::PalDynamicItemType;

    match dto.r#type.as_deref() {
        Some("armor") => {
            let (leading_bytes, trailing_bytes) = match existing {
                Some(PalDynamicItemType::Armor {
                    leading_bytes,
                    trailing_bytes,
                    ..
                }) => (*leading_bytes, *trailing_bytes),
                _ => ([0u8; 4], [0u8; 4]),
            };
            let durability =
                dto.durability
                    .map(|value| value as f32)
                    .unwrap_or_else(|| match existing {
                        Some(PalDynamicItemType::Armor { durability, .. }) => *durability,
                        _ => 0.0,
                    });
            PalDynamicItemType::Armor {
                leading_bytes,
                durability,
                trailing_bytes,
            }
        }
        Some("weapon") => {
            let (leading_bytes, trailing_bytes) = match existing {
                Some(PalDynamicItemType::Weapon {
                    leading_bytes,
                    trailing_bytes,
                    ..
                }) => (*leading_bytes, *trailing_bytes),
                _ => ([0u8; 4], [0u8; 4]),
            };
            let (existing_durability, existing_bullets, existing_passives, existing_unknown_str) =
                match existing {
                    Some(PalDynamicItemType::Weapon {
                        durability,
                        remaining_bullets,
                        passive_skill_list,
                        unknown_str,
                        ..
                    }) => (
                        *durability,
                        *remaining_bullets,
                        passive_skill_list.clone(),
                        unknown_str.clone(),
                    ),
                    _ => (0.0, 0, Vec::new(), None),
                };
            PalDynamicItemType::Weapon {
                leading_bytes,
                durability: dto
                    .durability
                    .map(|value| value as f32)
                    .unwrap_or(existing_durability),
                remaining_bullets: dto
                    .remaining_bullets
                    .map(|value| value as i32)
                    .unwrap_or(existing_bullets),
                passive_skill_list: dto.passive_skill_list.clone().unwrap_or(existing_passives),
                unknown_str: existing_unknown_str,
                trailing_bytes,
            }
        }
        Some("egg") => {
            let (leading_bytes, trailing_bytes, existing_object) = match existing {
                Some(PalDynamicItemType::Egg {
                    leading_bytes,
                    trailing_bytes,
                    object,
                    ..
                }) => (*leading_bytes, *trailing_bytes, Some(object.clone())),
                _ => ([0u8; 4], [0u8; 28], None),
            };
            let object = if dto.modified {
                build_egg_save_parameter(dto)
            } else {
                existing_object.unwrap_or_default()
            };
            PalDynamicItemType::Egg {
                leading_bytes,
                character_id: dto.character_id.clone().unwrap_or_default(),
                object,
                trailing_bytes,
            }
        }
        _ => {
            let trailer = match existing {
                Some(PalDynamicItemType::Unknown { trailer }) => trailer.clone(),
                _ => Vec::new(),
            };
            PalDynamicItemType::Unknown { trailer }
        }
    }
}

/// `slot_static_id` is the containing slot's `static_id`, used ONLY when
/// creating a brand-new entry: an existing dynamic item's `static_id` is never
/// rewritten, since the incoming DTO has no authoritative value for it.
pub fn upsert_dynamic_item(
    session: &mut SaveSession,
    dto: &DynamicItemDto,
    slot_static_id: &str,
) -> Result<(), CoreError> {
    if session.caches.dynamic_item_index.is_none() {
        session.caches.dynamic_item_index = Some(world::build_dynamic_item_index(&session.level));
    }
    let existing_position = session
        .caches
        .dynamic_item_index
        .as_ref()
        .expect("just built")
        .get(&dto.local_id)
        .copied();

    let existing_type = existing_position.and_then(|position| {
        world::dynamic_item_values(&session.level)
            .ok()
            .and_then(|values| existing_item_type(values, position))
    });
    let item_type = build_dynamic_item_type(dto, existing_type);

    match existing_position {
        Some(position) => {
            let values = world::dynamic_item_values_mut(&mut session.level)?;
            if let Some(StructValue::Struct(item_props)) = values.get_mut(position) {
                if let Some(Property::Struct(StructValue::Game(
                    crate::ue::PalStruct::DynamicItem(existing),
                ))) = item_props.0.get_mut(&PropertyKey::from("RawData"))
                {
                    existing.item_type = item_type;
                }
            }
        }
        None => {
            let entry = new_dynamic_item_entry(dto, slot_static_id, item_type);
            let values = world::dynamic_item_values_mut(&mut session.level)?;
            values.push(entry);
            session.caches.dynamic_item_index = None;
        }
    }
    Ok(())
}

/// The `DynamicItemSaveData` element a record that does not exist yet is made
/// of. `item_type` is what `build_dynamic_item_type` resolved for the DTO;
/// `CustomVersionData` is written only for the three shapes the game records
/// one for, so an item that is neither weapon, armor nor egg gets none.
fn new_dynamic_item_entry(
    dto: &DynamicItemDto,
    slot_static_id: &str,
    item_type: crate::ue::games::palworld::PalDynamicItemType<crate::ue::Arch>,
) -> StructValue {
    let mut item_props = Properties::default();
    item_props.insert(
        "RawData",
        Property::Struct(StructValue::Game(crate::ue::PalStruct::DynamicItem(
            Box::new(crate::ue::games::palworld::PalDynamicItem {
                id: crate::ue::games::palworld::PalDynamicId {
                    created_world_id: crate::ue::FGuid::nil(),
                    local_id_in_created_world: props::uuid_to_guid(dto.local_id),
                },
                static_id: slot_static_id.to_string(),
                item_type,
            }),
        ))),
    );
    let custom_version_data: Option<&[u8]> = match dto.r#type.as_deref() {
        Some("weapon") | Some("armor") => Some(&DYNAMIC_ITEM_WEAPON_ARMOR_CUSTOM_VERSION_DATA),
        Some("egg") => Some(&DYNAMIC_ITEM_EGG_CUSTOM_VERSION_DATA),
        _ => None,
    };
    if let Some(bytes) = custom_version_data {
        item_props.insert(
            "CustomVersionData",
            Property::Array(ValueVec::Byte(ByteArray::Byte(bytes.to_vec()))),
        );
    }
    StructValue::Struct(item_props)
}

/// Every item-container slot whose dynamic-item reference resolves to nothing,
/// as `(local_id, static_id)` in file order and deduplicated by local id: two
/// slots sharing one broken id are both restored by one minted record.
///
/// The index is rebuilt from the level rather than read off
/// `session.caches.dynamic_item_index`, so a stale cache cannot present an
/// intact record as missing.
fn dangling_dynamic_item_slots(
    level: &crate::ue::Save,
) -> Result<Vec<(uuid::Uuid, String)>, CoreError> {
    let index = world::build_dynamic_item_index(level);
    let mut seen = std::collections::HashSet::new();
    let mut dangling = Vec::new();
    for entry in world::item_container_map(level)? {
        let Some(value_props) = props::struct_props(&entry.value) else {
            continue;
        };
        let Some(slot_values) = props::get(value_props, &["Slots"]).and_then(props::struct_values)
        else {
            continue;
        };
        for slot_value in slot_values {
            let StructValue::Struct(slot_props) = slot_value else {
                continue;
            };
            let Some(Property::Struct(StructValue::Game(
                crate::ue::PalStruct::ItemContainerSlots(raw_slot),
            ))) = slot_props.0.get(&PropertyKey::from("RawData"))
            else {
                continue;
            };
            // "Does this slot claim a record?" is asked before "does the record
            // exist?": a nil id means the slot never had one, which is what a
            // plain stackable item looks like and is never a break.
            let local_id = props::guid_to_uuid(&raw_slot.item.dynamic_id.local_id_in_created_world);
            if local_id == props::EMPTY_UUID || index.contains_key(&local_id) {
                continue;
            }
            if seen.insert(local_id) {
                dangling.push((local_id, raw_slot.item.static_id.clone()));
            }
        }
    }
    Ok(dangling)
}

/// `items.json`'s `dynamic.type` per item id, keyed lowercased because save ids
/// and the catalog do not agree on casing. Built once rather than scanned per
/// slot, which would be quadratic on a badly broken save. An item the catalog
/// does not list, and one carrying no dynamic payload at all, are both absent.
fn catalogued_dynamic_item_types(
    game_data: &GameData,
) -> std::collections::HashMap<String, String> {
    let mut types = std::collections::HashMap::new();
    let Some(items) = game_data.get("items").and_then(|items| items.as_object()) else {
        return types;
    };
    for (key, value) in items {
        let Some(kind) = value
            .get("dynamic")
            .and_then(|dynamic| dynamic.get("type"))
            .and_then(|kind| kind.as_str())
        else {
            continue;
        };
        types.insert(key.to_lowercase(), kind.to_string());
    }
    types
}

/// The read-only count [`repair_dangling_dynamic_items`] would mint.
pub fn count_dangling_dynamic_items(session: &SaveSession) -> Result<usize, CoreError> {
    Ok(dangling_dynamic_item_slots(&session.level)?.len())
}

/// Mints a `DynamicItemSaveData` entry for every item-container slot whose
/// dynamic-item reference resolves to nothing. Returns how many were minted.
///
/// This restores the link, not the item's condition: the minted record carries
/// whatever `build_dynamic_item_type` writes for an absent DTO field -- zero
/// durability, no bullets, no passive skills. The real condition went with the
/// entry, and inventing one would be a different repair than the advertised one.
///
/// Without it the slot is invisible to `read_item_container`, and the next write
/// of its container deletes it.
///
/// Every id collected is by construction absent from the array, so the entries
/// are appended in one pass rather than through `upsert_dynamic_item`, whose
/// insert path drops the dynamic-item index and would make a save whose whole
/// `DynamicItemSaveData` array was lost cost one full index rebuild per slot.
pub fn repair_dangling_dynamic_items(
    session: &mut SaveSession,
    game_data: &GameData,
) -> Result<usize, CoreError> {
    let dangling = dangling_dynamic_item_slots(&session.level)?;
    if dangling.is_empty() {
        return Ok(0);
    }
    let catalogued_types = catalogued_dynamic_item_types(game_data);
    let entries: Vec<StructValue> = dangling
        .iter()
        .map(|(local_id, static_id)| {
            let dto = DynamicItemDto {
                local_id: *local_id,
                modified: false,
                character_id: None,
                character_key: None,
                durability: None,
                passive_skill_list: None,
                remaining_bullets: None,
                r#type: catalogued_types.get(&static_id.to_lowercase()).cloned(),
                static_id: Some(static_id.clone()),
                gender: None,
                active_skills: None,
                learned_skills: None,
                passive_skills: None,
                talent_hp: None,
                talent_shot: None,
                talent_defense: None,
            };
            let item_type = build_dynamic_item_type(&dto, None);
            new_dynamic_item_entry(&dto, static_id, item_type)
        })
        .collect();

    let values = world::dynamic_item_values_mut(&mut session.level)?;
    values.extend(entries);
    session.caches.dynamic_item_index = None;
    Ok(dangling.len())
}
