//! Server-management handlers.
//!
//! Error convention: a refusal a client can act on replies under the request's
//! own message type with an `error` object carrying `code` and `message`. A
//! failure with no such reply emits message type `error` with data
//! `{"message": "<text>"}`, and the handler returns `Ok(())`. Only
//! payload-parse failures take the `HandlerError` path.

mod console;
mod create;
mod delete;
mod gamedata;
mod import;
mod lifecycle;
mod relocation;
mod save_ops;
mod shared;
mod summary;
mod update;

#[cfg(test)]
pub(crate) mod test_env;
#[cfg(test)]
mod tests;

pub use console::{handle_server_api_call, ServerApiCallData};
pub use create::{handle_create_server, CreateServerData};
pub use delete::handle_delete_server;
pub use gamedata::handle_ensure_gamedata_launch_arg;
pub use import::{handle_import_server, ImportServerData};
pub use lifecycle::{handle_start_server, handle_stop_server};
pub use save_ops::handle_load_server_save;
pub use shared::{count_total_players, server_public_wire_json, server_to_wire_json, ServerIdData};
pub use summary::{
    handle_detect_workshop_dir, handle_get_server, handle_get_server_stats, handle_list_servers,
};
pub use update::{handle_update_server, UpdateServerData};

pub(crate) use shared::{emit_business_error, online_player_count, server_status};
