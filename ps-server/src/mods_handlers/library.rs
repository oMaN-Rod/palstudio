//! Wire handlers for the mod library: listing and removing mods, plus the
//! holder scan that guards removals.

use serde_json::{json, Value};

use crate::dispatcher::HandlerCtx;
use crate::handler_error::HandlerError;
use crate::messages::MessageType;
use crate::services::mods::{deploy, library, paths::LibraryPaths};

use ps_db::mod_targets::ModTarget;

use super::emit_refusal;

#[derive(Debug, serde::Deserialize)]
pub struct ModIdData {
    pub mod_id: String,
}

fn version_json(version: &ps_db::mod_library::ModVersionRow) -> Value {
    let manifest: Value = serde_json::from_str(&version.manifest).unwrap_or(Value::Null);
    let size_bytes = library::version_size(version).ok();
    json!({
        "id": version.id,
        "mod_id": version.mod_id,
        "version": version.version,
        "archive_path": version.archive_path,
        "library_dir": version.library_dir,
        "manifest": manifest,
        "source_ref": version.source_ref,
        "installed_at": version.installed_at,
        "is_current": version.is_current,
        "size_bytes": size_bytes,
    })
}

async fn mod_json(
    db: &dyn ps_db::DbDriver,
    row: &ps_db::mod_library::ModRow,
) -> Result<Value, ps_db::DbError> {
    let versions = ps_db::mod_library::versions_of(db, &row.id).await?;
    let current = ps_db::mod_library::current_version(db, &row.id).await?;
    Ok(json!({
        "id": row.id,
        "name": row.name,
        "custom_name": row.custom_name,
        "mod_type": row.mod_type,
        "author": row.author,
        "summary": row.summary,
        "source_kind": row.source_kind,
        "source_ref": row.source_ref,
        "nexus_mod_id": row.nexus_mod_id,
        "ignored_version": row.ignored_version,
        "notes": row.notes,
        "created_at": row.created_at,
        "updated_at": row.updated_at,
        "versions": versions.iter().map(version_json).collect::<Vec<_>>(),
        "current_version_id": current.map(|v| v.id),
    }))
}

pub async fn handle_mod_list(_data: Value, ctx: &mut HandlerCtx<'_>) -> Result<(), HandlerError> {
    let db = &*ctx.app.driver;
    let rows = match ps_db::mod_library::list_mods(db).await {
        Ok(rows) => rows,
        Err(error) => {
            emit_refusal(
                ctx,
                MessageType::ModList,
                json!({}),
                "db",
                error.to_string(),
                json!({}),
            );
            return Ok(());
        }
    };
    let mut mods = Vec::with_capacity(rows.len());
    for row in &rows {
        match mod_json(db, row).await {
            Ok(value) => mods.push(value),
            Err(error) => {
                emit_refusal(
                    ctx,
                    MessageType::ModList,
                    json!({}),
                    "db",
                    error.to_string(),
                    json!({}),
                );
                return Ok(());
            }
        }
    }
    ctx.emitter
        .emit(MessageType::ModList, &json!({ "mods": mods }));
    Ok(())
}

/// The mod is refused while any profile of any target still holds it -- not
/// only the active one -- even though nothing has necessarily been deployed
/// yet: `mod_usage` alone only sees `deployment_files`/`target_frameworks`,
/// and a profile entry from `mod_install`'s `enable` step writes only
/// `profile_mods`. A database error partway through the scan refuses rather
/// than being treated as "not in use": a destructive operation must never
/// fail open.
pub async fn handle_mod_remove(
    library: &LibraryPaths,
    data: ModIdData,
    ctx: &mut HandlerCtx<'_>,
) -> Result<(), HandlerError> {
    let db = &*ctx.app.driver;
    let context = json!({ "mod_id": data.mod_id });

    let subscribed = match library::is_subscribed_mod(db, &data.mod_id).await {
        Ok(subscribed) => subscribed,
        Err(error) => {
            emit_refusal(
                ctx,
                MessageType::ModRemove,
                context,
                "db",
                error.to_string(),
                json!({}),
            );
            return Ok(());
        }
    };
    let holders = match holders_of(db, &data.mod_id).await {
        Ok(holders) => holders,
        Err(error) => {
            emit_refusal(
                ctx,
                MessageType::ModRemove,
                context,
                "db",
                error.to_string(),
                json!({}),
            );
            return Ok(());
        }
    };
    remove_held(library, &data.mod_id, subscribed, holders, ctx).await;
    Ok(())
}

pub(crate) struct Holder {
    target_id: String,
    target_name: String,
    profile_id: String,
    profile_name: String,
    enabled: bool,
}

pub(crate) struct Holders {
    deployed_anywhere: bool,
    deployed: Vec<String>,
    frameworks: Vec<String>,
    targets: std::collections::BTreeSet<String>,
    profiles: std::collections::BTreeSet<String>,
    holders: Vec<Holder>,
    all_targets: Vec<ModTarget>,
}

impl Holders {
    fn in_use(&self, subscribed: bool) -> bool {
        !(subscribed && !self.deployed_anywhere)
            && (!self.targets.is_empty() || !self.profiles.is_empty())
    }

    fn target_name(&self, target_id: &str) -> String {
        self.all_targets
            .iter()
            .find(|target| target.id == target_id)
            .map_or_else(|| target_id.to_string(), |target| target.name.clone())
    }

    fn usage(&self) -> Value {
        json!({
            "targets": self.targets.iter().collect::<Vec<_>>(),
            "profiles": self.profiles.iter().collect::<Vec<_>>(),
            "holders": self.holders.iter().map(|holder| json!({
                "target_id": holder.target_id,
                "target_name": holder.target_name,
                "profile_id": holder.profile_id,
                "profile_name": holder.profile_name,
                "enabled": holder.enabled,
            })).collect::<Vec<_>>(),
            "deployed": self.deployed.iter().map(|target_id| json!({
                "target_id": target_id,
                "target_name": self.target_name(target_id),
            })).collect::<Vec<_>>(),
            "frameworks": self.frameworks.iter().map(|target_id| json!({
                "target_id": target_id,
                "target_name": self.target_name(target_id),
            })).collect::<Vec<_>>(),
        })
    }
}

pub(crate) struct HeldEntry {
    pub target: ModTarget,
    pub profile: ps_db::mod_profiles::ProfileRow,
    pub entry: ps_db::mod_profiles::ProfileModRow,
}

/// Every profile entry, on every target, that holds `mod_id` -- enabled or
/// not. `holders_of` and `release_disabled` both need this walk, so it exists
/// exactly once.
pub(crate) async fn holding_entries(
    db: &dyn ps_db::DbDriver,
    mod_id: &str,
) -> Result<Vec<HeldEntry>, ps_db::DbError> {
    let mut held = Vec::new();
    for target in ps_db::mod_targets::list(db).await? {
        for profile in ps_db::mod_profiles::for_target(db, &target.id).await? {
            let entries = ps_db::mod_profiles::mods_of(db, &profile.id).await?;
            if let Some(entry) = entries.into_iter().find(|entry| entry.mod_id == mod_id) {
                held.push(HeldEntry {
                    target: target.clone(),
                    profile,
                    entry,
                });
            }
        }
    }
    Ok(held)
}

/// Every target the mod is deployed on or any of whose profiles holds it,
/// enabled or not, and every profile entry holding it. `deployed` only counts
/// `deployment_files`: a framework slot in `target_frameworks` makes
/// `deployed_anywhere` true (through `mod_usage`) but is not itself a deployed
/// file of this mod; `frameworks` lists those slots instead.
pub(crate) async fn holders_of(
    db: &dyn ps_db::DbDriver,
    mod_id: &str,
) -> Result<Holders, ps_db::DbError> {
    let usage_targets = ps_db::mod_library::mod_usage(db, mod_id).await?;
    let deployed_anywhere = !usage_targets.is_empty();
    let deployed = ps_db::mod_deployments::deployed_targets_of(db, mod_id).await?;
    let frameworks = ps_db::mod_profiles::framework_targets_of(db, mod_id).await?;
    let all_targets = ps_db::mod_targets::list(db).await?;
    let mut targets: std::collections::BTreeSet<String> = usage_targets.into_iter().collect();
    let mut profiles = std::collections::BTreeSet::new();
    let mut holders = Vec::new();
    for held in holding_entries(db, mod_id).await? {
        targets.insert(held.target.id.clone());
        profiles.insert(held.profile.id.clone());
        holders.push(Holder {
            target_id: held.target.id,
            target_name: held.target.name,
            profile_id: held.profile.id,
            profile_name: held.profile.name,
            enabled: held.entry.enabled,
        });
    }
    holders.sort_by(|a, b| {
        (a.target_id.as_str(), a.profile_id.as_str())
            .cmp(&(b.target_id.as_str(), b.profile_id.as_str()))
    });
    Ok(Holders {
        deployed_anywhere,
        deployed,
        frameworks,
        targets,
        profiles,
        holders,
        all_targets,
    })
}

/// Locks every holder `scanned` found, then scans again: a target that took the
/// mod up in between was never locked, so the removal is refused rather than
/// leaving it a line nothing would remove.
pub(crate) async fn remove_held(
    library: &LibraryPaths,
    mod_id: &str,
    subscribed: bool,
    scanned: Holders,
    ctx: &mut HandlerCtx<'_>,
) {
    let db = &*ctx.app.driver;
    let context = json!({ "mod_id": mod_id });
    if scanned.in_use(subscribed) {
        emit_refusal(
            ctx,
            MessageType::ModRemove,
            context,
            "version_in_use",
            format!("mod {mod_id} is in use"),
            scanned.usage(),
        );
        return;
    }

    // Held through the release and the delete, so an apply cannot forget a release
    // it never planned with.
    let mut guards = Vec::new();
    for target in scanned
        .all_targets
        .iter()
        .filter(|t| scanned.targets.contains(&t.id))
    {
        match deploy::try_lock_target(library, target) {
            Some(guard) => guards.push(guard),
            None => {
                emit_refusal(
                    ctx,
                    MessageType::ModRemove,
                    context,
                    "apply_in_progress",
                    format!(
                        "{} is busy with an apply or another removal; try again when it finishes",
                        target.id
                    ),
                    json!({ "target_id": target.id }),
                );
                return;
            }
        }
    }
    let rescanned = match holders_of(db, mod_id).await {
        Ok(holders) => holders,
        Err(error) => {
            emit_refusal(
                ctx,
                MessageType::ModRemove,
                context,
                "db",
                error.to_string(),
                json!({}),
            );
            return;
        }
    };
    if rescanned.in_use(subscribed) || !rescanned.targets.is_subset(&scanned.targets) {
        emit_refusal(
            ctx,
            MessageType::ModRemove,
            context,
            "version_in_use",
            format!("mod {mod_id} is in use"),
            rescanned.usage(),
        );
        return;
    }
    let holders: Vec<String> = scanned.targets.iter().cloned().collect();
    if let Err(error) = library::release_workshop_packages(db, mod_id, &holders).await {
        emit_refusal(
            ctx,
            MessageType::ModRemove,
            context,
            "db",
            error.to_string(),
            json!({}),
        );
        return;
    }
    let deleted = library::delete_mod(db, library, mod_id).await;
    drop(guards);
    match deleted {
        Ok(()) => ctx.emitter.emit(
            MessageType::ModRemove,
            &json!({ "mod_id": mod_id, "removed": true }),
        ),
        Err(error) => emit_refusal(
            ctx,
            MessageType::ModRemove,
            context,
            "remove_failed",
            error.to_string(),
            json!({}),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_holder_added_between_the_scan_and_the_lock_refuses_the_removal() {
        use crate::servers_handlers::test_env::TestEnv;
        use ps_core::mods::{InstallManifest, ModType, SourceHint};
        let mut env = TestEnv::new().await;
        let db = env.app.driver.clone();
        let library = LibraryPaths::new(env._scratch.path());
        for id in ["client-a", "client-b"] {
            ps_db::mod_targets::upsert(
                &*db,
                &ps_db::mod_targets::NewModTarget {
                    id: id.to_string(),
                    kind: "client".to_string(),
                    name: id.to_string(),
                    root_path: env._scratch.path().join(id).to_string_lossy().into_owned(),
                    platform: "win64".to_string(),
                    ue4ss_mode: "none".to_string(),
                    layout_overrides: "{}".to_string(),
                    detected: "{}".to_string(),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
            ps_db::mod_profiles::create(
                &*db,
                &ps_db::mod_profiles::NewProfile {
                    id: format!("{id}/default"),
                    target_id: id.to_string(),
                    name: "Default".to_string(),
                    is_default: true,
                },
            )
            .await
            .unwrap();
        }
        let manifest = InstallManifest {
            folder_name: "SteamPack".to_string(),
            display_name: "SteamPack".to_string(),
            mod_type: ModType::Workshop,
            version: "steam-subscribed".to_string(),
            routes: Vec::new(),
            decisions: Vec::new(),
            platform_filtered: None,
            source: SourceHint::default(),
        };
        let mod_id = "workshop-3300000001";
        library::store(
            &*db,
            &library,
            &library::StoreRequest {
                mod_id,
                manifest: &manifest,
                extracted_root: std::path::Path::new(""),
                archive: None,
                source_kind: "workshop",
                source_ref: r#"{"kind":"workshop","package":"SteamPack","workshop_id":"3300000001"}"#,
                custom_name: None,
            },
        )
        .await
        .unwrap();
        let hold = |target_id: &'static str| ps_db::mod_profiles::ProfileModRow {
            profile_id: format!("{target_id}/default"),
            mod_id: mod_id.to_string(),
            mod_version_id: None,
            enabled: true,
            load_order: 0,
        };
        ps_db::mod_profiles::set_mod(&*db, &hold("client-a"))
            .await
            .unwrap();

        let scanned = holders_of(&*db, mod_id).await.unwrap();
        ps_db::mod_profiles::set_mod(&*db, &hold("client-b"))
            .await
            .unwrap();
        let mut ctx = env.ctx();
        remove_held(&library, mod_id, true, scanned, &mut ctx).await;
        let messages = env.drain();

        assert_eq!(messages.len(), 1, "{messages:?}");
        assert_eq!(messages[0]["type"], "mod_remove");
        let error = &messages[0]["data"]["error"];
        assert_eq!(error["code"], "version_in_use", "{error}");
        assert!(
            error["targets"]
                .as_array()
                .unwrap()
                .iter()
                .any(|target| target == "client-b"),
            "{error}"
        );
        assert!(ps_db::mod_library::get_mod(&*db, mod_id)
            .await
            .unwrap()
            .is_some());
        assert!(library::released_packages(&*db, "client-a")
            .await
            .unwrap()
            .is_empty());
    }

    #[tokio::test]
    async fn a_framework_slot_is_not_counted_as_deployed() {
        use ps_core::mods::{InstallManifest, ModType, SourceHint};
        let scratch = tempfile::tempdir().unwrap();
        let db = ps_db::SqlxSqliteDriver::new(
            ps_db::open(&scratch.path().join("test.db")).await.unwrap(),
        );
        let library = LibraryPaths::new(scratch.path());
        ps_db::mod_targets::upsert(
            &db,
            &ps_db::mod_targets::NewModTarget {
                id: "client-a".to_string(),
                kind: "client".to_string(),
                name: "Palworld".to_string(),
                root_path: scratch
                    .path()
                    .join("client-a")
                    .to_string_lossy()
                    .into_owned(),
                platform: "win64".to_string(),
                ue4ss_mode: "none".to_string(),
                layout_overrides: "{}".to_string(),
                detected: "{}".to_string(),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let manifest = InstallManifest {
            folder_name: "UE4SS".to_string(),
            display_name: "UE4SS".to_string(),
            mod_type: ModType::Framework,
            version: "1.0".to_string(),
            routes: Vec::new(),
            decisions: Vec::new(),
            platform_filtered: None,
            source: SourceHint::default(),
        };
        let mod_id = "ue4ss-framework";
        library::store(
            &db,
            &library,
            &library::StoreRequest {
                mod_id,
                manifest: &manifest,
                extracted_root: std::path::Path::new(""),
                archive: None,
                source_kind: "local",
                source_ref: "{}",
                custom_name: None,
            },
        )
        .await
        .unwrap();
        let version_id = ps_db::mod_library::current_version(&db, mod_id)
            .await
            .unwrap()
            .unwrap()
            .id;
        ps_db::mod_profiles::set_framework(&db, "client-a", "ue4ss", &version_id)
            .await
            .unwrap();

        let holders = holders_of(&db, mod_id).await.unwrap();
        assert!(
            holders.in_use(false),
            "mod_usage still counts the framework slot"
        );
        let usage = holders.usage();
        assert_eq!(usage["deployed"], json!([]), "{usage}");
        assert_eq!(
            usage["frameworks"],
            json!([{ "target_id": "client-a", "target_name": "Palworld" }]),
            "{usage}"
        );
    }
}
