//! Wire handlers for the target's backup sets: listing, restoring and
//! deleting them.

use serde_json::{json, Value};

use crate::dispatcher::HandlerCtx;
use crate::handler_error::HandlerError;
use crate::messages::MessageType;
use crate::services::mods::{deploy, digest, layout, paths::LibraryPaths, running};
use crate::services::ServerServices;

use ps_db::mod_targets::ModTarget;

use super::{apply_lock_or_refusal, emit_refusal, native_path, native_paths, target_or_refusal};
#[derive(Debug, serde::Deserialize)]
pub struct BackupTargetData {
    pub target_id: String,
}

#[derive(Debug, serde::Deserialize)]
pub struct BackupRestoreData {
    pub target_id: String,
    pub set: String,
    #[serde(default)]
    pub paths: Option<Vec<String>>,
}

#[derive(Debug, serde::Deserialize)]
pub struct BackupSetData {
    pub target_id: String,
    pub set: String,
}

/// A bare identifier: ASCII letters, digits, `_`, `-` and `.` only (`.` stays
/// allowed because `slugify` keeps it, and real target ids can contain one --
/// excluding it would refuse real, already-registered targets). Never empty,
/// never containing `..`, never ending in `.` or space: Win32 silently strips
/// a trailing dot/space from a final segment, so `"..."` or `"x."` would
/// still parse as one `Normal` component while resolving to a different
/// directory than their spelling suggests.
fn is_safe_id(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
        && !value.contains("..")
        && !value.ends_with('.')
}

/// The real shape a `BackupSet` ever writes is `{ordinal:04}/{file_name}`
/// (`ps_core::mods::backup_key`) -- always exactly two `Normal` components,
/// never absolute. An `index.json` is data the deployer wrote, but restore
/// treats it as untrusted before joining it onto a real directory: a key
/// outside that shape is refused rather than joined.
fn is_valid_backup_key(key: &str) -> bool {
    let path = std::path::Path::new(key);
    if path.is_absolute() {
        return false;
    }
    let components: Vec<_> = path.components().collect();
    components.len() == 2
        && components
            .iter()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
}

/// Every directory a restored file may legitimately land in: the target's
/// root, plus every base directory its layout resolves (when it resolves at
/// all -- a target whose layout is broken still has a root). Nothing else
/// checks that the *directory* an `index.json` entry names is one of ours;
/// this is what does. An empty base is dropped: `Path::starts_with("")` is
/// true for every path, so an empty layout override would otherwise disable
/// containment entirely.
fn restore_bases(target: &ModTarget) -> Vec<std::path::PathBuf> {
    let mut bases = vec![std::path::PathBuf::from(&target.root_path)];
    if let Ok(resolved) = layout::layout_for(target) {
        bases.push(resolved.root);
        bases.push(resolved.paks_mods_dir);
        bases.push(resolved.logicmods_dir);
        for base in [
            resolved.binaries_dir,
            resolved.ue4ss_dir,
            resolved.ue4ss_mods_dir,
            resolved.palschema_mods_dir,
            resolved.nativemods_dir,
            resolved.workshop_local_dir,
        ]
        .into_iter()
        .flatten()
        {
            bases.push(base);
        }
    }
    bases.retain(|base| !base.as_os_str().is_empty());
    bases
}

fn is_under_any(path: &std::path::Path, bases: &[std::path::PathBuf]) -> bool {
    bases.iter().any(|base| path.starts_with(base))
}

/// `Path::starts_with` compares components lexically and never resolves `.`
/// or `..`, so `<root>/../outside/x` lexically starts with `<root>` while
/// naming a sibling of it. This is checked before `is_under_any` so that
/// bypass never reaches it: absolute, and no component but a prefix, a root
/// or a normal name.
fn is_lexically_contained(path: &std::path::Path) -> bool {
    path.is_absolute()
        && path.components().all(|c| {
            matches!(
                c,
                std::path::Component::Prefix(_)
                    | std::path::Component::RootDir
                    | std::path::Component::Normal(_)
            )
        })
}

/// The shared entry point for all three backup handlers: a `target_id` must be
/// shaped like a real id *and* name a target that actually exists, checked in
/// that order so a garbage id never reaches a database round trip, let alone
/// `LibraryPaths::backups_dir`. Every backup message takes this before
/// touching a `set` name or the filesystem.
async fn backup_target_or_refusal(
    ctx: &mut HandlerCtx<'_>,
    message_type: MessageType,
    target_id: &str,
) -> Result<Option<ModTarget>, HandlerError> {
    if !is_safe_id(target_id) {
        emit_refusal(
            ctx,
            message_type,
            json!({ "target_id": target_id }),
            "invalid_target",
            format!("{target_id} is not a valid target id"),
            json!({}),
        );
        return Ok(None);
    }
    target_or_refusal(
        ctx,
        message_type,
        target_id,
        json!({ "target_id": target_id }),
    )
    .await
}

pub async fn handle_mod_backup_list(
    library: &LibraryPaths,
    data: BackupTargetData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let Some(_target) =
        backup_target_or_refusal(ctx, MessageType::ModBackupList, &data.target_id).await?
    else {
        return Ok(());
    };
    let dir = library.backups_dir(&data.target_id);
    let mut sets: Vec<(String, u64, Vec<deploy::backup::BackupEntry>)> = Vec::new();
    if dir.exists() {
        let read = match std::fs::read_dir(&dir) {
            Ok(read) => read,
            Err(error) => {
                emit_refusal(
                    ctx,
                    MessageType::ModBackupList,
                    json!({ "target_id": data.target_id }),
                    "io_error",
                    error.to_string(),
                    json!({}),
                );
                return Ok(());
            }
        };
        for entry in read.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let size_bytes = digest::dir_size(&path).unwrap_or(0);
            let entries: Vec<deploy::backup::BackupEntry> =
                std::fs::read_to_string(path.join("index.json"))
                    .ok()
                    .and_then(|text| serde_json::from_str(&text).ok())
                    .unwrap_or_default();
            sets.push((name, size_bytes, entries));
        }
    }
    // Set names are `{stamp}-{op_id}`; the timestamp prefix sorts lexically, so
    // reversing the name order is newest first.
    sets.sort_by(|a, b| b.0.cmp(&a.0));
    let sets_json: Vec<Value> = sets
        .into_iter()
        .map(|(name, size_bytes, mut entries)| {
            for entry in &mut entries {
                entry.original_path = native_path(&entry.original_path);
            }
            json!({ "name": name, "size_bytes": size_bytes, "entries": entries })
        })
        .collect();
    ctx.emitter.emit(
        MessageType::ModBackupList,
        &json!({ "target_id": data.target_id, "sets": sets_json }),
    );
    Ok(())
}

pub async fn handle_mod_backup_restore(
    services: &ServerServices,
    library: &LibraryPaths,
    data: BackupRestoreData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let Some(target) =
        backup_target_or_refusal(ctx, MessageType::ModBackupRestore, &data.target_id).await?
    else {
        return Ok(());
    };
    let context = json!({ "target_id": data.target_id, "set": data.set });
    let Some(_apply_guard) = apply_lock_or_refusal(
        ctx,
        library,
        &target,
        MessageType::ModBackupRestore,
        context.clone(),
    ) else {
        return Ok(());
    };
    match running::target_is_running(services, &*ctx.app.driver, &target).await {
        Ok(false) => {}
        Ok(true) => {
            emit_refusal(
                ctx,
                MessageType::ModBackupRestore,
                context,
                "target_locked",
                format!("the game or server for {} is running", target.id),
                json!({}),
            );
            return Ok(());
        }
        Err(error) => {
            emit_refusal(
                ctx,
                MessageType::ModBackupRestore,
                context,
                "db",
                error.to_string(),
                json!({}),
            );
            return Ok(());
        }
    }
    if !is_safe_id(&data.set) {
        emit_refusal(
            ctx,
            MessageType::ModBackupRestore,
            context,
            "invalid_set",
            format!("{} is not a valid backup set name", data.set),
            json!({}),
        );
        return Ok(());
    }
    let set_dir = library.backups_dir(&data.target_id).join(&data.set);
    let entries: Vec<deploy::backup::BackupEntry> =
        match std::fs::read_to_string(set_dir.join("index.json")) {
            Ok(text) => match serde_json::from_str(&text) {
                Ok(entries) => entries,
                Err(error) => {
                    emit_refusal(
                        ctx,
                        MessageType::ModBackupRestore,
                        context,
                        "index_unreadable",
                        error.to_string(),
                        json!({}),
                    );
                    return Ok(());
                }
            },
            Err(error) => {
                emit_refusal(
                    ctx,
                    MessageType::ModBackupRestore,
                    context,
                    "index_unreadable",
                    format!("no readable index for set {}: {error}", data.set),
                    json!({}),
                );
                return Ok(());
            }
        };

    let bases = restore_bases(&target);
    let mut restored = Vec::new();
    let mut skipped = Vec::new();
    for entry in &entries {
        if let Some(restrict) = &data.paths {
            let wanted = restrict.iter().any(|path| {
                std::path::Path::new(path) == std::path::Path::new(&entry.original_path)
            });
            if !wanted {
                continue;
            }
        }
        if !is_valid_backup_key(&entry.backup_key) {
            skipped.push(json!({ "path": native_path(&entry.original_path), "reason": "invalid_backup_key" }));
            continue;
        }
        let original = std::path::Path::new(&entry.original_path);
        if !is_lexically_contained(original) || !is_under_any(original, &bases) {
            skipped.push(
                json!({ "path": native_path(&entry.original_path), "reason": "outside_target" }),
            );
            continue;
        }
        match deploy::hash_if_present(original) {
            Ok(Some(_)) | Err(_) => {
                skipped.push(
                    json!({ "path": native_path(&entry.original_path), "reason": "occupied" }),
                );
                continue;
            }
            Ok(None) => {}
        }
        let blob = set_dir.join(&entry.backup_key);
        let matches_hash = digest::hash_file(&blob)
            .map(|actual| actual == entry.hash)
            .unwrap_or(false);
        if !matches_hash {
            skipped.push(json!({ "path": native_path(&entry.original_path), "reason": "changed" }));
            continue;
        }
        if let Err(error) = deploy::write::copy_staged(&blob, original) {
            skipped.push(
                json!({ "path": native_path(&entry.original_path), "reason": error.to_string() }),
            );
            continue;
        }
        restored.push(entry.original_path.clone());
    }

    ctx.emitter.emit(
        MessageType::ModBackupRestore,
        &json!({
            "target_id": data.target_id,
            "set": data.set,
            "restored": native_paths(&restored),
            "skipped": skipped,
        }),
    );
    Ok(())
}

pub async fn handle_mod_backup_delete(
    library: &LibraryPaths,
    data: BackupSetData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let Some(target) =
        backup_target_or_refusal(ctx, MessageType::ModBackupDelete, &data.target_id).await?
    else {
        return Ok(());
    };
    let context = json!({ "target_id": data.target_id, "set": data.set });
    let Some(_apply_guard) = apply_lock_or_refusal(
        ctx,
        library,
        &target,
        MessageType::ModBackupDelete,
        context.clone(),
    ) else {
        return Ok(());
    };
    if !is_safe_id(&data.set) {
        emit_refusal(
            ctx,
            MessageType::ModBackupDelete,
            context,
            "invalid_set",
            format!("{} is not a valid backup set name", data.set),
            json!({}),
        );
        return Ok(());
    }
    let db = &*ctx.app.driver;
    match ps_db::mod_deployments::journal_of(db, &data.target_id).await {
        Ok(Some(_)) => {
            emit_refusal(
                ctx,
                MessageType::ModBackupDelete,
                context,
                "journal_open",
                format!(
                    "target {} has an open apply; its backups cannot be deleted yet",
                    data.target_id
                ),
                json!({}),
            );
            return Ok(());
        }
        Ok(None) => {}
        Err(error) => {
            emit_refusal(
                ctx,
                MessageType::ModBackupDelete,
                context,
                "db",
                error.to_string(),
                json!({}),
            );
            return Ok(());
        }
    }
    let set_dir = library.backups_dir(&data.target_id).join(&data.set);
    if !set_dir.exists() {
        emit_refusal(
            ctx,
            MessageType::ModBackupDelete,
            context,
            "set_not_found",
            format!("no backup set {} for target {}", data.set, data.target_id),
            json!({}),
        );
        return Ok(());
    }
    match std::fs::remove_dir_all(&set_dir) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            emit_refusal(
                ctx,
                MessageType::ModBackupDelete,
                context,
                "io_error",
                error.to_string(),
                json!({}),
            );
            return Ok(());
        }
    }
    ctx.emitter.emit(
        MessageType::ModBackupDelete,
        &json!({ "target_id": data.target_id, "set": data.set, "removed": true }),
    );
    Ok(())
}
