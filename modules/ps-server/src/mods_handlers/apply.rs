//! The shared apply machinery behind the profile handlers: progress
//! emission, the `run_apply` bodies, apply error mapping and the pre-write
//! enable checks.

use serde_json::{json, Value};

use crate::emitter::Emitter;
use crate::messages::MessageType;
use crate::services::mods::{deploy, layout, library, paths::LibraryPaths, running, scan};
use crate::services::ServerServices;

use ps_db::mod_targets::ModTarget;

use super::{error_object, native_path, native_paths};
const PLAN_OPS: &[&str] = &[
    "keep",
    "reattribute",
    "replace",
    "preserve",
    "add",
    "move",
    "remove",
    "remove_preserve",
];

pub(super) fn plan_counts(plan: &ps_core::mods::DeployPlan) -> Value {
    let mut counts: serde_json::Map<String, Value> = PLAN_OPS
        .iter()
        .map(|op| (op.to_string(), json!(0)))
        .collect();
    for entry in &plan.entries {
        let op = serde_json::to_value(entry)
            .ok()
            .and_then(|v| v.get("op").and_then(Value::as_str).map(str::to_string));
        if let Some(op) = op {
            let current = counts.get(&op).and_then(Value::as_u64).unwrap_or(0);
            counts.insert(op, json!(current + 1));
        }
    }
    Value::Object(counts)
}

pub(super) fn apply_error_parts(error: &deploy::apply::ApplyError) -> (&'static str, Value) {
    use deploy::apply::ApplyError;
    use ps_core::mods::PreflightError;
    match error {
        ApplyError::TargetLocked(_) => ("target_locked", json!({})),
        ApplyError::ApplyInProgress(_) => ("apply_in_progress", json!({})),
        ApplyError::NoActiveProfile(_) => ("no_active_profile", json!({})),
        ApplyError::Preflight(PreflightError::DestinationConflict {
            path,
            mod_version_ids,
        }) => (
            "destination_conflict",
            json!({ "path": native_path(path), "mod_version_ids": mod_version_ids }),
        ),
        ApplyError::Preflight(PreflightError::UnmanagedOccupant { paths }) => (
            "unmanaged_occupant",
            json!({ "paths": native_paths(paths) }),
        ),
        ApplyError::ReplacePartial { moved, source, .. } => {
            let (cause, _) = apply_error_parts(source);
            (
                "replace_partial",
                json!({ "moved": native_paths(moved), "cause": cause }),
            )
        }
        ApplyError::Db(_) => ("db", json!({})),
        ApplyError::Desired(deploy::desired::DesiredError::NoBaseForKind(kind)) => {
            ("not_supported_on_target", json!({ "kind": kind }))
        }
        ApplyError::Desired(_) => ("desired", json!({})),
        ApplyError::Layout(_) => ("layout", json!({})),
        ApplyError::Io(_) => ("io", json!({})),
    }
}

/// Puts a failed apply's `error` on the reply, and names the backup set when
/// replaced occupants were already moved before the failure.
fn insert_apply_error(
    reply: &mut serde_json::Map<String, Value>,
    error: &deploy::apply::ApplyError,
) {
    if let deploy::apply::ApplyError::ReplacePartial { backup_dir, .. } = error {
        reply.insert("backup_dir".to_string(), json!(native_path(backup_dir)));
    }
    let (code, detail) = apply_error_parts(error);
    reply.insert(
        "error".to_string(),
        error_object(code, error.to_string(), detail),
    );
}

/// The two residual states no retry can clear: a path that cannot be read, and
/// a path whose contents disagree with what the app recorded.
fn attention_reason(path: &str) -> &'static str {
    match std::fs::metadata(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => "unreadable",
        _ => "drift",
    }
}

pub(crate) fn emit_progress(
    emitter: &Emitter,
    request_id: &str,
    target_id: &str,
    stage: &str,
    pct: u8,
    message: &str,
) {
    emitter.emit(
        MessageType::ModProgress,
        &json!({
            "request_id": request_id,
            "target_id": target_id,
            "stage": stage,
            "pct": pct,
            "message": message,
        }),
    );
}

/// The body of `profile_apply`, shared with `profile_set_mod` so both produce
/// the identical reply object. Every outcome, refusals included, is a reply
/// object rather than a separate frame.
pub(crate) async fn run_apply(
    services: &ServerServices,
    library: &LibraryPaths,
    db: &dyn ps_db::DbDriver,
    emitter: &Emitter,
    target: &ModTarget,
    replace_occupants: &[std::path::PathBuf],
    report_progress: bool,
) -> Value {
    run_apply_under(
        services,
        library,
        db,
        emitter,
        target,
        replace_occupants,
        report_progress,
        ApplyLock::Take,
    )
    .await
}

/// `run_apply` under an apply lock on `target` that the caller took and keeps
/// past the reply. `None`, a lock the caller could not take, gets the reply
/// `run_apply` gives when another apply holds it.
pub(crate) async fn run_apply_locked(
    services: &ServerServices,
    library: &LibraryPaths,
    db: &dyn ps_db::DbDriver,
    emitter: &Emitter,
    target: &ModTarget,
    report_progress: bool,
    lock: Option<&tokio::sync::OwnedMutexGuard<()>>,
) -> Value {
    let lock = match lock {
        Some(guard) => ApplyLock::Held(guard),
        None => ApplyLock::Busy,
    };
    run_apply_under(
        services,
        library,
        db,
        emitter,
        target,
        &[],
        report_progress,
        lock,
    )
    .await
}

enum ApplyLock<'a> {
    Take,
    Held(&'a tokio::sync::OwnedMutexGuard<()>),
    Busy,
}

#[allow(clippy::too_many_arguments)]
async fn run_apply_under(
    services: &ServerServices,
    library: &LibraryPaths,
    db: &dyn ps_db::DbDriver,
    emitter: &Emitter,
    target: &ModTarget,
    replace_occupants: &[std::path::PathBuf],
    report_progress: bool,
    lock: ApplyLock<'_>,
) -> Value {
    let request_id = deploy::backup::new_op_id();
    let progress = |stage: &str, pct: u8, message: &str| {
        if report_progress {
            emit_progress(emitter, &request_id, &target.id, stage, pct, message);
        }
    };
    let mut reply = serde_json::Map::new();
    reply.insert("target_id".to_string(), json!(target.id));
    reply.insert("request_id".to_string(), json!(request_id));
    reply.insert("mid_apply".to_string(), json!(false));
    reply.insert("failed".to_string(), json!([]));
    reply.insert("preserved".to_string(), json!([]));
    reply.insert("new_copies".to_string(), json!([]));
    reply.insert("skipped_new_copies".to_string(), json!([]));
    reply.insert("backup_dir".to_string(), Value::Null);
    reply.insert("needs_attention".to_string(), json!([]));
    reply.insert(
        "counts".to_string(),
        plan_counts(&ps_core::mods::DeployPlan::default()),
    );

    progress("checking", 0, "checking whether the target is running");
    let running = match running::target_is_running(services, db, target).await {
        Ok(running) => running,
        Err(error) => {
            reply.insert(
                "error".to_string(),
                error_object("db", error.to_string(), json!({})),
            );
            progress("done", 100, "stopped");
            return Value::Object(reply);
        }
    };

    progress("applying", 10, "applying the active profile");
    let snapshot = running::Snapshot(running);
    let options = deploy::ApplyOptions {
        running: &snapshot,
        move_strategy: deploy::MoveStrategy::Auto,
        stamp: None,
        replace_occupants,
    };
    let applied = match lock {
        ApplyLock::Take => deploy::apply::apply(db, library, target, &options).await,
        ApplyLock::Held(guard) => {
            deploy::apply::apply_locked(db, library, target, guard, &options).await
        }
        ApplyLock::Busy => Err(deploy::apply::ApplyError::ApplyInProgress(
            target.id.clone(),
        )),
    };
    match applied {
        Ok(outcome) => {
            let needs_attention: Vec<Value> = outcome
                .failed
                .iter()
                .map(|path| json!({ "path": native_path(path), "reason": attention_reason(path) }))
                .collect();
            reply.insert("mid_apply".to_string(), json!(outcome.mid_apply));
            reply.insert("failed".to_string(), json!(native_paths(&outcome.failed)));
            reply.insert(
                "preserved".to_string(),
                json!(native_paths(&outcome.preserved)),
            );
            reply.insert(
                "new_copies".to_string(),
                json!(native_paths(&outcome.new_copies)),
            );
            reply.insert(
                "skipped_new_copies".to_string(),
                json!(native_paths(&outcome.skipped_new_copies)),
            );
            reply.insert(
                "backup_dir".to_string(),
                json!(outcome.backup_dir.as_deref().map(native_path)),
            );
            reply.insert("needs_attention".to_string(), json!(needs_attention));
            reply.insert("counts".to_string(), plan_counts(&outcome.plan));
            if let Some(error) = &outcome.error {
                insert_apply_error(&mut reply, error);
            }
        }
        Err(error) => insert_apply_error(&mut reply, &error),
    }
    progress("done", 100, "finished");
    Value::Object(reply)
}

/// A route kind the mod needs that this target's layout can never hold, whatever
/// its UE4SS mode: a Workshop package on a Docker server, a native DLL on a
/// client. A Workshop package is checked even with no files of its own, since it
/// is activated through a settings file only a Workshop-capable layout has.
async fn unsupported_kind(
    db: &dyn ps_db::DbDriver,
    target: &ModTarget,
    mod_id: &str,
    pinned: Option<&str>,
) -> Result<Option<ps_core::mods::RouteKind>, ps_db::DbError> {
    use ps_core::mods::{ModType, RouteKind};
    let version = match pinned {
        Some(id) => ps_db::mod_library::get_version(db, id).await?,
        None => ps_db::mod_library::current_version(db, mod_id).await?,
    };
    let Some(version) = version else {
        return Ok(None);
    };
    let Ok(manifest) = serde_json::from_str::<ps_core::mods::InstallManifest>(&version.manifest)
    else {
        return Ok(None);
    };
    let Ok(mut spec) = layout::spec_for(target) else {
        return Ok(None);
    };
    spec.ue4ss_mode = ps_core::mods::Ue4ssMode::Standard;
    let Ok(capable) = ps_core::mods::resolve_layout(&spec) else {
        return Ok(None);
    };
    let package = (manifest.mod_type == ModType::Workshop).then_some(RouteKind::Workshop);
    Ok(manifest
        .routes
        .iter()
        .map(|route| route.kind)
        .chain(package)
        .filter(|kind| {
            !matches!(
                kind,
                RouteKind::Companion | RouteKind::Framework | RouteKind::Passthrough
            )
        })
        .find(|kind| capable.base_for(*kind).is_none()))
}

/// The Steam item a subscribed mod names when this target's Workshop directory
/// does not hold it, and whether that directory could be found at all.
async fn missing_subscription(
    db: &dyn ps_db::DbDriver,
    target: &ModTarget,
    mod_id: &str,
) -> Result<Option<(String, bool)>, ps_db::DbError> {
    let Some(row) = ps_db::mod_library::get_mod(db, mod_id).await? else {
        return Ok(None);
    };
    let Some(workshop_id) = library::workshop_id_of(&row).filter(|_| library::is_subscribed(&row))
    else {
        return Ok(None);
    };
    let dir = match scan::steam_workshop_dir(db, target).await {
        Ok(dir) => dir,
        Err(scan::ScanError::Db(error)) => return Err(error),
        Err(_) => None,
    };
    Ok(match dir {
        None => Some((workshop_id, false)),
        Some(dir) if dir.join(&workshop_id).is_dir() => None,
        Some(_) => Some((workshop_id, true)),
    })
}

pub(crate) type Refusal = (&'static str, String, Value);

/// Why enabling `mod_id` on `target` is refused before anything is written. A
/// missing version or manifest stays permissive, because the apply refuses it
/// with a precise code; a database error is returned rather than let through.
pub(crate) async fn enable_refusal(
    db: &dyn ps_db::DbDriver,
    target: &ModTarget,
    mod_id: &str,
    pinned: Option<&str>,
) -> Result<Option<Refusal>, ps_db::DbError> {
    if let Some(row) = ps_db::mod_library::get_mod(db, mod_id).await? {
        if row.mod_type == "framework" {
            return Ok(Some((
                "framework_mod",
                format!("{mod_id} is a framework; install it on the target instead"),
                json!({}),
            )));
        }
    }
    if let Some(kind) = unsupported_kind(db, target, mod_id, pinned).await? {
        let kind_name = json!(kind);
        return Ok(Some((
            "not_supported_on_target",
            format!(
                "{} has no place for {} files",
                target.id,
                kind_name.as_str().unwrap_or_default()
            ),
            json!({ "kind": kind }),
        )));
    }
    if let Some((workshop_id, dir_found)) = missing_subscription(db, target, mod_id).await? {
        let message = if dir_found {
            format!(
                "Steam Workshop item {workshop_id} is not in {}'s Workshop directory",
                target.id
            )
        } else {
            format!(
                "{}'s Steam Workshop directory is unknown, so item {workshop_id} cannot be found",
                target.id
            )
        };
        return Ok(Some((
            "not_subscribed_on_target",
            message,
            json!({ "workshop_id": workshop_id }),
        )));
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_after_replacing_names_the_set_and_what_moved() {
        let error = deploy::apply::ApplyError::ReplacePartial {
            moved: vec!["C:/game/Mods/CoolMod/main.lua".to_string()],
            backup_dir: "C:/app/mods/_backups/t/20260101-000000-abc".to_string(),
            source: Box::new(deploy::apply::ApplyError::Io(std::io::Error::other("disk"))),
        };
        let mut reply = serde_json::Map::new();
        reply.insert("mid_apply".to_string(), json!(false));
        reply.insert("backup_dir".to_string(), Value::Null);
        insert_apply_error(&mut reply, &error);

        assert_eq!(
            reply["backup_dir"],
            native_path("C:/app/mods/_backups/t/20260101-000000-abc")
        );
        assert_eq!(reply["error"]["code"], "replace_partial");
        assert_eq!(reply["error"]["cause"], "io");
        assert_eq!(
            reply["error"]["moved"],
            json!([native_path("C:/game/Mods/CoolMod/main.lua")])
        );
        #[cfg(windows)]
        assert_eq!(
            reply["backup_dir"],
            r"C:\app\mods\_backups\t\20260101-000000-abc"
        );
    }

    #[test]
    fn apply_errors_map_to_their_own_codes() {
        let io = deploy::apply::ApplyError::Io(std::io::Error::other("disk"));
        let db = deploy::apply::ApplyError::Db(ps_db::DbError::Other("db".to_string()));
        assert_eq!(apply_error_parts(&io).0, "io");
        assert_eq!(apply_error_parts(&db).0, "db");
    }
}
