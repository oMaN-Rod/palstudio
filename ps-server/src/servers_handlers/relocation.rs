use std::path::Path;

use serde_json::Value;

use ps_db::servers::ServerRecord;

use crate::emitter::Emitter;
use crate::services::mods::{deploy, LibraryPaths};
use crate::services::{docker, native_process, ServerServices};

const MOD_PATH_COLUMNS: [&str; 4] = [
    "mods_path",
    "logicmods_path",
    "nativemods_path",
    "paks_path",
];

fn relocating_columns(record: &ServerRecord) -> Vec<&'static str> {
    let mut columns = MOD_PATH_COLUMNS.to_vec();
    if record.server_type == "native" {
        columns.push("install_path");
    }
    columns
}

fn path_column<'a>(record: &'a ServerRecord, column: &str) -> &'a str {
    match column {
        "mods_path" => &record.mods_path,
        "logicmods_path" => &record.logicmods_path,
        "nativemods_path" => &record.nativemods_path,
        "paks_path" => &record.paks_path,
        "install_path" => &record.install_path,
        _ => "",
    }
}

pub(super) fn same_host_path(left: &str, right: &str) -> bool {
    let case_insensitive = cfg!(any(windows, target_os = "macos"));
    ps_core::mods::normalize_physical_path(left, case_insensitive)
        == ps_core::mods::normalize_physical_path(right, case_insensitive)
}

/// Whether `updates` moves any directory the server's managed mods live under.
/// A path merely spelled differently is not a move.
pub(super) fn relocation_changes(
    record: &ServerRecord,
    updates: &serde_json::Map<String, Value>,
) -> bool {
    relocating_columns(record).into_iter().any(|column| {
        updates
            .get(column)
            .and_then(Value::as_str)
            .is_some_and(|new_path| !same_host_path(path_column(record, column), new_path))
    })
}

/// `path` re-rooted from `old_base` onto `new_base`, or `None` when it does not
/// sit under `old_base`.
fn rebased(path: &str, old_base: &str, new_base: &str) -> Option<String> {
    use std::path::Component;
    let lexical = |p: &Path| {
        p.components()
            .all(|c| !matches!(c, Component::ParentDir | Component::CurDir))
    };
    let (path, old_base) = (Path::new(path), Path::new(old_base));
    if old_base.as_os_str().is_empty() || !lexical(path) || !lexical(old_base) {
        return None;
    }
    let key = |component: Component| {
        ps_core::mods::normalize_physical_path(
            &component.as_os_str().to_string_lossy(),
            cfg!(any(windows, target_os = "macos")),
        )
    };
    let mut rest = path.components();
    for base in old_base.components() {
        if key(rest.next()?) != key(base) {
            return None;
        }
    }
    Some(
        Path::new(new_base)
            .join(rest.as_path())
            .to_string_lossy()
            .into_owned(),
    )
}

/// A native server's mod columns under its install move with it, unless the
/// update sets them itself.
fn with_mod_paths_following_install(
    record: &ServerRecord,
    updates: &serde_json::Map<String, Value>,
) -> serde_json::Map<String, Value> {
    let mut updates = updates.clone();
    let Some(new_install) = updates
        .get("install_path")
        .and_then(Value::as_str)
        .map(str::to_string)
    else {
        return updates;
    };
    if record.server_type != "native" || same_host_path(&record.install_path, &new_install) {
        return updates;
    }
    for column in MOD_PATH_COLUMNS {
        if updates.contains_key(column) {
            continue;
        }
        if let Some(moved) = rebased(
            path_column(record, column),
            &record.install_path,
            &new_install,
        ) {
            updates.insert(column.to_string(), Value::from(moved));
        }
    }
    updates
}

/// The single map that commits the new paths and the relocation flag together,
/// so no state exists in which the paths changed without the flag.
pub(super) fn relocation_updates(
    record: &ServerRecord,
    updates: &serde_json::Map<String, Value>,
    was_running: bool,
) -> serde_json::Map<String, Value> {
    let updates = &with_mod_paths_following_install(record, updates);
    let mut from = serde_json::Map::new();
    let mut to = serde_json::Map::new();
    for column in relocating_columns(record) {
        let old_path = path_column(record, column);
        from.insert(column.to_string(), Value::from(old_path));
        let new_path = updates
            .get(column)
            .and_then(Value::as_str)
            .unwrap_or(old_path);
        to.insert(column.to_string(), Value::from(new_path));
    }
    let mut committed = updates.clone();
    committed.insert(
        "pending_relocation".to_string(),
        Value::from(
            serde_json::json!({
                "op": "relocate",
                "was_running": was_running,
                "from": from,
                "to": to,
            })
            .to_string(),
        ),
    );
    committed
}

/// A flag this code did not write reads as a relocation to the record's current
/// columns that restarts nothing. The apply never consults `from` or `to`, so
/// finishing it moves nothing a plain apply would not.
pub(super) fn pending_relocation_was_running(server_id: i64, flag: &str) -> bool {
    match serde_json::from_str::<Value>(flag) {
        Err(error) => {
            tracing::warn!(server_id, raw = flag, %error, "pending_relocation does not parse; finishing it without a restart");
            false
        }
        Ok(parsed) => {
            match (
                parsed.get("op").and_then(Value::as_str),
                parsed.get("was_running").and_then(Value::as_bool),
            ) {
                (Some("relocate"), Some(was_running)) => was_running,
                _ => {
                    tracing::warn!(server_id, raw = flag, "pending_relocation is not a relocate record; finishing it without a restart");
                    false
                }
            }
        }
    }
}

/// `flag` with `was_running` replaced, keeping whatever else it records.
pub(super) fn pending_relocation_with(flag: &str, was_running: bool) -> String {
    let mut parsed = serde_json::from_str::<Value>(flag)
        .ok()
        .filter(Value::is_object)
        .unwrap_or_else(|| serde_json::json!({}));
    parsed["op"] = Value::from("relocate");
    parsed["was_running"] = Value::from(was_running);
    parsed.to_string()
}

pub(super) fn apply_closed_cleanly(apply: &Value) -> bool {
    apply.is_null()
        || (apply.get("mid_apply") == Some(&Value::Bool(false)) && apply.get("error").is_none())
}

pub(super) struct RelocationOutcome {
    pub(super) record: ServerRecord,
    /// The `profile_apply` reply object, or null when the server has no target.
    pub(super) apply: Value,
    /// Whether the flag is now clear.
    pub(super) closed: bool,
    pub(super) error: Option<(&'static str, String)>,
    /// The apply closed, but creating or starting the server afterwards failed.
    pub(super) server_setup_failed: bool,
}

/// Re-enterable from any point after the flag was committed: the overrides are
/// rewritten from the record again, because a crash may have come before they
/// were. The flag is cleared only after a clean apply and before the container
/// is created; if creating or starting then fails, the flag is written back so
/// `was_running` survives and the next attempt, whose apply is a no-op, retries.
/// The target's apply lock is held from before the apply until the restart
/// returns, so no other apply can write to the target in between.
pub(super) async fn finish_relocation(
    services: &ServerServices,
    library: &LibraryPaths,
    db: &dyn ps_db::DbDriver,
    emitter: &Emitter,
    record: ServerRecord,
    start_if_was_running: bool,
    report_progress: bool,
) -> RelocationOutcome {
    let Some(flag) = record.pending_relocation.clone() else {
        return RelocationOutcome {
            record,
            apply: Value::Null,
            closed: true,
            error: None,
            server_setup_failed: false,
        };
    };
    let was_running = pending_relocation_was_running(record.id, &flag);
    let not_closed = |record, apply, code, message: String| RelocationOutcome {
        record,
        apply,
        closed: false,
        error: Some((code, message)),
        server_setup_failed: false,
    };
    if let Err(error) = ps_db::mod_targets::rewrite_server_overrides(db, &record).await {
        return not_closed(record, Value::Null, "db", error.to_string());
    }
    let target = match ps_db::mod_targets::get(db, &format!("server-{}", record.id)).await {
        Ok(target) => target,
        Err(error) => return not_closed(record, Value::Null, "db", error.to_string()),
    };
    let apply_guard = target
        .as_ref()
        .and_then(|target| deploy::try_lock_target(library, target));
    let apply = match &target {
        Some(target) => {
            crate::mods_handlers::run_apply_locked(
                services,
                library,
                db,
                emitter,
                target,
                report_progress,
                apply_guard.as_ref(),
            )
            .await
        }
        None => Value::Null,
    };
    if !apply_closed_cleanly(&apply) {
        return RelocationOutcome {
            record,
            apply,
            closed: false,
            error: None,
            server_setup_failed: false,
        };
    }

    let mut clear = serde_json::Map::new();
    clear.insert("pending_relocation".to_string(), Value::Null);
    let record = match ps_db::servers::update_server(db, record.id, &clear).await {
        Ok(Some(cleared)) => cleared,
        Ok(None) => return not_closed(record, apply, "not_found", "Server not found".to_string()),
        Err(error) => return not_closed(record, apply, "db", error.to_string()),
    };
    let mut outcome = RelocationOutcome {
        record,
        apply,
        closed: true,
        error: None,
        server_setup_failed: false,
    };
    let start = start_if_was_running && was_running;
    let failure = if outcome.record.server_type == "native" {
        match start.then(|| native_process::start_server_process(&outcome.record)) {
            None => None,
            Some(Ok(pid)) => {
                let mut pid_update = serde_json::Map::new();
                pid_update.insert("pid".to_string(), Value::from(pid));
                match ps_db::servers::update_server(db, outcome.record.id, &pid_update).await {
                    Ok(Some(started)) => outcome.record = started,
                    Ok(None) => {}
                    Err(error) => outcome.error = Some(("db", error.to_string())),
                }
                None
            }
            Some(Err(failure)) => Some((failure.code, failure.message)),
        }
    } else {
        let docker_api = services.docker.as_ref();
        let container_name = outcome.record.container_name.clone();
        // A container step 1 failed to remove still carries the old binds.
        if matches!(
            docker_api.inspect_container(&container_name).await,
            Ok(Some(_))
        ) {
            docker::stop_server_container(docker_api, &container_name).await;
            docker::remove_server_container(docker_api, &container_name, None).await;
        }
        match docker::create_server_container_stopped(docker_api, &outcome.record).await {
            Err(error) => Some(("container_create_failed", error.to_string())),
            Ok(_)
                if start && !docker::start_server_container(docker_api, &container_name).await =>
            {
                Some((
                    "container_start_failed",
                    format!("container {container_name} did not start"),
                ))
            }
            Ok(_) => None,
        }
    };
    let Some((code, message)) = failure else {
        return outcome;
    };
    let mut restore = serde_json::Map::new();
    restore.insert(
        "pending_relocation".to_string(),
        Value::from(pending_relocation_with(&flag, was_running)),
    );
    // Not closed even when the write-back fails, so a start reports this failure
    // rather than carrying on without a container.
    outcome.closed = false;
    match ps_db::servers::update_server(db, outcome.record.id, &restore).await {
        Ok(Some(restored)) => outcome.record = restored,
        Ok(None) => {}
        Err(error) => {
            tracing::error!(server_id = outcome.record.id, %error, code, "could not keep the relocation pending after a failure")
        }
    }
    outcome.error = Some((code, message));
    outcome.server_setup_failed = true;
    outcome
}
