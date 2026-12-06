//! Wire handlers that create, rename, activate and delete a target's
//! profiles, plus the profile-resolution and naming helpers the other
//! profile concerns share.

use serde_json::{json, Value};

use crate::dispatcher::HandlerCtx;
use crate::handler_error::HandlerError;
use crate::messages::MessageType;
use crate::mods_handlers::{
    apply_after_selection, emit_refusal, profile_json, target_or_refusal, SelectionApply,
};
use crate::services::mods::LibraryPaths;
use crate::services::ServerServices;

pub(crate) const MAX_NAME_CHARS: usize = 64;

#[derive(Debug, serde::Deserialize)]
pub struct ProfileCreateData {
    pub target_id: String,
    pub name: String,
    #[serde(default)]
    pub copy_from: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
pub struct ProfileRenameData {
    pub target_id: String,
    pub profile_id: String,
    pub name: String,
}

#[derive(Debug, serde::Deserialize)]
pub struct ProfileRefData {
    pub target_id: String,
    pub profile_id: String,
}

/// Resolves `profile_id`, or the target's active profile when it is `None`. A
/// profile of another target is refused as not found.
pub(crate) async fn profile_or_refusal(
    ctx: &mut HandlerCtx<'_>,
    message_type: MessageType,
    context: Value,
    target_id: &str,
    profile_id: Option<&str>,
) -> Option<ps_db::mod_profiles::ProfileRow> {
    let db = &*ctx.app.driver;
    let found = match profile_id {
        Some(id) => ps_db::mod_profiles::get(db, id).await,
        None => ps_db::mod_profiles::active_for_target(db, target_id).await,
    };
    match found {
        Ok(Some(profile)) if profile.target_id == target_id => Some(profile),
        Ok(_) if profile_id.is_none() => {
            emit_refusal(
                ctx,
                message_type,
                context,
                "no_active_profile",
                format!("target {target_id} has no active profile"),
                json!({}),
            );
            None
        }
        Ok(_) => {
            let id = profile_id.unwrap_or_default();
            emit_refusal(
                ctx,
                message_type,
                context,
                "profile_not_found",
                format!("no profile {id} on target {target_id}"),
                json!({ "profile_id": id }),
            );
            None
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
            None
        }
    }
}

/// `Err` carries the refusal code and the conflicting profile id, if any.
pub(crate) async fn checked_name(
    db: &dyn ps_db::DbDriver,
    target_id: &str,
    name: &str,
    renaming: Option<&str>,
) -> Result<Result<String, (&'static str, Option<String>)>, ps_db::DbError> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_NAME_CHARS {
        return Ok(Err(("invalid_name", None)));
    }
    let holder = ps_db::mod_profiles::for_target(db, target_id)
        .await?
        .into_iter()
        .find(|p| {
            Some(p.id.as_str()) != renaming && p.name.to_lowercase() == trimmed.to_lowercase()
        });
    Ok(match holder {
        Some(holder) => Err(("name_taken", Some(holder.id))),
        None => Ok(trimmed.to_string()),
    })
}

pub(crate) async fn free_profile_id(
    db: &dyn ps_db::DbDriver,
    target_id: &str,
    name: &str,
) -> Result<String, ps_db::DbError> {
    let hyphenated = ps_core::mods::slugify(name).replace('_', "-");
    let slug = match hyphenated.trim_matches('-') {
        "" => "profile".to_string(),
        slug => slug.to_string(),
    };
    let mut candidate = format!("{target_id}/{slug}");
    let mut n = 2;
    while ps_db::mod_profiles::get(db, &candidate).await?.is_some() {
        candidate = format!("{target_id}/{slug}-{n}");
        n += 1;
    }
    Ok(candidate)
}

/// Runs `checked_name`, emitting its refusal and returning `None` when the name
/// cannot be used.
async fn name_or_refusal(
    ctx: &mut HandlerCtx<'_>,
    message_type: MessageType,
    context: Value,
    target_id: &str,
    name: &str,
    renaming: Option<&str>,
) -> Option<String> {
    let (code, message, detail) =
        match checked_name(&*ctx.app.driver, target_id, name, renaming).await {
            Ok(Ok(name)) => return Some(name),
            Ok(Err(("name_taken", holder))) => (
                "name_taken",
                format!("another profile of {target_id} is named {}", name.trim()),
                json!({ "profile_id": holder }),
            ),
            Ok(Err((code, _))) => (
                code,
                format!("a profile name is 1 to {MAX_NAME_CHARS} characters"),
                json!({}),
            ),
            Err(error) => ("db", error.to_string(), json!({})),
        };
    emit_refusal(ctx, message_type, context, code, message, detail);
    None
}

pub async fn handle_profile_create(
    data: ProfileCreateData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let message_type = MessageType::ProfileCreate;
    let context = json!({ "target_id": data.target_id, "name": data.name });
    let Some(target) =
        target_or_refusal(ctx, message_type, &data.target_id, context.clone()).await?
    else {
        return Ok(());
    };
    let Some(name) = name_or_refusal(
        ctx,
        message_type,
        context.clone(),
        &target.id,
        &data.name,
        None,
    )
    .await
    else {
        return Ok(());
    };
    let source = match data.copy_from.as_deref() {
        Some(id) => {
            match profile_or_refusal(ctx, message_type, context.clone(), &target.id, Some(id)).await
            {
                Some(source) => Some(source),
                None => return Ok(()),
            }
        }
        None => None,
    };

    let db = &*ctx.app.driver;
    let created = async {
        let id = free_profile_id(db, &target.id, &name).await?;
        let profile = ps_db::mod_profiles::create(
            db,
            &ps_db::mod_profiles::NewProfile {
                id,
                target_id: target.id.clone(),
                name,
                is_default: false,
            },
        )
        .await?;
        if let Some(source) = &source {
            for entry in ps_db::mod_profiles::mods_of(db, &source.id).await? {
                ps_db::mod_profiles::set_mod(
                    db,
                    &ps_db::mod_profiles::ProfileModRow {
                        profile_id: profile.id.clone(),
                        ..entry
                    },
                )
                .await?;
            }
        }
        profile_json(db, &profile).await
    }
    .await;
    match created {
        Ok(profile) => ctx.emitter.emit(
            message_type,
            &json!({ "target_id": target.id, "profile": profile }),
        ),
        Err(error) => emit_refusal(
            ctx,
            message_type,
            context,
            "db",
            error.to_string(),
            json!({}),
        ),
    }
    Ok(())
}

pub async fn handle_profile_rename(
    data: ProfileRenameData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let message_type = MessageType::ProfileRename;
    let context = json!({
        "target_id": data.target_id,
        "profile_id": data.profile_id,
        "name": data.name,
    });
    let Some(target) =
        target_or_refusal(ctx, message_type, &data.target_id, context.clone()).await?
    else {
        return Ok(());
    };
    let Some(profile) = profile_or_refusal(
        ctx,
        message_type,
        context.clone(),
        &target.id,
        Some(&data.profile_id),
    )
    .await
    else {
        return Ok(());
    };
    let Some(name) = name_or_refusal(
        ctx,
        message_type,
        context.clone(),
        &target.id,
        &data.name,
        Some(&profile.id),
    )
    .await
    else {
        return Ok(());
    };

    let db = &*ctx.app.driver;
    let renamed = async {
        ps_db::mod_profiles::rename(db, &profile.id, &name).await?;
        let profile = ps_db::mod_profiles::get(db, &profile.id)
            .await?
            .ok_or_else(|| {
                ps_db::DbError::Other(format!("profile {} vanished after rename", profile.id))
            })?;
        profile_json(db, &profile).await
    }
    .await;
    match renamed {
        Ok(profile) => ctx.emitter.emit(
            message_type,
            &json!({ "target_id": target.id, "profile": profile }),
        ),
        Err(error) => emit_refusal(
            ctx,
            message_type,
            context,
            "db",
            error.to_string(),
            json!({}),
        ),
    }
    Ok(())
}

pub async fn handle_profile_activate(
    services: &ServerServices,
    library: &LibraryPaths,
    data: ProfileRefData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let message_type = MessageType::ProfileActivate;
    let context = json!({ "target_id": data.target_id, "profile_id": data.profile_id });
    let Some(target) =
        target_or_refusal(ctx, message_type, &data.target_id, context.clone()).await?
    else {
        return Ok(());
    };
    let Some(profile) = profile_or_refusal(
        ctx,
        message_type,
        context.clone(),
        &target.id,
        Some(&data.profile_id),
    )
    .await
    else {
        return Ok(());
    };
    let db = &*ctx.app.driver;
    if let Err(error) = ps_db::mod_profiles::activate(db, &target.id, &profile.id).await {
        emit_refusal(
            ctx,
            message_type,
            context,
            "db",
            error.to_string(),
            json!({}),
        );
        return Ok(());
    }
    let selection = apply_after_selection(services, library, db, ctx.emitter, &target).await;
    ctx.emitter.emit(
        message_type,
        &json!({
            "target_id": target.id,
            "profile_id": profile.id,
            "request_id": selection.request_id,
            "pending": selection.pending,
            "apply": selection.apply,
        }),
    );
    Ok(())
}

pub async fn handle_profile_delete(
    services: &ServerServices,
    library: &LibraryPaths,
    data: ProfileRefData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let message_type = MessageType::ProfileDelete;
    let context = json!({ "target_id": data.target_id, "profile_id": data.profile_id });
    let Some(target) =
        target_or_refusal(ctx, message_type, &data.target_id, context.clone()).await?
    else {
        return Ok(());
    };
    let Some(profile) = profile_or_refusal(
        ctx,
        message_type,
        context.clone(),
        &target.id,
        Some(&data.profile_id),
    )
    .await
    else {
        return Ok(());
    };
    if profile.is_default {
        emit_refusal(
            ctx,
            message_type,
            context,
            "default_profile",
            format!(
                "{} is the default profile and cannot be deleted",
                profile.id
            ),
            json!({}),
        );
        return Ok(());
    }
    let db = &*ctx.app.driver;
    let active = match ps_db::mod_profiles::delete(db, &profile.id).await {
        Ok(active) => active,
        Err(error) => {
            emit_refusal(
                ctx,
                message_type,
                context,
                "db",
                error.to_string(),
                json!({}),
            );
            return Ok(());
        }
    };
    let selection = if profile.is_active {
        apply_after_selection(services, library, db, ctx.emitter, &target).await
    } else {
        SelectionApply::none()
    };
    ctx.emitter.emit(
        message_type,
        &json!({
            "target_id": target.id,
            "profile_id": profile.id,
            "deleted": true,
            "active_profile_id": active.id,
            "request_id": selection.request_id,
            "pending": selection.pending,
            "apply": selection.apply,
        }),
    );
    Ok(())
}
