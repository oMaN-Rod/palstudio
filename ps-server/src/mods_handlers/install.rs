//! Wire handlers for analyzing and installing mod archives onto a target,
//! plus the shared install-to-reply machinery other handler files reuse.

use serde_json::{json, Value};

use crate::desktop_dialogs::FileDialogRequest;
use crate::dispatcher::HandlerCtx;
use crate::handler_error::HandlerError;
use crate::messages::MessageType;
use crate::services::mods::{install, layout, library, paths::LibraryPaths};

use ps_db::mod_targets::ModTarget;

use super::apply::{enable_refusal, Refusal};
use super::{emit_refusal, error_object, target_or_refusal};

/// Every extension `extract::sniff_format` recognises by magic bytes, plus the
/// loose-file kinds `install.rs` stages as a single-file "archive" when the
/// format sniff comes back `Unknown`.
const ARCHIVE_EXTENSIONS: &[&str] = &["zip", "7z", "rar", "tar", "gz", "tgz", "pak", "lua", "dll"];

#[derive(Debug, serde::Deserialize)]
pub struct AnalyzeData {
    pub path: String,
    pub target_id: String,
}

pub(crate) fn default_true() -> bool {
    true
}

#[derive(Debug, serde::Deserialize)]
pub struct InstallData {
    pub path: String,
    pub target_id: String,
    #[serde(default)]
    pub custom_name: Option<String>,
    #[serde(default)]
    pub accept_defaults: bool,
    #[serde(default = "default_true")]
    pub enable: bool,
}

/// Resolves an archive path field, following the `"__select__"` convention.
/// `None` means a reply was already emitted (a refusal or a cancellation) and
/// the caller should return without doing anything else. `target_id` is
/// echoed on every reply this emits, so the caller must have already
/// confirmed it names a real target. `filter` is the picker's file type name
/// and extensions.
pub(crate) async fn resolve_archive_path(
    ctx: &mut HandlerCtx<'_>,
    message_type: MessageType,
    target_id: &str,
    path: &str,
    filter: (&'static str, &'static [&'static str]),
) -> Option<String> {
    if path == "__select__" {
        if !ctx.app.config.desktop_mode {
            emit_refusal(
                ctx,
                message_type,
                json!({ "target_id": target_id, "path": path }),
                "desktop_only",
                "desktop mode is required to browse for a file".to_string(),
                json!({}),
            );
            return None;
        }
        let picked = ctx
            .app
            .dialogs
            .pick_file(FileDialogRequest {
                filter_name: filter.0,
                filter_extensions: filter.1,
                initial_directory: None,
            })
            .await;
        return match picked {
            Some(picked) => Some(picked.to_string_lossy().into_owned()),
            None => {
                ctx.emitter.emit(
                    message_type,
                    &json!({ "target_id": target_id, "path": path, "canceled": true }),
                );
                None
            }
        };
    }
    let candidate = std::path::Path::new(path);
    if !candidate.is_absolute() || !candidate.is_file() {
        emit_refusal(
            ctx,
            message_type,
            json!({ "target_id": target_id, "path": path }),
            "invalid_path",
            format!("{path} is not an absolute path to an existing file"),
            json!({}),
        );
        return None;
    }
    Some(path.to_string())
}

pub(crate) fn install_error_code(error: &install::InstallError) -> &'static str {
    match error {
        install::InstallError::Extract(_) => "extract_failed",
        install::InstallError::Library(_) => "library_error",
        install::InstallError::NothingRouted => "nothing_routed",
        install::InstallError::AlreadyManaged(_) => "already_managed",
        install::InstallError::Io(_) => "io_error",
        install::InstallError::NeedsDecisions(_) => "needs_decisions",
    }
}

fn install_request<'a>(
    archive: &'a std::path::Path,
    spec: &ps_core::mods::TargetSpec,
    custom_name: Option<&'a str>,
    accept_decisions: bool,
) -> install::InstallRequest<'a> {
    install::InstallRequest {
        archive,
        target_platform: spec.platform,
        target_kind: spec.kind,
        provenance: install::Provenance::Local,
        custom_name,
        keep_archive: true,
        accept_decisions,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ArchiveInstallOutcome {
    Installed,
    NeedsDecisions,
    Refused,
}

pub(crate) struct ArchiveInstall<'a> {
    pub message_type: MessageType,
    /// Echoed on the reply and on every refusal.
    pub context: Value,
    pub target: &'a ModTarget,
    pub spec: &'a ps_core::mods::TargetSpec,
    pub archive: &'a std::path::Path,
    pub provenance: install::Provenance<'a>,
    pub custom_name: Option<&'a str>,
    pub accept_defaults: bool,
    pub enable: bool,
}

fn reply_with(context: &Value, fields: Vec<(&'static str, Value)>) -> Value {
    let mut reply = match context {
        Value::Object(map) => map.clone(),
        _ => serde_json::Map::new(),
    };
    for (key, value) in fields {
        reply.insert(key.to_string(), value);
    }
    Value::Object(reply)
}

pub(crate) async fn install_archive_and_reply(
    ctx: &mut HandlerCtx<'_>,
    library: &LibraryPaths,
    request: ArchiveInstall<'_>,
) -> ArchiveInstallOutcome {
    let ArchiveInstall {
        message_type,
        context,
        target,
        spec,
        archive,
        provenance,
        custom_name,
        accept_defaults,
        enable,
    } = request;
    let app = std::sync::Arc::clone(ctx.app);
    let db = &*app.driver;
    let install_request = install::InstallRequest {
        archive,
        target_platform: spec.platform,
        target_kind: spec.kind,
        provenance,
        custom_name,
        keep_archive: true,
        accept_decisions: accept_defaults,
    };
    let installed = match install::install_archive(db, library, &install_request).await {
        Ok(installed) => installed,
        Err(install::InstallError::NeedsDecisions(manifest)) => {
            ctx.emitter.emit(
                message_type,
                &reply_with(
                    &context,
                    vec![("needs_decisions", json!(manifest.decisions))],
                ),
            );
            return ArchiveInstallOutcome::NeedsDecisions;
        }
        Err(install::InstallError::Library(library::LibraryError::AlreadyInstalled(
            version_id,
        ))) => {
            let mod_id = version_id
                .split_once('@')
                .map(|(mod_id, _)| mod_id.to_string())
                .unwrap_or_else(|| version_id.clone());
            emit_refusal(
                ctx,
                message_type,
                context,
                "already_installed",
                format!("{version_id} is already in the library"),
                json!({ "mod_id": mod_id, "version_id": version_id }),
            );
            return ArchiveInstallOutcome::Refused;
        }
        Err(error) => {
            let detail = match &error {
                install::InstallError::AlreadyManaged(mod_id) => json!({ "mod_id": mod_id }),
                _ => json!({}),
            };
            emit_refusal(
                ctx,
                message_type,
                context,
                install_error_code(&error),
                error.to_string(),
                detail,
            );
            return ArchiveInstallOutcome::Refused;
        }
    };

    // The version is already stored at this point: a failure past here must
    // never be reported as "install failed", or a retry would fail again with
    // `already_installed` while the UI still thinks nothing happened.
    let enable_error = if enable {
        match install_enable_refusal(db, target, &installed.mod_id).await {
            Err(error) => Some(error_object("db", error.to_string(), json!({}))),
            Ok(Some((code, message, detail))) => Some(error_object(code, message, detail)),
            Ok(None) => enable_in_active_profile(db, &target.id, &installed.mod_id, true)
                .await
                .err()
                .map(|error| error_object("db", error.to_string(), json!({}))),
        }
    } else {
        None
    };

    let mut fields = vec![
        ("mod_id", json!(installed.mod_id)),
        ("version_id", json!(installed.stored.version.id)),
        (
            "manifest",
            serde_json::to_value(&installed.manifest).unwrap_or(Value::Null),
        ),
    ];
    if let Some(enable_error) = enable_error {
        fields.push(("enable_error", enable_error));
    }
    ctx.emitter
        .emit(message_type, &reply_with(&context, fields));
    ArchiveInstallOutcome::Installed
}

/// Enables (or disables) a mod in the target's active profile. An entry that
/// already exists keeps its `load_order` and its pinned `mod_version_id`
/// (`None` still means "follow the mod's current version") -- only `enabled`
/// changes, so a reinstall or a plain toggle never reorders or unpins a user's
/// choice. A new entry is appended after the current highest `load_order`,
/// unpinned.
pub(crate) async fn enable_in_active_profile(
    db: &dyn ps_db::DbDriver,
    target_id: &str,
    mod_id: &str,
    enabled: bool,
) -> Result<ps_db::mod_profiles::ProfileModRow, ps_db::DbError> {
    let profile = ps_db::mod_profiles::active_for_target(db, target_id)
        .await?
        .ok_or_else(|| {
            ps_db::DbError::Other(format!("target {target_id} has no active profile"))
        })?;
    let existing = ps_db::mod_profiles::mods_of(db, &profile.id).await?;
    let entry = match existing.iter().find(|entry| entry.mod_id == mod_id) {
        Some(current) => ps_db::mod_profiles::ProfileModRow {
            profile_id: profile.id,
            mod_id: mod_id.to_string(),
            mod_version_id: current.mod_version_id.clone(),
            enabled,
            load_order: current.load_order,
        },
        None => {
            let load_order = existing
                .iter()
                .map(|entry| entry.load_order)
                .max()
                .map(|max| max + 1)
                .unwrap_or(0);
            ps_db::mod_profiles::ProfileModRow {
                profile_id: profile.id,
                mod_id: mod_id.to_string(),
                mod_version_id: None,
                enabled,
                load_order,
            }
        }
    };
    ps_db::mod_profiles::set_mod(db, &entry).await?;
    Ok(entry)
}

pub async fn handle_mod_analyze(
    data: AnalyzeData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let Some(target) = target_or_refusal(
        ctx,
        MessageType::ModAnalyze,
        &data.target_id,
        json!({ "target_id": data.target_id, "path": data.path }),
    )
    .await?
    else {
        return Ok(());
    };
    let Some(resolved_path) = resolve_archive_path(
        ctx,
        MessageType::ModAnalyze,
        &data.target_id,
        &data.path,
        ("Mod archives", ARCHIVE_EXTENSIONS),
    )
    .await
    else {
        return Ok(());
    };
    let spec = match layout::spec_for(&target) {
        Ok(spec) => spec,
        Err(error) => {
            emit_refusal(
                ctx,
                MessageType::ModAnalyze,
                json!({ "path": resolved_path, "target_id": data.target_id }),
                "layout_error",
                error.to_string(),
                json!({}),
            );
            return Ok(());
        }
    };
    let archive = std::path::PathBuf::from(&resolved_path);
    let request = install_request(&archive, &spec, None, true);
    match install::analyze_archive(&request).await {
        Ok(manifest) => ctx.emitter.emit(
            MessageType::ModAnalyze,
            &json!({ "path": resolved_path, "target_id": data.target_id, "manifest": manifest }),
        ),
        Err(error) => emit_refusal(
            ctx,
            MessageType::ModAnalyze,
            json!({ "path": resolved_path, "target_id": data.target_id }),
            install_error_code(&error),
            error.to_string(),
            json!({}),
        ),
    }
    Ok(())
}

pub async fn handle_mod_install(
    library: &LibraryPaths,
    data: InstallData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let Some(target) = target_or_refusal(
        ctx,
        MessageType::ModInstall,
        &data.target_id,
        json!({ "target_id": data.target_id, "path": data.path }),
    )
    .await?
    else {
        return Ok(());
    };
    let Some(resolved_path) = resolve_archive_path(
        ctx,
        MessageType::ModInstall,
        &data.target_id,
        &data.path,
        ("Mod archives", ARCHIVE_EXTENSIONS),
    )
    .await
    else {
        return Ok(());
    };
    let spec = match layout::spec_for(&target) {
        Ok(spec) => spec,
        Err(error) => {
            emit_refusal(
                ctx,
                MessageType::ModInstall,
                json!({ "path": resolved_path, "target_id": data.target_id }),
                "layout_error",
                error.to_string(),
                json!({}),
            );
            return Ok(());
        }
    };
    let archive = std::path::PathBuf::from(&resolved_path);
    install_archive_and_reply(
        ctx,
        library,
        ArchiveInstall {
            message_type: MessageType::ModInstall,
            context: json!({ "path": resolved_path, "target_id": data.target_id }),
            target: &target,
            spec: &spec,
            archive: &archive,
            provenance: install::Provenance::Local,
            custom_name: data.custom_name.as_deref(),
            accept_defaults: data.accept_defaults,
            enable: data.enable,
        },
    )
    .await;
    Ok(())
}

/// `enable_refusal` for the version `enable_in_active_profile` would keep pinned.
async fn install_enable_refusal(
    db: &dyn ps_db::DbDriver,
    target: &ModTarget,
    mod_id: &str,
) -> Result<Option<Refusal>, ps_db::DbError> {
    let pinned = match ps_db::mod_profiles::active_for_target(db, &target.id).await? {
        Some(profile) => ps_db::mod_profiles::mods_of(db, &profile.id)
            .await?
            .into_iter()
            .find(|entry| entry.mod_id == mod_id)
            .and_then(|entry| entry.mod_version_id),
        None => None,
    };
    enable_refusal(db, target, mod_id, pinned.as_deref()).await
}
