//! Wire handler for adopting a hand-installed mod as a library entry.

use serde_json::json;

use crate::dispatcher::HandlerCtx;
use crate::handler_error::HandlerError;
use crate::messages::MessageType;
use crate::services::mods::{adopt, paths::LibraryPaths, scan};

use super::{emit_refusal, target_or_refusal};
#[derive(Debug, serde::Deserialize)]
pub struct AdoptData {
    pub target_id: String,
    pub candidate_name: String,
    #[serde(default)]
    pub source: Option<scan::CandidateSource>,
    #[serde(default)]
    pub root: Option<String>,
}

pub async fn handle_mod_adopt(
    library: &LibraryPaths,
    data: AdoptData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let context = serde_json::json!({
        "target_id": data.target_id,
        "candidate_name": data.candidate_name,
        "source": data.source,
        "root": data.root,
    });
    let Some(target) =
        target_or_refusal(ctx, MessageType::ModAdopt, &data.target_id, context.clone()).await?
    else {
        return Ok(());
    };
    let report = match scan::scan_with(&*ctx.app.driver, &target, true).await {
        Ok(report) => report,
        Err(error) => {
            emit_refusal(
                ctx,
                MessageType::ModAdopt,
                context,
                "scan_failed",
                error.to_string(),
                json!({}),
            );
            return Ok(());
        }
    };
    let case_insensitive = cfg!(any(windows, target_os = "macos"));
    let wanted_root = data.root.as_deref().map(|root| {
        let lexical = std::path::Path::new(root).components().all(|component| {
            !matches!(
                component,
                std::path::Component::ParentDir | std::path::Component::CurDir
            )
        });
        lexical.then(|| ps_core::mods::normalize_physical_path(root, case_insensitive))
    });
    let Some(candidate) = report.candidates.iter().find(|c| {
        c.name == data.candidate_name
            && data
                .source
                .as_ref()
                .is_none_or(|source| &c.source == source)
            && wanted_root.as_ref().is_none_or(|root| {
                root.as_deref()
                    == Some(
                        ps_core::mods::normalize_physical_path(&c.root, case_insensitive).as_str(),
                    )
            })
    }) else {
        emit_refusal(
            ctx,
            MessageType::ModAdopt,
            context,
            "not_a_candidate",
            format!(
                "{} is not an adoption candidate on {}",
                data.candidate_name, data.target_id
            ),
            json!({}),
        );
        return Ok(());
    };
    match adopt::adopt(&*ctx.app.driver, library, &target, candidate).await {
        Ok(adopted) => ctx.emitter.emit(
            MessageType::ModAdopt,
            &serde_json::json!({
                "target_id": data.target_id,
                "candidate_name": data.candidate_name,
                "source": data.source,
                "root": data.root,
                "mod_id": adopted.mod_id,
                "version_id": adopted.version_id,
                "files": adopted.files,
                "enabled": adopted.enabled,
            }),
        ),
        Err(error) => {
            let code = match &error {
                adopt::AdoptError::AlreadyManaged(_) => "already_managed",
                adopt::AdoptError::NoActiveProfile(_) => "no_active_profile",
                _ => "adopt_failed",
            };
            emit_refusal(
                ctx,
                MessageType::ModAdopt,
                context,
                code,
                error.to_string(),
                json!({}),
            );
        }
    }
    Ok(())
}
