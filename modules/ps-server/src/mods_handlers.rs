//! Wire handlers for the mod-target and mod-library messages: listing,
//! detecting, adding, removing and scanning targets, adopting a hand-installed
//! mod, analyzing and installing archives, listing/removing library mods and
//! versions, listing/restoring/deleting backup sets, and listing, selecting,
//! planning and applying a target's profile.

mod adopt;
mod apply;
mod backups;
mod install;
mod library;
mod profiles;
mod targets;
mod versions;

pub use adopt::{handle_mod_adopt, AdoptData};
pub(crate) use apply::{emit_progress, enable_refusal, run_apply, run_apply_locked};
pub use backups::{
    handle_mod_backup_delete, handle_mod_backup_list, handle_mod_backup_restore, BackupRestoreData,
    BackupSetData, BackupTargetData,
};
pub(crate) use install::{
    default_true, install_archive_and_reply, install_error_code, resolve_archive_path,
    ArchiveInstall, ArchiveInstallOutcome,
};
pub use install::{handle_mod_analyze, handle_mod_install, AnalyzeData, InstallData};
pub(crate) use library::holding_entries;
pub use library::{handle_mod_list, handle_mod_remove, ModIdData};
pub(crate) use profiles::{apply_after_selection, profile_json, selection_of, SelectionApply};
pub use profiles::{
    handle_profile_apply, handle_profile_list, handle_profile_plan, handle_profile_set_mod,
    ProfileApplyData, ProfileSetModData,
};
pub use targets::{
    handle_mod_target_add, handle_mod_target_detect, handle_mod_target_list,
    handle_mod_target_remove, handle_mod_target_scan, TargetAddData, TargetScanData,
};
pub use versions::{
    handle_mod_version_delete, handle_mod_version_set_current, SetCurrentData, VersionIdData,
};

use serde_json::{json, Value};

use crate::dispatcher::HandlerCtx;
use crate::handler_error::HandlerError;
use crate::messages::MessageType;
use crate::services::mods::{deploy, paths::LibraryPaths};

use ps_db::mod_targets::ModTarget;

/// A refusal is a reply under the request's own message type, carrying an
/// `error` object with `code`/`message` plus whatever `detail` adds (pass
/// `json!({})` for none). An `error`-typed frame would send the UI to its
/// fatal error page, which is wrong for something as ordinary as a folder that
/// is not a Palworld install.
pub(crate) fn emit_refusal(
    ctx: &mut HandlerCtx<'_>,
    message_type: MessageType,
    context: Value,
    code: &str,
    message: String,
    detail: Value,
) {
    let mut reply = match context {
        Value::Object(map) => map,
        _ => serde_json::Map::new(),
    };
    let mut error = serde_json::Map::new();
    error.insert("code".to_string(), Value::String(code.to_string()));
    error.insert("message".to_string(), Value::String(message));
    if let Value::Object(detail_map) = detail {
        for (key, value) in detail_map {
            error.insert(key, value);
        }
    }
    reply.insert("error".to_string(), Value::Object(error));
    ctx.emitter.emit(message_type, &Value::Object(reply));
}

/// `context` is echoed on the refusal. A request whose replies carry more than
/// its `target_id`, such as the `path` of an analyze or install, passes that too,
/// so a client with several pending can tell which one was refused.
pub(crate) async fn target_or_refusal(
    ctx: &mut HandlerCtx<'_>,
    message_type: MessageType,
    target_id: &str,
    context: Value,
) -> Result<Option<ModTarget>, HandlerError> {
    match ps_db::mod_targets::get(&*ctx.app.driver, target_id).await {
        Ok(Some(target)) => Ok(Some(target)),
        Ok(None) => {
            emit_refusal(
                ctx,
                message_type,
                context,
                "target_not_found",
                format!("no mod target {target_id}"),
                json!({}),
            );
            Ok(None)
        }
        Err(error) => {
            emit_refusal(
                ctx,
                message_type,
                context,
                "db",
                error.to_string(),
                json!({}),
            );
            Ok(None)
        }
    }
}

#[derive(Debug, serde::Deserialize)]
pub struct TargetIdData {
    pub target_id: String,
}

/// The target's apply lock, or `None` once `apply_in_progress` has been replied.
fn apply_lock_or_refusal(
    ctx: &mut HandlerCtx<'_>,
    library: &LibraryPaths,
    target: &ModTarget,
    message_type: MessageType,
    context: Value,
) -> Option<tokio::sync::OwnedMutexGuard<()>> {
    let guard = deploy::try_lock_target(library, target);
    if guard.is_none() {
        emit_refusal(
            ctx,
            message_type,
            context,
            "apply_in_progress",
            format!("an apply is running on {}", target.id),
            json!({ "target_id": target.id }),
        );
    }
    guard
}

/// Stored rows can predate native spellings, so a host path read from one is
/// respelled before it goes on the wire.
fn native_path(path: &str) -> String {
    ps_core::mods::native_separators(path, cfg!(windows))
}

fn native_paths(paths: &[String]) -> Vec<String> {
    paths.iter().map(|path| native_path(path)).collect()
}

fn error_object(code: &str, message: String, detail: Value) -> Value {
    let mut error = serde_json::Map::new();
    error.insert("code".to_string(), json!(code));
    error.insert("message".to_string(), json!(message));
    if let Value::Object(detail) = detail {
        error.extend(detail);
    }
    Value::Object(error)
}
