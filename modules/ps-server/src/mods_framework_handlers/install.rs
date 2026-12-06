//! Wire handler that installs a framework onto a target, rolling the slot and
//! the UE4SS mode back when a later step refuses.

use std::path::{Path, PathBuf};

use serde_json::json;

use crate::dispatcher::HandlerCtx;
use crate::handler_error::HandlerError;
use crate::messages::MessageType;
use crate::mods_handlers::{
    apply_after_selection, emit_progress, emit_refusal, run_apply, selection_of, target_or_refusal,
};
use crate::services::mods::frameworks::install::{self, display_of};
use crate::services::mods::frameworks::source::Channel;
use crate::services::mods::frameworks::status;
use crate::services::mods::{deploy, detect, layout, LibraryPaths};
use crate::services::ServerServices;

use ps_core::mods::{
    native_separators, normalize_physical_path, FrameworkKey, PreflightError, TargetKind, Ue4ssMode,
};

#[derive(Debug, serde::Deserialize)]
pub struct FrameworkInstallData {
    pub target_id: String,
    pub key: String,
    #[serde(default)]
    pub mod_version_id: Option<String>,
    #[serde(default)]
    pub channel: Option<Channel>,
    #[serde(default)]
    pub dev: bool,
    #[serde(default)]
    pub replace: bool,
}

/// Puts back a framework slot's previous version (or clears it, when it had
/// none) and the target's previous UE4SS mode. Used to undo the commit half of
/// an install when the preflight or the version write that follows it fails.
async fn restore_framework_slot(
    db: &dyn ps_db::DbDriver,
    target_id: &str,
    key: FrameworkKey,
    previous_slot: Option<&ps_db::mod_profiles::TargetFramework>,
    previous_mode: &str,
) -> Result<(), ps_db::DbError> {
    let slot_result = match previous_slot {
        Some(slot) => {
            ps_db::mod_profiles::set_framework(db, target_id, key.as_str(), &slot.mod_version_id)
                .await
        }
        None => ps_db::mod_profiles::remove_framework(db, target_id, key.as_str())
            .await
            .map(|_| ()),
    };
    let mode_result = ps_db::mod_targets::set_ue4ss_mode(db, target_id, previous_mode).await;
    slot_result.and(mode_result)
}

pub async fn handle_framework_install(
    services: &ServerServices,
    library: &LibraryPaths,
    data: FrameworkInstallData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let context = json!({ "target_id": data.target_id, "key": data.key });
    let Some(target) = target_or_refusal(
        ctx,
        MessageType::FrameworkInstall,
        &data.target_id,
        context.clone(),
    )
    .await?
    else {
        return Ok(());
    };
    let Some(key) = FrameworkKey::parse(&data.key) else {
        emit_refusal(
            ctx,
            MessageType::FrameworkInstall,
            context,
            "invalid_framework",
            format!("{} is not a known framework", data.key),
            json!({}),
        );
        return Ok(());
    };

    let spec = match layout::spec_for(&target) {
        Ok(spec) => spec,
        Err(error) => {
            emit_refusal(
                ctx,
                MessageType::FrameworkInstall,
                context,
                "layout_error",
                error.to_string(),
                json!({}),
            );
            return Ok(());
        }
    };
    if spec.kind == TargetKind::DockerServer {
        emit_refusal(
            ctx,
            MessageType::FrameworkInstall,
            context,
            "not_supported_on_target",
            "framework installation does not apply to a Docker server".to_string(),
            json!({}),
        );
        return Ok(());
    }

    let db = &*ctx.app.driver;
    let (mode, _dual) = detect::detect_ue4ss(Path::new(&target.root_path), spec.platform);
    let ue4ss_slot = match ps_db::mod_profiles::framework_of(db, &target.id, "ue4ss").await {
        Ok(slot) => slot,
        Err(error) => {
            emit_refusal(
                ctx,
                MessageType::FrameworkInstall,
                context,
                "db",
                error.to_string(),
                json!({}),
            );
            return Ok(());
        }
    };

    if key == FrameworkKey::Ue4ss && mode == Ue4ssMode::Workshop {
        emit_refusal(
            ctx,
            MessageType::FrameworkInstall,
            context,
            "framework_conflict",
            format!("{} is running UE4SS in workshop mode", target.id),
            json!({ "detail": "workshop" }),
        );
        return Ok(());
    }
    if matches!(key, FrameworkKey::PalSchema | FrameworkKey::Amity)
        && ue4ss_slot.is_none()
        && mode != Ue4ssMode::Standard
    {
        emit_refusal(
            ctx,
            MessageType::FrameworkInstall,
            context,
            "framework_required",
            format!("{} needs UE4SS installed first", key.display_name()),
            json!({ "framework": "ue4ss" }),
        );
        return Ok(());
    }
    if key == FrameworkKey::Ue4ss && spec.kind == TargetKind::NativeServer {
        match status::probe_layout(&target, Ue4ssMode::Standard) {
            Ok(probed) => {
                if let (Some(ue4ss_dir), Some(mods_dir)) = (
                    probed.ue4ss_dir.as_deref(),
                    probed.ue4ss_mods_dir.as_deref(),
                ) {
                    let expected = ue4ss_dir.join("Mods");
                    let case_insensitive = cfg!(any(windows, target_os = "macos"));
                    let expected_key =
                        normalize_physical_path(&expected.to_string_lossy(), case_insensitive);
                    let actual_key =
                        normalize_physical_path(&mods_dir.to_string_lossy(), case_insensitive);
                    if expected_key != actual_key {
                        emit_refusal(
                            ctx,
                            MessageType::FrameworkInstall,
                            context,
                            "mods_dir_mismatch",
                            format!(
                                "{}'s UE4SS mods directory does not match the expected path",
                                target.id
                            ),
                            json!({
                                "expected": native_separators(&expected.to_string_lossy(), cfg!(windows)),
                                "actual": native_separators(&mods_dir.to_string_lossy(), cfg!(windows)),
                            }),
                        );
                        return Ok(());
                    }
                }
            }
            Err(error) => {
                emit_refusal(
                    ctx,
                    MessageType::FrameworkInstall,
                    context,
                    "layout_error",
                    error.to_string(),
                    json!({}),
                );
                return Ok(());
            }
        }
    }

    let stored = if let Some(mod_version_id) = &data.mod_version_id {
        match ps_db::mod_library::get_version(db, mod_version_id).await {
            Ok(Some(row)) if row.mod_id == key.mod_id() => install::StoredFramework {
                installed_new: false,
                display: display_of(&row.source_ref, &row.version),
                version: row.version,
                mod_version_id: row.id,
            },
            Ok(_) => {
                emit_refusal(
                    ctx,
                    MessageType::FrameworkInstall,
                    context,
                    "version_not_of_mod",
                    format!("{mod_version_id} is not a version of {}", key.mod_id()),
                    json!({ "mod_version_id": mod_version_id }),
                );
                return Ok(());
            }
            Err(error) => {
                emit_refusal(
                    ctx,
                    MessageType::FrameworkInstall,
                    context,
                    "db",
                    error.to_string(),
                    json!({}),
                );
                return Ok(());
            }
        }
    } else {
        let request_id = deploy::backup::new_op_id();
        emit_progress(
            ctx.emitter,
            &request_id,
            &target.id,
            "resolving",
            0,
            "resolving the latest release",
        );
        let channel = data.channel.unwrap_or(Channel::Latest);
        let release = match services.frameworks.latest(key, channel, data.dev).await {
            Ok(release) => release,
            Err(error) => {
                emit_refusal(
                    ctx,
                    MessageType::FrameworkInstall,
                    context,
                    error.code(),
                    error.to_string(),
                    json!({}),
                );
                return Ok(());
            }
        };
        emit_progress(
            ctx.emitter,
            &request_id,
            &target.id,
            "downloading",
            0,
            "downloading the release",
        );
        let emitter = ctx.emitter;
        let progress_request_id = request_id.clone();
        let progress_target_id = target.id.clone();
        let last_pct = std::sync::Mutex::new(None::<u8>);
        let progress = move |got: u64, total: Option<u64>| {
            let pct = total
                .map(|total| (((got * 100) / total.max(1)).min(99)) as u8)
                .unwrap_or(0);
            let mut last_pct = last_pct.lock().expect("progress mutex poisoned");
            if *last_pct == Some(pct) {
                return;
            }
            *last_pct = Some(pct);
            emit_progress(
                emitter,
                &progress_request_id,
                &progress_target_id,
                "downloading",
                pct,
                "downloading the release",
            );
        };
        let stored =
            match install::store_release(db, library, &*services.frameworks, &release, &progress)
                .await
            {
                Ok(stored) => stored,
                Err(error) => {
                    emit_refusal(
                        ctx,
                        MessageType::FrameworkInstall,
                        context,
                        error.code(),
                        error.to_string(),
                        json!({}),
                    );
                    return Ok(());
                }
            };
        emit_progress(
            ctx.emitter,
            &request_id,
            &target.id,
            "storing",
            100,
            "storing the release",
        );
        stored
    };

    let target_id = target.id.clone();
    let previous_slot = match ps_db::mod_profiles::framework_of(db, &target_id, key.as_str()).await
    {
        Ok(slot) => slot,
        Err(error) => {
            emit_refusal(
                ctx,
                MessageType::FrameworkInstall,
                context,
                "db",
                error.to_string(),
                json!({}),
            );
            return Ok(());
        }
    };
    let previous_mode = target.ue4ss_mode.clone();

    if target.ue4ss_mode == "none" && (key == FrameworkKey::Ue4ss || mode == Ue4ssMode::Standard) {
        if let Err(error) = ps_db::mod_targets::set_ue4ss_mode(db, &target_id, "standard").await {
            emit_refusal(
                ctx,
                MessageType::FrameworkInstall,
                context,
                "db",
                error.to_string(),
                json!({}),
            );
            return Ok(());
        }
    }
    if let Err(error) =
        ps_db::mod_profiles::set_framework(db, &target_id, key.as_str(), &stored.mod_version_id)
            .await
    {
        let _ = restore_framework_slot(db, &target_id, key, previous_slot.as_ref(), &previous_mode)
            .await;
        emit_refusal(
            ctx,
            MessageType::FrameworkInstall,
            context,
            "db",
            error.to_string(),
            json!({}),
        );
        return Ok(());
    }
    let target = match ps_db::mod_targets::get(db, &target_id).await {
        Ok(Some(target)) => target,
        Ok(None) => {
            let _ =
                restore_framework_slot(db, &target_id, key, previous_slot.as_ref(), &previous_mode)
                    .await;
            emit_refusal(
                ctx,
                MessageType::FrameworkInstall,
                context,
                "db",
                format!("target {target_id} vanished during install"),
                json!({}),
            );
            return Ok(());
        }
        Err(error) => {
            let _ =
                restore_framework_slot(db, &target_id, key, previous_slot.as_ref(), &previous_mode)
                    .await;
            emit_refusal(
                ctx,
                MessageType::FrameworkInstall,
                context,
                "db",
                error.to_string(),
                json!({}),
            );
            return Ok(());
        }
    };

    let profile = match ps_db::mod_profiles::active_for_target(db, &target_id).await {
        Ok(Some(profile)) => profile,
        Ok(None) => {
            let _ =
                restore_framework_slot(db, &target_id, key, previous_slot.as_ref(), &previous_mode)
                    .await;
            emit_refusal(
                ctx,
                MessageType::FrameworkInstall,
                context,
                "no_active_profile",
                format!("target {target_id} has no active profile"),
                json!({}),
            );
            return Ok(());
        }
        Err(error) => {
            let _ =
                restore_framework_slot(db, &target_id, key, previous_slot.as_ref(), &previous_mode)
                    .await;
            emit_refusal(
                ctx,
                MessageType::FrameworkInstall,
                context,
                "db",
                error.to_string(),
                json!({}),
            );
            return Ok(());
        }
    };

    let mut occupants: Vec<String> = Vec::new();
    match deploy::apply::plan_for(db, &target, &profile.id).await {
        Ok(_) => {}
        Err(deploy::apply::ApplyError::Preflight(PreflightError::DestinationConflict {
            path,
            mod_version_ids,
        })) => {
            let _ =
                restore_framework_slot(db, &target_id, key, previous_slot.as_ref(), &previous_mode)
                    .await;
            emit_refusal(
                ctx,
                MessageType::FrameworkInstall,
                context,
                "destination_conflict",
                format!("two mod versions resolve to {path}"),
                json!({
                    "path": native_separators(&path, cfg!(windows)),
                    "mod_version_ids": mod_version_ids,
                }),
            );
            return Ok(());
        }
        Err(deploy::apply::ApplyError::Preflight(PreflightError::UnmanagedOccupant { paths })) => {
            occupants = paths;
        }
        Err(_) => {}
    }

    let selection = if data.replace {
        let replace_paths: Vec<PathBuf> = occupants.iter().map(PathBuf::from).collect();
        selection_of(
            run_apply(
                services,
                library,
                db,
                ctx.emitter,
                &target,
                &replace_paths,
                true,
            )
            .await,
        )
    } else {
        apply_after_selection(services, library, db, ctx.emitter, &target).await
    };

    ctx.emitter.emit(
        MessageType::FrameworkInstall,
        &json!({
            "target_id": target_id,
            "key": key.as_str(),
            "mod_version_id": stored.mod_version_id,
            "version": stored.version,
            "display": stored.display,
            "installed_new": stored.installed_new,
            "request_id": selection.request_id,
            "pending": selection.pending,
            "apply": selection.apply,
        }),
    );
    Ok(())
}
