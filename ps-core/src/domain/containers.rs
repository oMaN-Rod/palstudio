//! Character- and item-container slot operations.
//!
//! `character_container_add_pal`/`remove_pal` mutate only the `Slots` array nested inside
//! an already-positioned entry; no entry's position changes, so the container-id ->
//! entry-position caches stay valid across them.

mod apply;
mod character;
mod dynamic;
mod items;
mod schemas;

pub use apply::{
    apply_base_dto, apply_item_container_dto, apply_item_container_dtos,
    delete_character_containers, delete_item_containers,
};
pub use character::{
    character_container_add_pal, character_container_remove_pal, read_character_container,
    CharacterContainerView,
};
pub use dynamic::{
    count_dangling_dynamic_items, repair_dangling_dynamic_items, upsert_dynamic_item,
};
pub use items::{read_item_container, set_container_slot_count, SlotCountOutcome};
pub use schemas::{ensure_container_schemas, EGG_SAVE_PARAMETER_PREFIX};

pub(crate) use apply::resolve_container_entry;
pub(crate) use dynamic::{remove_dynamic_item, remove_dynamic_items};
pub(crate) use items::{
    raw_slot_local_id, remove_raw_slot, set_item_container_slot_count, set_raw_slot_local_id,
    upsert_raw_slot,
};

#[cfg(test)]
mod tests;
