//! Wire handlers that create, rename, delete, activate, reorder and configure a
//! target's profiles, link worlds to them, and launch the game with one.

mod launch;
mod manage;
mod order;
mod worlds;

pub use launch::{handle_game_launch, GameLaunchData};
pub(crate) use manage::{checked_name, free_profile_id, profile_or_refusal, MAX_NAME_CHARS};
pub use manage::{
    handle_profile_activate, handle_profile_create, handle_profile_delete, handle_profile_rename,
    ProfileCreateData, ProfileRefData, ProfileRenameData,
};
pub use order::{
    handle_profile_reorder, handle_profile_set_options, ProfileReorderData, ProfileSetOptionsData,
};
pub use worlds::{handle_world_profile_set, WorldProfileSetData};
