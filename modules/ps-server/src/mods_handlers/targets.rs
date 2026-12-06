//! Wire handlers for the mod-target messages: listing, detecting, adding,
//! removing and scanning targets.

use serde_json::{json, Value};

use crate::dispatcher::HandlerCtx;
use crate::handler_error::HandlerError;
use crate::messages::MessageType;
use crate::services::mods::{detect, layout, library, paths::LibraryPaths, scan};
use crate::services::ServerServices;

use ps_db::mod_targets::ModTarget;

use super::{
    apply_lock_or_refusal, emit_refusal, native_path, native_paths, target_or_refusal, TargetIdData,
};
#[derive(Debug, serde::Deserialize)]
pub struct TargetScanData {
    pub target_id: String,
    #[serde(default)]
    pub candidates_only: bool,
}

#[derive(Debug, serde::Deserialize)]
pub struct TargetAddData {
    pub root_path: String,
    #[serde(default)]
    pub name: Option<String>,
}

fn native_report(mut report: scan::ScanReport) -> scan::ScanReport {
    for file in &mut report.files {
        file.path = native_path(&file.path);
    }
    for candidate in &mut report.candidates {
        candidate.root = native_path(&candidate.root);
        candidate.files = native_paths(&candidate.files);
    }
    report.drifted = native_paths(&report.drifted);
    report.missing = native_paths(&report.missing);
    report.unreadable = native_paths(&report.unreadable);
    report
}

fn target_json(target: &ModTarget) -> Value {
    let layout = layout::layout_for(target).ok();
    serde_json::json!({
        "id": target.id,
        "kind": target.kind,
        "server_id": target.server_id,
        "name": target.name,
        "root_path": native_path(&target.root_path),
        "platform": target.platform,
        "ue4ss_mode": target.ue4ss_mode,
        "layout_overrides": serde_json::from_str::<Value>(&target.layout_overrides)
            .unwrap_or(Value::Null),
        "detected": serde_json::from_str::<Value>(&target.detected).unwrap_or(Value::Null),
        "last_scanned_at": target.last_scanned_at,
        // A target whose layout will not resolve is still listed. The UI has to be
        // able to show it in order to let the user fix it.
        "layout": layout.map(|l| serde_json::json!({
            "ue4ss_mods_dir": l.ue4ss_mods_dir,
            "palschema_mods_dir": l.palschema_mods_dir,
            "paks_mods_dir": l.paks_mods_dir,
            "logicmods_dir": l.logicmods_dir,
            "nativemods_dir": l.nativemods_dir,
            "workshop_local_dir": l.workshop_local_dir,
            "mods_txt": l.mods_txt,
            "palmodsettings_ini": l.palmodsettings_ini,
        })),
    })
}

pub async fn handle_mod_target_list(
    _data: Value,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    match ps_db::mod_targets::list(&*ctx.app.driver).await {
        Ok(targets) => {
            let json: Vec<Value> = targets.iter().map(target_json).collect();
            ctx.emitter.emit(
                MessageType::ModTargetList,
                &serde_json::json!({ "targets": json }),
            );
        }
        Err(error) => emit_refusal(
            ctx,
            MessageType::ModTargetList,
            serde_json::json!({}),
            "db",
            error.to_string(),
            json!({}),
        ),
    }
    Ok(())
}

pub async fn handle_mod_target_detect(
    _data: Value,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let detected: Vec<Value> = detect::find_installs()
        .iter()
        .map(|d| {
            serde_json::json!({
                "root": d.root,
                "platform": d.platform,
                "ue4ss_mode": d.ue4ss_mode,
                "hazards": d.hazards,
                "source": d.source,
            })
        })
        .collect();
    ctx.emitter.emit(
        MessageType::ModTargetDetect,
        &serde_json::json!({ "detected": detected }),
    );
    Ok(())
}

pub async fn handle_mod_target_add(
    data: TargetAddData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let root_path = if data.root_path == "__select__" {
        if !ctx.app.config.desktop_mode {
            emit_refusal(
                ctx,
                MessageType::ModTargetAdd,
                json!({ "root_path": data.root_path }),
                "desktop_only",
                "desktop mode is required to browse for a folder".to_string(),
                json!({}),
            );
            return Ok(());
        }
        match ctx.app.dialogs.pick_folder(None).await {
            Some(picked) => picked.to_string_lossy().into_owned(),
            None => {
                ctx.emitter.emit(
                    MessageType::ModTargetAdd,
                    &json!({ "root_path": data.root_path, "canceled": true }),
                );
                return Ok(());
            }
        }
    } else {
        data.root_path.clone()
    };
    let context = serde_json::json!({ "root_path": root_path });
    let picked = std::path::Path::new(&root_path);
    let described = detect::normalise_root(picked)
        .and_then(|root| detect::describe(&root, "manual").map(|d| (root, d)));
    let Some((root, described)) = described else {
        emit_refusal(
            ctx,
            MessageType::ModTargetAdd,
            context,
            "not_an_install",
            format!("{} is not a Palworld installation", picked.display()),
            json!({}),
        );
        return Ok(());
    };
    let name = data.name.unwrap_or_else(|| {
        root.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Palworld".to_string())
    });
    match detect::register(&*ctx.app.driver, &described, &name).await {
        Ok(target) => ctx.emitter.emit(
            MessageType::ModTargetAdd,
            &serde_json::json!({ "target": target_json(&target) }),
        ),
        Err(error) => emit_refusal(
            ctx,
            MessageType::ModTargetAdd,
            context,
            "register_failed",
            error.to_string(),
            json!({}),
        ),
    }
    Ok(())
}

pub async fn handle_mod_target_remove(
    services: &ServerServices,
    library: &LibraryPaths,
    data: TargetIdData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let context = serde_json::json!({ "target_id": data.target_id });
    let Some(target) = target_or_refusal(
        ctx,
        MessageType::ModTargetRemove,
        &data.target_id,
        context.clone(),
    )
    .await?
    else {
        return Ok(());
    };
    let Some(_apply_guard) = apply_lock_or_refusal(
        ctx,
        library,
        &target,
        MessageType::ModTargetRemove,
        context.clone(),
    ) else {
        return Ok(());
    };
    // Server targets are recreated on every startup by
    // `mod_target_service::ensure_all`; removing one here would reappear and
    // orphan its deployment rows in the meantime.
    if target.kind == "server" {
        emit_refusal(
            ctx,
            MessageType::ModTargetRemove,
            context,
            "server_target",
            format!(
                "{} belongs to a server and cannot be removed here; delete the server instead",
                target.id
            ),
            json!({}),
        );
        return Ok(());
    }
    match ps_db::mod_targets::remove(&*ctx.app.driver, &data.target_id).await {
        Ok(removed) => {
            if let Err(error) = library::drop_released(&*ctx.app.driver, &data.target_id).await {
                tracing::warn!(%error, target_id = %data.target_id, "failed to drop released workshop packages");
            }
            services.verification.remove(&data.target_id);
            ctx.emitter.emit(
                MessageType::ModTargetRemove,
                &serde_json::json!({ "target_id": data.target_id, "removed": removed }),
            );
        }
        Err(error) => emit_refusal(
            ctx,
            MessageType::ModTargetRemove,
            context,
            "db",
            error.to_string(),
            json!({}),
        ),
    }
    Ok(())
}

pub async fn handle_mod_target_scan(
    data: TargetScanData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let Some(target) = target_or_refusal(
        ctx,
        MessageType::ModTargetScan,
        &data.target_id,
        json!({ "target_id": data.target_id }),
    )
    .await?
    else {
        return Ok(());
    };
    match scan::scan_with(&*ctx.app.driver, &target, data.candidates_only).await {
        Ok(report) => ctx.emitter.emit(
            MessageType::ModTargetScan,
            &serde_json::to_value(native_report(report)).unwrap_or(Value::Null),
        ),
        Err(error) => emit_refusal(
            ctx,
            MessageType::ModTargetScan,
            serde_json::json!({ "target_id": data.target_id }),
            "scan_failed",
            error.to_string(),
            json!({}),
        ),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_listed_target_carries_its_paths_in_the_hosts_separators() {
        let target = ModTarget {
            id: "client-palworld".to_string(),
            kind: "client".to_string(),
            server_id: None,
            name: "Steam".to_string(),
            root_path: r"D:\Games\Steam\steamapps/common/Palworld".to_string(),
            platform: "win64".to_string(),
            ue4ss_mode: "standard".to_string(),
            layout_overrides: "{}".to_string(),
            detected: "{}".to_string(),
            last_scanned_at: None,
            created_at: String::new(),
            updated_at: String::new(),
        };

        let json = target_json(&target);

        let layout = json["layout"].as_object().expect("the layout resolves");
        if cfg!(windows) {
            assert_eq!(
                json["root_path"],
                r"D:\Games\Steam\steamapps\common\Palworld"
            );
            for (key, value) in layout {
                let path = value.as_str().unwrap_or_default();
                assert!(!path.contains('/'), "{key}: {path}");
            }
            assert_eq!(
                layout["paks_mods_dir"],
                r"D:\Games\Steam\steamapps\common\Palworld\Pal\Content\Paks\~mods"
            );
        } else {
            assert_eq!(json["root_path"], target.root_path);
        }
    }
}
