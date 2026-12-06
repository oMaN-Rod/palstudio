//! Wire handler that moves a detected hazard's files into a backup set: the
//! Workshop proxy dll and the legacy Amity folder.

use std::path::{Path, PathBuf};

use serde_json::json;

use crate::dispatcher::HandlerCtx;
use crate::handler_error::HandlerError;
use crate::messages::MessageType;
use crate::mods_handlers::{emit_refusal, target_or_refusal};
use crate::services::mods::frameworks::status;
use crate::services::mods::{deploy, running, LibraryPaths};
use crate::services::ServerServices;

use ps_core::mods::{native_separators, normalize_physical_path};

use super::status::status_error_refusal;

#[derive(Debug, serde::Deserialize)]
pub struct FrameworkHazardRemoveData {
    pub target_id: String,
    pub hazard: String,
}

/// The regular files a hazard's removal must move: the proxy hazard's paths
/// directly, or every regular file under the legacy folder's one path.
fn hazard_files(hazard_code: &str, hazard: &status::Hazard) -> Vec<PathBuf> {
    if hazard_code == status::HAZARD_WORKSHOP_PROXY_DLL {
        return hazard.paths.iter().map(PathBuf::from).collect();
    }
    let Some(root) = hazard.paths.first().map(PathBuf::from) else {
        return Vec::new();
    };
    walkdir::WalkDir::new(&root)
        .follow_links(false)
        .follow_root_links(false)
        .into_iter()
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_type().is_file())
        .map(|entry| entry.into_path())
        .collect()
}

/// Removes every directory under `root` left empty by the moves, deepest
/// first, then `root` itself if it too ended up empty. `remove_dir` only ever
/// succeeds on an empty directory, so a symlink or a directory still holding
/// something is untouched.
fn remove_empty_dirs(root: &Path) {
    let mut dirs: Vec<PathBuf> = walkdir::WalkDir::new(root)
        .follow_links(false)
        .follow_root_links(false)
        .min_depth(1)
        .into_iter()
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_type().is_dir())
        .map(|entry| entry.into_path())
        .collect();
    dirs.sort_by_key(|path| std::cmp::Reverse(path.components().count()));
    for dir in dirs {
        let _ = std::fs::remove_dir(&dir);
    }
    if std::fs::symlink_metadata(root).is_ok_and(|meta| meta.is_dir()) {
        let _ = std::fs::remove_dir(root);
    }
}

pub async fn handle_framework_hazard_remove(
    services: &ServerServices,
    library: &LibraryPaths,
    data: FrameworkHazardRemoveData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let context = json!({ "target_id": data.target_id, "hazard": data.hazard });
    let Some(target) = target_or_refusal(
        ctx,
        MessageType::FrameworkHazardRemove,
        &data.target_id,
        context.clone(),
    )
    .await?
    else {
        return Ok(());
    };
    if data.hazard != status::HAZARD_WORKSHOP_PROXY_DLL
        && data.hazard != status::HAZARD_AMITY_LEGACY_FOLDER
    {
        emit_refusal(
            ctx,
            MessageType::FrameworkHazardRemove,
            context,
            "invalid_hazard",
            format!("{} is not a known hazard", data.hazard),
            json!({}),
        );
        return Ok(());
    }

    let db = &*ctx.app.driver;
    let detection = match status::detect(db, &target).await {
        Ok(detection) => detection,
        Err(error) => {
            let (code, message) = status_error_refusal(&error);
            emit_refusal(
                ctx,
                MessageType::FrameworkHazardRemove,
                context,
                code,
                message,
                json!({}),
            );
            return Ok(());
        }
    };
    let Some(hazard) = detection
        .hazards
        .iter()
        .find(|hazard| hazard.code == data.hazard)
        .cloned()
    else {
        emit_refusal(
            ctx,
            MessageType::FrameworkHazardRemove,
            context,
            "hazard_not_found",
            format!("{} has no {} hazard", target.id, data.hazard),
            json!({}),
        );
        return Ok(());
    };

    let mut files = hazard_files(&data.hazard, &hazard);
    if data.hazard == status::HAZARD_WORKSHOP_PROXY_DLL {
        let deployed = match ps_db::mod_deployments::files_of(db, &target.id).await {
            Ok(rows) => rows,
            Err(error) => {
                emit_refusal(
                    ctx,
                    MessageType::FrameworkHazardRemove,
                    context,
                    "db",
                    error.to_string(),
                    json!({}),
                );
                return Ok(());
            }
        };
        let case_insensitive = cfg!(any(windows, target_os = "macos"));
        let deployed_keys: std::collections::HashSet<String> = deployed
            .iter()
            .map(|row| normalize_physical_path(&row.path, case_insensitive))
            .collect();
        files.retain(|path| {
            !deployed_keys.contains(&normalize_physical_path(
                &path.to_string_lossy(),
                case_insensitive,
            ))
        });
    }
    if files.is_empty() {
        emit_refusal(
            ctx,
            MessageType::FrameworkHazardRemove,
            context,
            "hazard_not_found",
            format!("{} has no {} hazard", target.id, data.hazard),
            json!({}),
        );
        return Ok(());
    }

    let Some(_guard) = deploy::try_lock_target(library, &target) else {
        emit_refusal(
            ctx,
            MessageType::FrameworkHazardRemove,
            context,
            "apply_in_progress",
            format!("an apply is running on {}", target.id),
            json!({ "target_id": target.id }),
        );
        return Ok(());
    };
    match running::target_is_running(services, db, &target).await {
        Ok(false) => {}
        Ok(true) => {
            emit_refusal(
                ctx,
                MessageType::FrameworkHazardRemove,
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
                MessageType::FrameworkHazardRemove,
                context,
                "db",
                error.to_string(),
                json!({}),
            );
            return Ok(());
        }
    }

    let mut set = match deploy::backup::BackupSet::open(
        library,
        &target.id,
        &deploy::backup::utc_stamp(),
        &deploy::backup::new_op_id(),
    ) {
        Ok(set) => set,
        Err(error) => {
            emit_refusal(
                ctx,
                MessageType::FrameworkHazardRemove,
                context,
                "io",
                error.to_string(),
                json!({}),
            );
            return Ok(());
        }
    };

    let backup_dir = native_separators(&set.dir().to_string_lossy(), cfg!(windows));
    let mut moved: Vec<String> = Vec::new();
    for path in &files {
        match set.take(path, deploy::MoveStrategy::Auto) {
            Ok(_) => moved.push(native_separators(&path.to_string_lossy(), cfg!(windows))),
            Err(error) => {
                emit_refusal(
                    ctx,
                    MessageType::FrameworkHazardRemove,
                    context,
                    "io",
                    error.to_string(),
                    json!({ "moved": moved, "backup_dir": backup_dir }),
                );
                return Ok(());
            }
        }
    }

    if data.hazard == status::HAZARD_AMITY_LEGACY_FOLDER {
        if let Some(root) = hazard.paths.first().map(PathBuf::from) {
            remove_empty_dirs(&root);
        }
    }

    ctx.emitter.emit(
        MessageType::FrameworkHazardRemove,
        &json!({
            "target_id": target.id,
            "hazard": data.hazard,
            "moved": moved,
            "backup_dir": backup_dir,
        }),
    );
    Ok(())
}
