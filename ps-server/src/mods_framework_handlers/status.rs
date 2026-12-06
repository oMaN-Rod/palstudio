//! Wire handler that reports a target's frameworks: what is installed, what
//! the library holds and what the release source offers as an update.

use serde_json::{json, Value};

use crate::dispatcher::HandlerCtx;
use crate::handler_error::HandlerError;
use crate::messages::MessageType;
use crate::mods_handlers::{emit_refusal, target_or_refusal};
use crate::services::mods::frameworks::install::display_of;
use crate::services::mods::frameworks::source::Channel;
use crate::services::mods::frameworks::status;
use crate::services::ServerServices;

use ps_core::mods::FrameworkKey;

#[derive(Debug, serde::Deserialize)]
pub struct FrameworkStatusData {
    pub target_id: String,
    #[serde(default)]
    pub check_latest: bool,
    #[serde(default)]
    pub channel: Option<Channel>,
    #[serde(default)]
    pub dev: bool,
}

/// Every stored version of `key`'s library mod, oldest-installed order (see
/// `ps_db::mod_library::versions_of`), each with the display string its
/// `source_ref` carries or, absent that, its raw version.
pub async fn library_versions(
    db: &dyn ps_db::DbDriver,
    key: FrameworkKey,
) -> Result<Vec<Value>, ps_db::DbError> {
    let rows = ps_db::mod_library::versions_of(db, &key.mod_id()).await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let display = display_of(&row.source_ref, &row.version);
            json!({
                "mod_version_id": row.id,
                "version": row.version,
                "display": display,
                "installed_at": row.installed_at,
                "is_current": row.is_current,
            })
        })
        .collect())
}

pub(super) fn status_error_refusal(error: &status::StatusError) -> (&'static str, String) {
    match error {
        status::StatusError::Docker => ("not_supported_on_target", error.to_string()),
        status::StatusError::Db(_) => ("db", error.to_string()),
        status::StatusError::Layout(_) => ("layout_error", error.to_string()),
    }
}

pub async fn handle_framework_status(
    services: &ServerServices,
    data: FrameworkStatusData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let context = json!({ "target_id": data.target_id });
    let Some(target) = target_or_refusal(
        ctx,
        MessageType::FrameworkStatus,
        &data.target_id,
        context.clone(),
    )
    .await?
    else {
        return Ok(());
    };

    let db = &*ctx.app.driver;
    let detection = match status::detect(db, &target).await {
        Ok(detection) => detection,
        Err(error) => {
            let (code, message) = status_error_refusal(&error);
            emit_refusal(
                ctx,
                MessageType::FrameworkStatus,
                context,
                code,
                message,
                json!({}),
            );
            return Ok(());
        }
    };

    let channel = data.channel.unwrap_or(Channel::Latest);
    let mut frameworks = Vec::with_capacity(detection.installed.len());
    for (key, installed) in &detection.installed {
        let library = match library_versions(db, *key).await {
            Ok(library) => library,
            Err(error) => {
                emit_refusal(
                    ctx,
                    MessageType::FrameworkStatus,
                    context,
                    "db",
                    error.to_string(),
                    json!({}),
                );
                return Ok(());
            }
        };

        let mut latest = None;
        let mut latest_error = None;
        let mut latest_version = None;
        // The Amity package is on disk or absent, so asking costs no request.
        if data.check_latest || *key == FrameworkKey::Amity {
            match services.frameworks.latest(*key, channel, data.dev).await {
                Ok(release) => {
                    let in_library = library.iter().any(|entry| {
                        entry.get("version").and_then(Value::as_str)
                            == Some(release.version.as_str())
                    });
                    latest_version = Some(release.version.clone());
                    latest = Some(json!({
                        "version": release.version,
                        "display": release.display,
                        "in_library": in_library,
                    }));
                }
                Err(error) => {
                    latest_error =
                        Some(json!({ "code": error.code(), "message": error.to_string() }));
                }
            }
        }

        let update_available = installed.present
            && latest_version
                .as_deref()
                .is_some_and(|latest| installed.version.as_deref() != Some(latest));

        frameworks.push(json!({
            "key": key.as_str(),
            "name": key.display_name(),
            "installed": installed,
            "library": library,
            "latest": latest,
            "latest_error": latest_error,
            "update_available": update_available,
        }));
    }

    ctx.emitter.emit(
        MessageType::FrameworkStatus,
        &json!({
            "target_id": data.target_id,
            "ue4ss_mode": detection.ue4ss_mode,
            "hazards": detection.hazards,
            "frameworks": frameworks,
        }),
    );
    Ok(())
}
