use super::*;
use crate::props;

/// An egg carries a pal's `SaveParameter` names under the dynamic item's `RawData`.
pub const EGG_SAVE_PARAMETER_PREFIX: &str =
    "worldSaveData.DynamicItemSaveData.RawData.SaveParameter";

/// A schema path carries no array index, so an array that is empty on disk records
/// no element schema at all -- and a world with no pal, or a player with no weapon,
/// is exactly the one that cannot accept the first one written.
pub fn ensure_container_schemas(level: &mut crate::ue::Save) {
    use crate::ue::{PropertyTagDataPartial as Data, PropertyTagPartial, PropertyType};

    let byte_array = || Data::Array(Box::new(Data::Byte(None)));
    // `struct_type_for` resolves a name the way the READER does: a Palworld game struct
    // (`PalCharacterContainer`, ...) becomes a `StructType::Game`, anything else a plain
    // named struct. Hand-picking `Raw` here marks the type unknown, and uesave then
    // writes the payload with the wrong codec -- a save that no longer parses back.
    let pal_struct = |name: &str| Data::Struct {
        struct_type: crate::ue::struct_type_for(name),
        id: crate::ue::FGuid::nil(),
    };
    let struct_array = |name: &str| Data::Array(Box::new(pal_struct(name)));

    let entries: [(&str, Data); 10] = [
        (
            "worldSaveData.CharacterContainerSaveData.Slots",
            struct_array("PalCharacterSlotSaveData"),
        ),
        (
            "worldSaveData.CharacterContainerSaveData.Slots.SlotIndex",
            Data::Other(PropertyType::IntProperty),
        ),
        (
            "worldSaveData.CharacterContainerSaveData.Slots.RawData",
            pal_struct("PalCharacterContainer"),
        ),
        (
            "worldSaveData.CharacterContainerSaveData.Slots.CustomVersionData",
            byte_array(),
        ),
        (
            "worldSaveData.ItemContainerSaveData.Slots",
            struct_array("PalItemSlotSaveData"),
        ),
        (
            "worldSaveData.ItemContainerSaveData.Slots.RawData",
            pal_struct("PalItemContainerSlots"),
        ),
        (
            "worldSaveData.ItemContainerSaveData.Slots.CustomVersionData",
            byte_array(),
        ),
        (
            "worldSaveData.DynamicItemSaveData.RawData",
            pal_struct("PalDynamicItem"),
        ),
        // An egg's `SaveParameter` struct node. A save with no egg records only its
        // children, never this node -- so the first egg written failed to serialize. Real
        // saves holding an egg record it as `PalIndividualCharacterSaveParameter`, the
        // same type a pal's `CharacterSaveParameterMap` SaveParameter carries.
        (
            EGG_SAVE_PARAMETER_PREFIX,
            pal_struct("PalIndividualCharacterSaveParameter"),
        ),
        (
            "worldSaveData.DynamicItemSaveData.CustomVersionData",
            byte_array(),
        ),
    ];
    for (path, data) in entries {
        props::ensure_schema(
            level,
            path.to_string(),
            PropertyTagPartial { id: None, data },
        );
    }

    crate::domain::pal::ensure_save_parameter_schemas(level, EGG_SAVE_PARAMETER_PREFIX);
}
