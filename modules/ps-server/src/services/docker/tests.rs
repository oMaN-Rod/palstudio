use super::*;
use crate::services::ServerProcessStatus;

#[test]
fn build_environment_applies_overrides_after_user_env_vars() {
    let record = test_support::docker_record();
    let env = build_environment(&record);
    assert_eq!(env[0], "EXP_RATE=2.0");
    assert_eq!(env[1], "MULTITHREADING=True");
    assert!(env.contains(&"PORT=8211".to_string()));
    assert!(env.contains(&"QUERY_PORT=27015".to_string()));
    assert!(env.contains(&"PLAYERS=16".to_string()));
    assert!(env.contains(&"SERVER_NAME=PalStudio Palworld Server".to_string()));
    assert!(env.contains(&"SERVER_DESCRIPTION=desc".to_string()));
    assert!(env.contains(&"ADMIN_PASSWORD=admin".to_string()));
    assert!(env.contains(&"REST_API_ENABLED=true".to_string()));
    assert!(env.contains(&"REST_API_PORT=8212".to_string()));
    assert!(env.contains(&"SERVER_PASSWORD=pw".to_string()));
}

#[test]
fn build_environment_omits_empty_server_password() {
    let mut record = test_support::docker_record();
    record.server_password = String::new();
    let env = build_environment(&record);
    assert!(!env
        .iter()
        .any(|entry| entry.starts_with("SERVER_PASSWORD=")));
}

#[test]
fn build_environment_field_overrides_replace_user_env_vars() {
    let mut record = test_support::docker_record();
    record
        .env_vars
        .insert("PORT".to_string(), serde_json::json!("9999"));
    let env = build_environment(&record);
    let port_entries: Vec<_> = env.iter().filter(|e| e.starts_with("PORT=")).collect();
    assert_eq!(port_entries, vec!["PORT=8211"]);
}

#[test]
fn build_port_bindings_maps_udp_udp_tcp() {
    let bindings = build_port_bindings(&test_support::docker_record());
    assert_eq!(bindings[0].container_port, "8211/udp");
    assert_eq!(bindings[0].host_port, 8211);
    assert_eq!(bindings[1].container_port, "27015/udp");
    assert_eq!(bindings[2].container_port, "8212/tcp");
    assert_eq!(bindings[2].host_port, 8212);
}

#[test]
fn build_binds_covers_volume_and_five_host_paths() {
    let binds = build_binds(&test_support::docker_record());
    assert_eq!(
        binds,
        vec![
            "ps-alpha-data:/palworld/:rw",
            "/srv/alpha/saves:/palworld/Pal/Saved/:rw",
            "/srv/alpha/mods:/palworld/Pal/Binaries/Win64/Mods/:rw",
            "/srv/alpha/logicmods:/palworld/Pal/Content/Paks/LogicMods/:rw",
            "/srv/alpha/nativemods:/palworld/nativemods/:rw",
            "/srv/alpha/paks:/palworld/Pal/Content/Paks/~mods/:rw",
        ]
    );
}

#[test]
fn build_binds_omits_paks_mods_when_paks_path_is_empty() {
    let mut record = test_support::docker_record();
    record.paks_path = String::new();
    assert_eq!(
        build_binds(&record),
        vec![
            "ps-alpha-data:/palworld/:rw",
            "/srv/alpha/saves:/palworld/Pal/Saved/:rw",
            "/srv/alpha/mods:/palworld/Pal/Binaries/Win64/Mods/:rw",
            "/srv/alpha/logicmods:/palworld/Pal/Content/Paks/LogicMods/:rw",
            "/srv/alpha/nativemods:/palworld/nativemods/:rw",
        ]
    );
}

#[test]
fn mounts_paks_mods_compares_the_container_side_only() {
    let inspect = |binds: Value| serde_json::json!({"HostConfig": {"Binds": binds}});
    assert!(mounts_paks_mods(&inspect(serde_json::json!(build_binds(
        &test_support::docker_record()
    )))));
    assert!(mounts_paks_mods(&inspect(serde_json::json!([
        r"C:\srv\alpha\paks:/palworld/Pal/Content/Paks/~mods/:rw"
    ]))));
    assert!(mounts_paks_mods(&inspect(serde_json::json!([
        "/srv/alpha/paks:/palworld/Pal/Content/Paks/~mods/"
    ]))));
    assert!(mounts_paks_mods(&inspect(serde_json::json!([
        "/srv/alpha/paks:/palworld/Pal/Content/Paks/~mods:rw"
    ]))));
    assert!(!mounts_paks_mods(&inspect(serde_json::json!([
        "/srv/alpha/paks:/palworld/Pal/Content/Paks/~mods-old/:rw"
    ]))));
    assert!(!mounts_paks_mods(&inspect(serde_json::json!([
        "/srv/alpha/~mods:/palworld/Pal/Content/Paks/LogicMods/:rw"
    ]))));
    let mut record = test_support::docker_record();
    record.paks_path = String::new();
    assert!(!mounts_paks_mods(&inspect(serde_json::json!(build_binds(
        &record
    )))));
    assert!(!mounts_paks_mods(&serde_json::json!({"State": {}})));
}

#[tokio::test]
async fn mock_inspect_reports_created_binds_across_stop_and_start() {
    let api = mock::MockDocker::default();
    let spec = container_spec(&test_support::docker_record());
    let binds = spec.binds.clone();
    api.create_and_start_container(spec).await.unwrap();
    api.stop_container("alpha", 30).await.unwrap();
    api.start_container("alpha").await.unwrap();
    let inspect = api.inspect_container("alpha").await.unwrap().unwrap();
    assert_eq!(inspect["HostConfig"]["Binds"], serde_json::json!(binds));
    assert_eq!(inspect["State"]["Running"], true);
}

#[test]
fn container_spec_sets_restart_policy_and_stop_signal() {
    let spec = container_spec(&test_support::docker_record());
    assert_eq!(spec.name, "alpha");
    assert_eq!(spec.image, "omanrod/psp-palworld-server");
    assert_eq!(spec.restart_policy, "unless-stopped");
    assert_eq!(spec.stop_signal, "SIGTERM");
}

#[test]
fn status_from_inspect_extracts_state_fields() {
    let inspect = serde_json::json!({
        "State": {
            "Status": "running",
            "Running": true,
            "StartedAt": "2026-07-09T12:00:00.123456789Z",
            "Health": {"Status": "healthy"}
        }
    });
    assert_eq!(
        status_from_inspect(&inspect),
        ServerProcessStatus {
            status: "running".to_string(),
            running: true,
            started_at: Some("2026-07-09T12:00:00.123456789Z".to_string()),
            health: Some("healthy".to_string()),
        }
    );
}

#[test]
fn status_from_inspect_handles_missing_health() {
    let inspect = serde_json::json!({
        "State": {"Status": "exited", "Running": false, "StartedAt": "x"}
    });
    let status = status_from_inspect(&inspect);
    assert_eq!(status.status, "exited");
    assert!(!status.running);
    assert_eq!(status.health, None);
}

#[test]
fn stats_from_raw_computes_the_wire_stats_object() {
    let raw = serde_json::json!({
        "cpu_stats": {
            "cpu_usage": {"total_usage": 400_000_000u64},
            "system_cpu_usage": 2_000_000_000u64,
            "online_cpus": 4
        },
        "precpu_stats": {
            "cpu_usage": {"total_usage": 200_000_000u64},
            "system_cpu_usage": 1_000_000_000u64
        },
        "memory_stats": {"usage": 1_073_741_824u64, "limit": 4_294_967_296u64},
        "networks": {"eth0": {"rx_bytes": 1_048_576u64, "tx_bytes": 2_097_152u64}},
        "blkio_stats": {"io_service_bytes_recursive": [
            {"op": "read", "value": 3_145_728u64},
            {"op": "write", "value": 1_048_576u64}
        ]}
    });
    assert_eq!(
        stats_from_raw(&raw).unwrap(),
        serde_json::json!({
            "cpu_percent": 80.0,
            "mem_usage_mb": 1024.0,
            "mem_limit_mb": 4096.0,
            "mem_percent": 25.0,
            "net_rx_mb": 1.0,
            "net_tx_mb": 2.0,
            "disk_read_mb": 3.0,
            "disk_write_mb": 1.0
        })
    );
}

#[test]
fn stats_from_raw_returns_none_when_required_cpu_fields_missing() {
    // The first stats sample after start lacks precpu system_cpu_usage.
    let raw = serde_json::json!({
        "cpu_stats": {"cpu_usage": {"total_usage": 1u64}},
        "precpu_stats": {"cpu_usage": {"total_usage": 0u64}}
    });
    assert!(stats_from_raw(&raw).is_none());
}

#[tokio::test]
async fn create_server_container_pulls_image_makes_dirs_and_starts() {
    let scratch = tempfile::tempdir().unwrap();
    let mut record = test_support::docker_record();
    record.saves_path = scratch.path().join("saves").to_string_lossy().to_string();
    record.mods_path = scratch.path().join("mods").to_string_lossy().to_string();
    record.logicmods_path = scratch
        .path()
        .join("logicmods")
        .to_string_lossy()
        .to_string();
    record.nativemods_path = scratch
        .path()
        .join("nativemods")
        .to_string_lossy()
        .to_string();
    record.paks_path = scratch.path().join("paks").to_string_lossy().to_string();
    let api = mock::MockDocker::default();
    let container_id = create_server_container(&api, &record).await.unwrap();
    assert_eq!(container_id, "mock-alpha");
    assert!(std::path::Path::new(&record.saves_path).is_dir());
    assert!(std::path::Path::new(&record.nativemods_path).is_dir());
    assert!(std::path::Path::new(&record.paks_path).is_dir());
    let calls = api.calls.lock().unwrap().clone();
    assert_eq!(
        calls,
        vec![
            "ensure_image:omanrod/psp-palworld-server".to_string(),
            "create_and_start:alpha".to_string()
        ]
    );
}

#[tokio::test]
async fn create_server_container_stopped_creates_without_starting() {
    let scratch = tempfile::tempdir().unwrap();
    let mut record = test_support::docker_record();
    for (field, name) in [
        (&mut record.saves_path, "saves"),
        (&mut record.mods_path, "mods"),
        (&mut record.logicmods_path, "logicmods"),
        (&mut record.nativemods_path, "nativemods"),
        (&mut record.paks_path, "paks"),
    ] {
        *field = scratch.path().join(name).to_string_lossy().into_owned();
    }
    let api = mock::MockDocker::default();
    create_server_container_stopped(&api, &record).await.unwrap();
    assert!(std::path::Path::new(&record.paks_path).is_dir());
    assert_eq!(
        api.calls.lock().unwrap().clone(),
        vec![
            "ensure_image:omanrod/psp-palworld-server".to_string(),
            "create:alpha".to_string()
        ]
    );
    let inspect = api.inspect_container("alpha").await.unwrap().unwrap();
    assert_eq!(inspect["State"]["Running"], false);
    assert!(mounts_paks_mods(&inspect));
}

#[tokio::test]
async fn container_status_maps_missing_container_to_not_found_and_error_to_none() {
    let api = mock::MockDocker::default();
    assert_eq!(
        container_status(&api, "ghost").await,
        Some(ServerProcessStatus::not_found())
    );
    api.fail_inspect
        .lock()
        .unwrap()
        .insert("broken".to_string());
    assert_eq!(container_status(&api, "broken").await, None);
}

#[tokio::test]
async fn container_stats_requires_running_container() {
    let api = mock::MockDocker::default();
    assert!(container_stats(&api, "ghost").await.is_none());
    // Exited container -> None even when stats exist
    api.statuses.lock().unwrap().insert(
        "sleepy".to_string(),
        serde_json::json!({"State": {"Status": "exited", "Running": false}}),
    );
    api.stats
        .lock()
        .unwrap()
        .insert("sleepy".to_string(), serde_json::json!({}));
    assert!(container_stats(&api, "sleepy").await.is_none());
}

#[tokio::test]
async fn remove_server_container_optionally_removes_volume() {
    let api = mock::MockDocker::default();
    api.statuses.lock().unwrap().insert(
        "alpha".to_string(),
        serde_json::json!({"State": {"Status": "exited", "Running": false}}),
    );
    assert!(remove_server_container(&api, "alpha", Some("psp-alpha-data")).await);
    let calls = api.calls.lock().unwrap().clone();
    assert!(calls.contains(&"remove_container:alpha".to_string()));
    assert!(calls.contains(&"remove_volume:psp-alpha-data".to_string()));
}

#[tokio::test]
async fn remove_server_container_returns_false_when_volume_removal_fails() {
    let api = mock::MockDocker::default();
    api.statuses.lock().unwrap().insert(
        "alpha".to_string(),
        serde_json::json!({"State": {"Status": "exited", "Running": false}}),
    );
    api.fail_remove_volume
        .lock()
        .unwrap()
        .insert("ps-alpha-data".to_string());
    assert!(!remove_server_container(&api, "alpha", Some("ps-alpha-data")).await);
    let calls = api.calls.lock().unwrap().clone();
    assert!(calls.contains(&"remove_container:alpha".to_string()));
    assert!(calls.contains(&"remove_volume:ps-alpha-data".to_string()));
}

#[tokio::test]
async fn remove_server_container_ignores_volume_failure_when_not_requested() {
    let api = mock::MockDocker::default();
    api.fail_remove_volume
        .lock()
        .unwrap()
        .insert("ps-alpha-data".to_string());
    assert!(remove_server_container(&api, "alpha", None).await);
    let calls = api.calls.lock().unwrap().clone();
    assert!(!calls.iter().any(|call| call.starts_with("remove_volume")));
}

#[tokio::test]
async fn mock_start_fails_for_a_container_that_does_not_exist() {
    let api = mock::MockDocker::default();
    assert!(!start_server_container(&api, "ghost").await);
    assert!(api.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn start_and_stop_return_false_on_api_errors() {
    let api = mock::MockDocker::default();
    api.fail_start.lock().unwrap().insert("alpha".to_string());
    assert!(!start_server_container(&api, "alpha").await);
    api.fail_stop.lock().unwrap().insert("alpha".to_string());
    assert!(!stop_server_container(&api, "alpha").await);
}

#[tokio::test]
async fn bollard_status_for_missing_container_when_docker_available() {
    if std::env::var("PS_DOCKER_TESTS").as_deref() != Ok("1") {
        eprintln!("skipped: set PS_DOCKER_TESTS=1 to run Docker integration tests");
        return;
    }
    let api = BollardDocker::connect().expect("docker daemon reachable");
    let status = container_status(&api, "ps-phase6-test-does-not-exist").await;
    assert_eq!(status, Some(ServerProcessStatus::not_found()));
}
