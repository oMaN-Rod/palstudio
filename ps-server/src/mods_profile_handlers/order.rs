//! Wire handlers that reorder a profile's mods by kind and set its options.

use serde_json::json;

use crate::dispatcher::HandlerCtx;
use crate::handler_error::HandlerError;
use crate::messages::MessageType;
use crate::mods_handlers::{
    apply_after_selection, emit_refusal, profile_json, target_or_refusal, SelectionApply,
};
use crate::services::mods::LibraryPaths;
use crate::services::ServerServices;

use super::manage::profile_or_refusal;

#[derive(Debug, serde::Deserialize)]
pub struct ProfileReorderData {
    pub target_id: String,
    #[serde(default)]
    pub profile_id: Option<String>,
    pub kind: String,
    pub ordered_mod_ids: Vec<String>,
}

#[derive(Debug, serde::Deserialize)]
pub struct ProfileSetOptionsData {
    pub target_id: String,
    #[serde(default)]
    pub profile_id: Option<String>,
    #[serde(default)]
    pub ue4ss_control_mode: Option<String>,
    #[serde(default)]
    pub force_order_ue4ss: Option<bool>,
    #[serde(default)]
    pub force_order_palschema: Option<bool>,
}

/// `None` when `kind` has no user-set order.
fn kind_matches(kind: &str, mod_type: &str) -> Option<bool> {
    match kind {
        "ue4ss" => Some(matches!(mod_type, "ue4ss" | "hybrid")),
        "palschema" => Some(mod_type == "palschema"),
        _ => None,
    }
}

async fn entries_of_kind(
    db: &dyn ps_db::DbDriver,
    profile_id: &str,
    kind: &str,
) -> Result<Vec<ps_db::mod_profiles::ProfileModRow>, ps_db::DbError> {
    let mut entries = Vec::new();
    for entry in ps_db::mod_profiles::mods_of(db, profile_id).await? {
        let mod_type = ps_db::mod_library::get_mod(db, &entry.mod_id)
            .await?
            .map(|row| row.mod_type)
            .unwrap_or_default();
        if kind_matches(kind, &mod_type) == Some(true) {
            entries.push(entry);
        }
    }
    Ok(entries)
}

/// The `load_order` values a reorder hands out, smallest first. Reusing the
/// entries' own values leaves every other kind's position untouched; tied values
/// (adopted mods can share one) are spread upward from the smallest first.
fn order_slots(entries: &[ps_db::mod_profiles::ProfileModRow]) -> Vec<i64> {
    let mut slots: Vec<i64> = entries.iter().map(|entry| entry.load_order).collect();
    slots.sort_unstable();
    if slots.windows(2).any(|pair| pair[0] == pair[1]) {
        let min = slots.first().copied().unwrap_or(0);
        slots = (0..slots.len() as i64).map(|offset| min + offset).collect();
    }
    slots
}

pub async fn handle_profile_reorder(
    services: &ServerServices,
    library: &LibraryPaths,
    data: ProfileReorderData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let message_type = MessageType::ProfileReorder;
    let mut context = json!({
        "target_id": data.target_id,
        "profile_id": data.profile_id,
        "kind": data.kind,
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
        data.profile_id.as_deref(),
    )
    .await
    else {
        return Ok(());
    };
    context["profile_id"] = json!(profile.id);
    if kind_matches(&data.kind, "").is_none() {
        emit_refusal(
            ctx,
            message_type,
            context,
            "invalid_kind",
            format!("{} mods have no order to set", data.kind),
            json!({ "kind": data.kind }),
        );
        return Ok(());
    }
    let db = &*ctx.app.driver;
    let entries = match entries_of_kind(db, &profile.id, &data.kind).await {
        Ok(entries) => entries,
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
    let mut requested: Vec<&str> = data.ordered_mod_ids.iter().map(String::as_str).collect();
    requested.sort_unstable();
    let mut expected: Vec<&str> = entries.iter().map(|entry| entry.mod_id.as_str()).collect();
    expected.sort_unstable();
    if requested != expected {
        emit_refusal(
            ctx,
            message_type,
            context,
            "invalid_order",
            format!(
                "the order must list each of {}'s {} mods exactly once",
                profile.id, data.kind
            ),
            json!({
                "expected": entries.iter().map(|entry| &entry.mod_id).collect::<Vec<_>>(),
            }),
        );
        return Ok(());
    }

    let reordered = async {
        for (mod_id, load_order) in data.ordered_mod_ids.iter().zip(order_slots(&entries)) {
            if let Some(entry) = entries.iter().find(|entry| &entry.mod_id == mod_id) {
                ps_db::mod_profiles::set_mod(
                    db,
                    &ps_db::mod_profiles::ProfileModRow {
                        load_order,
                        ..entry.clone()
                    },
                )
                .await?;
            }
        }
        Ok::<(), ps_db::DbError>(())
    }
    .await;
    if let Err(error) = reordered {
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
            "kind": data.kind,
            "ordered_mod_ids": data.ordered_mod_ids,
            "request_id": selection.request_id,
            "pending": selection.pending,
            "apply": selection.apply,
        }),
    );
    Ok(())
}

pub async fn handle_profile_set_options(
    services: &ServerServices,
    library: &LibraryPaths,
    data: ProfileSetOptionsData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let message_type = MessageType::ProfileSetOptions;
    let mut context = json!({ "target_id": data.target_id, "profile_id": data.profile_id });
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
        data.profile_id.as_deref(),
    )
    .await
    else {
        return Ok(());
    };
    context["profile_id"] = json!(profile.id);
    if let Some(mode) = data.ue4ss_control_mode.as_deref() {
        if !matches!(mode, "enabled_txt" | "mods_txt") {
            emit_refusal(
                ctx,
                message_type,
                context,
                "invalid_option",
                format!("{mode} is not a UE4SS control mode"),
                json!({ "ue4ss_control_mode": mode }),
            );
            return Ok(());
        }
    }

    let db = &*ctx.app.driver;
    let updated = async {
        ps_db::mod_profiles::set_options(
            db,
            &profile.id,
            data.ue4ss_control_mode
                .as_deref()
                .unwrap_or(&profile.ue4ss_control_mode),
            data.force_order_ue4ss.unwrap_or(profile.force_order_ue4ss),
            data.force_order_palschema
                .unwrap_or(profile.force_order_palschema),
        )
        .await?;
        let updated = ps_db::mod_profiles::get(db, &profile.id)
            .await?
            .ok_or_else(|| {
                ps_db::DbError::Other(format!(
                    "profile {} vanished after setting options",
                    profile.id
                ))
            })?;
        profile_json(db, &updated).await
    }
    .await;
    let updated = match updated {
        Ok(updated) => updated,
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
            "profile": updated,
            "request_id": selection.request_id,
            "pending": selection.pending,
            "apply": selection.apply,
        }),
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(load_orders: &[i64]) -> Vec<ps_db::mod_profiles::ProfileModRow> {
        load_orders
            .iter()
            .enumerate()
            .map(|(index, load_order)| ps_db::mod_profiles::ProfileModRow {
                profile_id: "client-steam/default".to_string(),
                mod_id: format!("mod-{index}"),
                mod_version_id: None,
                enabled: true,
                load_order: *load_order,
            })
            .collect()
    }

    #[test]
    fn distinct_load_orders_are_reused_smallest_first() {
        assert_eq!(order_slots(&entries(&[7, 2, 5])), [2, 5, 7]);
    }

    #[test]
    fn tied_load_orders_spread_up_from_the_smallest() {
        assert_eq!(order_slots(&entries(&[4, 4, 9])), [4, 5, 6]);
    }
}
