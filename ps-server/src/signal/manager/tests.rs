use super::*;
use crate::signal::crypto::{normalize_code, seal};
use crate::signal::test_support::SignalEnvGuard;

const DEVICE_SECRET: [u8; 32] = [0x5au8; 32];

async fn test_driver() -> ps_db::SqlxSqliteDriver {
    let dir = tempfile::tempdir().unwrap();
    let pool = ps_db::open(&dir.path().join("ps-rs.db")).await.unwrap();
    std::mem::forget(dir);
    ps_db::SqlxSqliteDriver::new(pool)
}

async fn test_driver_arc() -> Arc<dyn ps_db::DbDriver> {
    Arc::new(test_driver().await)
}

fn device_row(device_id: &str, secret: &[u8; 32]) -> ps_db::signal_devices::SignalDevice {
    ps_db::signal_devices::SignalDevice {
        device_id: device_id.to_string(),
        secret_hex: hex32(secret),
        name: "Phone".to_string(),
        created_at_ms: 1_700_000_000_000,
        last_seen_ms: None,
    }
}

fn wrapper(device: &str, blob: &str) -> String {
    serde_json::json!({ "v": 1, "device": device, "blob": blob }).to_string()
}

fn guest_blob(seal_key: &[u8; 32], envelope: serde_json::Value) -> String {
    BASE64.encode(seal(seal_key, envelope.to_string().as_bytes(), GUEST_AAD))
}

fn waiting() -> PairingState {
    PairingState::Waiting {
        code: generate_pairing_code(),
        expires_at_ms: now_ms(),
    }
}

#[test]
fn group_code_hyphenates_every_four_characters() {
    assert_eq!(
        group_code("ABCDEFGHJKMNPQRSTUVWXY2345"),
        "ABCD-EFGH-JKMN-PQRS-TUVW-XY23-45"
    );
}

#[test]
fn grouping_is_reversible_by_the_guest_normalizer() {
    let code = generate_pairing_code();
    assert_eq!(normalize_code(&group_code(&code)), code);
}

#[test]
fn the_pairing_url_carries_the_ungrouped_code_in_the_fragment() {
    let code = generate_pairing_code();
    let url = pairing_url(&code);
    assert_eq!(url, format!("https://palstudio.app/signal#v1.{code}"));
    assert!(url.ends_with(&code) && !code.contains('-'));
}

#[tokio::test]
async fn the_window_expires_an_unclaimed_code_and_cancels_the_session() {
    let (pairing, _rx) = watch::channel(waiting());
    let cancel = CancellationToken::new();
    run_pairing_window(Duration::from_millis(1), pairing.clone(), cancel.clone()).await;
    assert_eq!(*pairing.borrow(), PairingState::Off);
    assert!(cancel.is_cancelled());
}

#[tokio::test]
async fn the_window_leaves_a_connected_session_running() {
    let (pairing, _rx) = watch::channel(PairingState::Connected);
    let cancel = CancellationToken::new();
    run_pairing_window(Duration::from_millis(1), pairing.clone(), cancel.clone()).await;
    assert_eq!(*pairing.borrow(), PairingState::Connected);
    assert!(!cancel.is_cancelled());
}

#[tokio::test]
async fn a_cancelled_window_expires_nothing() {
    let (pairing, _rx) = watch::channel(waiting());
    let before = pairing.borrow().clone();
    let cancel = CancellationToken::new();
    cancel.cancel();
    run_pairing_window(Duration::from_secs(300), pairing.clone(), cancel).await;
    assert_eq!(*pairing.borrow(), before);
}

#[tokio::test]
async fn a_peer_that_ends_on_its_own_fails_the_pairing() {
    for outcome in [
        Ok(()),
        Err(PeerError::WebRtc(webrtc::error::Error::ErrBufferClosed)),
    ] {
        let (pairing, _rx) = watch::channel(waiting());
        let cancel = CancellationToken::new();
        run_peer_session(async { outcome }, pairing.clone(), cancel.clone()).await;
        assert_eq!(*pairing.borrow(), PairingState::Failed);
        assert!(cancel.is_cancelled());
    }
}

#[tokio::test]
async fn a_cancelled_peer_leaves_the_state_to_whoever_cancelled_it() {
    let (pairing, _rx) = watch::channel(waiting());
    let before = pairing.borrow().clone();
    let cancel = CancellationToken::new();
    cancel.cancel();
    run_peer_session(async { Ok(()) }, pairing.clone(), cancel).await;
    assert_eq!(*pairing.borrow(), before);
}

#[tokio::test]
async fn a_peer_ending_after_connecting_does_not_report_a_failure() {
    let (pairing, _rx) = watch::channel(PairingState::Off);
    let cancel = CancellationToken::new();
    run_peer_session(async { Ok(()) }, pairing.clone(), cancel).await;
    assert_eq!(*pairing.borrow(), PairingState::Off);
}

#[tokio::test]
async fn the_event_pump_maps_peer_events_onto_the_pairing_state() {
    let (pairing, _rx) = watch::channel(waiting());
    let (events, events_rx) = mpsc::channel(4);
    let cancel = CancellationToken::new();
    let link = cancel.child_token();
    let pump = tokio::spawn(pump_peer_events(events_rx, pairing.clone(), cancel, link));

    events.send(PeerEvent::Connected).await.unwrap();
    pairing
        .subscribe()
        .wait_for(|s| *s == PairingState::Connected)
        .await
        .unwrap();
    events.send(PeerEvent::Failed).await.unwrap();
    pairing
        .subscribe()
        .wait_for(|s| *s == PairingState::Failed)
        .await
        .unwrap();

    drop(events);
    pump.await.unwrap();
}

#[tokio::test]
async fn the_event_pump_ignores_events_after_cancellation() {
    let (pairing, _rx) = watch::channel(PairingState::Off);
    let (events, events_rx) = mpsc::channel(4);
    let cancel = CancellationToken::new();
    cancel.cancel();
    let link = cancel.child_token();
    let pump = tokio::spawn(pump_peer_events(events_rx, pairing.clone(), cancel, link));

    events.send(PeerEvent::Connected).await.unwrap();
    pump.await.unwrap();
    assert_eq!(*pairing.borrow(), PairingState::Off);
}

#[tokio::test]
async fn connecting_drops_the_broker_link_and_leaves_the_session_running() {
    let (pairing, _rx) = watch::channel(waiting());
    let (events, events_rx) = mpsc::channel(4);
    let cancel = CancellationToken::new();
    let link = cancel.child_token();
    let pump = tokio::spawn(pump_peer_events(
        events_rx,
        pairing.clone(),
        cancel.clone(),
        link.clone(),
    ));

    events.send(PeerEvent::Connected).await.unwrap();
    pairing
        .subscribe()
        .wait_for(|s| *s == PairingState::Connected)
        .await
        .unwrap();

    assert!(
        link.is_cancelled(),
        "the broker link must not outlive the handshake"
    );
    assert!(!cancel.is_cancelled(), "the session itself keeps running");

    drop(events);
    pump.await.unwrap();
}

#[tokio::test]
async fn cancelling_the_session_still_cancels_the_broker_link() {
    let cancel = CancellationToken::new();
    let link = cancel.child_token();
    cancel.cancel();
    assert!(link.is_cancelled());
}

#[test]
fn a_well_formed_wrapper_names_its_device_and_carries_the_blob() {
    let parsed = parse_meet_wrapper(&wrapper("dev-1", "c2VhbGVk")).expect("wrapper parses");
    assert_eq!(parsed.device, "dev-1");
    assert_eq!(parsed.blob, "c2VhbGVk");
}

#[test]
fn anything_but_this_versions_wrapper_is_dropped() {
    for text in [
        "",
        "not json at all",
        "{",
        "[]",
        "42",
        r#""a bare string""#,
        "c2VhbGVkLWJsb2I=",
        r#"{"v":2,"device":"dev-1","blob":"c2VhbGVk"}"#,
        r#"{"v":0,"device":"dev-1","blob":"c2VhbGVk"}"#,
        r#"{"v":1,"device":"dev-1"}"#,
        r#"{"v":1,"blob":"c2VhbGVk"}"#,
        r#"{"v":1,"device":7,"blob":"c2VhbGVk"}"#,
    ] {
        assert!(
            parse_meet_wrapper(text).is_none(),
            "must not parse as a wrapper: {text}"
        );
    }
}

#[test]
fn a_wrapper_routes_by_whether_its_device_is_the_one_being_served() {
    let key = derive_device_seal_key(&DEVICE_SECRET);
    let candidate = guest_blob(&key, serde_json::json!({ "t": "ice", "c": "{}" }));

    assert_eq!(route_wrapper(None, "dev-1", &candidate), MeetRoute::Open);
    assert_eq!(
        route_wrapper(Some(("dev-1", &key)), "dev-1", &candidate),
        MeetRoute::Forward
    );
    assert_eq!(
        route_wrapper(Some(("dev-1", &key)), "dev-2", &candidate),
        MeetRoute::Ignore
    );
}

#[test]
fn a_fresh_offer_from_the_served_device_is_a_redial_not_signaling() {
    let key = derive_device_seal_key(&DEVICE_SECRET);
    let offer = guest_blob(&key, serde_json::json!({ "t": "offer", "sdp": "v=0" }));

    assert_eq!(
        route_wrapper(Some(("dev-1", &key)), "dev-1", &offer),
        MeetRoute::Redial
    );

    let other = derive_device_seal_key(&[0x11u8; 32]);
    assert_eq!(
        route_wrapper(
            Some(("dev-1", &key)),
            "dev-1",
            &guest_blob(&other, serde_json::json!({ "t": "offer", "sdp": "v=0" }))
        ),
        MeetRoute::Forward
    );
    assert_eq!(
        route_wrapper(Some(("dev-1", &key)), "dev-2", &offer),
        MeetRoute::Ignore
    );
}

#[test]
fn only_a_real_offer_from_the_devices_key_opens_a_session() {
    let key = derive_device_seal_key(&DEVICE_SECRET);
    let other = derive_device_seal_key(&[0x11u8; 32]);

    assert!(opens_as_offer(
        &key,
        &guest_blob(&key, serde_json::json!({ "t": "offer", "sdp": "v=0" }))
    ));

    assert!(!opens_as_offer(
        &key,
        &guest_blob(&other, serde_json::json!({ "t": "offer", "sdp": "v=0" }))
    ));
    assert!(!opens_as_offer(
        &key,
        &guest_blob(&key, serde_json::json!({ "t": "answer", "sdp": "v=0" }))
    ));
    assert!(!opens_as_offer(
        &key,
        &guest_blob(&key, serde_json::json!({ "t": "ice", "c": "{}" }))
    ));
    assert!(!opens_as_offer(&key, &BASE64.encode("not an envelope")));
    assert!(!opens_as_offer(&key, "?not base64?"));
    assert!(!opens_as_offer(&key, ""));
    assert!(!opens_as_offer(
        &key,
        &BASE64.encode(seal(&key, br#"{"t":"offer","sdp":"v=0"}"#, b"host"))
    ));
}

#[tokio::test]
async fn a_device_key_is_found_only_while_the_device_is_paired() {
    let db = test_driver().await;
    ps_db::signal_devices::insert_device(&db, &device_row("dev-1", &DEVICE_SECRET))
        .await
        .unwrap();

    assert_eq!(
        device_seal_key(&db, "dev-1").await,
        Some(derive_device_seal_key(&DEVICE_SECRET))
    );
    assert_eq!(device_seal_key(&db, "dev-2").await, None);

    ps_db::signal_devices::delete_device(&db, "dev-1")
        .await
        .unwrap();
    assert_eq!(device_seal_key(&db, "dev-1").await, None);
}

#[tokio::test]
async fn the_identity_secret_is_minted_once_and_kept() {
    let db = test_driver().await;
    let first = load_or_mint_identity(&db).await.unwrap();
    let second = load_or_mint_identity(&db).await.unwrap();

    assert_eq!(first, second, "the meet room must not move on its own");
    assert_eq!(
        ps_db::meta::get(&db, IDENTITY_SECRET_KEY).await.unwrap(),
        Some(hex32(&first))
    );
}

#[tokio::test]
async fn a_device_session_that_never_connects_is_abandoned() {
    let (pairing, _rx) = watch::channel(PairingState::Off);
    let (_events, events_rx) = mpsc::channel(4);
    let (connected_device, _connected_device_rx) = watch::channel(None);
    let cancel = CancellationToken::new();

    tokio::time::timeout(
        Duration::from_secs(5),
        watch_device_peer(
            events_rx,
            pairing.clone(),
            Duration::from_millis(20),
            "dev-1".to_string(),
            test_driver_arc().await,
            connected_device,
            cancel.clone(),
        ),
    )
    .await
    .expect("the attempt timeout must end a session that never connects");

    assert_eq!(*pairing.borrow(), PairingState::Off);
}

#[tokio::test]
async fn a_connected_device_session_outlives_the_attempt_timeout() {
    let (pairing, _rx) = watch::channel(PairingState::Off);
    let (events, events_rx) = mpsc::channel(4);
    let (connected_device, _connected_device_rx) = watch::channel(None);
    let cancel = CancellationToken::new();
    let watcher = tokio::spawn(watch_device_peer(
        events_rx,
        pairing.clone(),
        Duration::from_millis(20),
        "dev-1".to_string(),
        test_driver_arc().await,
        connected_device,
        cancel,
    ));

    events.send(PeerEvent::Connected).await.unwrap();
    pairing
        .subscribe()
        .wait_for(|state| *state == PairingState::Connected)
        .await
        .unwrap();

    tokio::time::sleep(Duration::from_millis(120)).await;
    assert!(!watcher.is_finished());
    assert_eq!(*pairing.borrow(), PairingState::Connected);

    drop(events);
    tokio::time::timeout(Duration::from_secs(5), watcher)
        .await
        .expect("the session ends when the peer does")
        .unwrap();
    assert_eq!(
        *pairing.borrow(),
        PairingState::Off,
        "an armed desktop with nobody connected is idle"
    );
}

#[tokio::test]
async fn a_cancelled_device_session_stops_reporting_a_connection() {
    let (pairing, _rx) = watch::channel(PairingState::Off);
    let (events, events_rx) = mpsc::channel(4);
    let (connected_device, _connected_device_rx) = watch::channel(None);
    let cancel = CancellationToken::new();
    let watcher = tokio::spawn(watch_device_peer(
        events_rx,
        pairing.clone(),
        Duration::from_secs(60),
        "dev-1".to_string(),
        test_driver_arc().await,
        connected_device,
        cancel.clone(),
    ));

    events.send(PeerEvent::Connected).await.unwrap();
    pairing
        .subscribe()
        .wait_for(|state| *state == PairingState::Connected)
        .await
        .unwrap();

    cancel.cancel();
    tokio::time::timeout(Duration::from_secs(5), watcher)
        .await
        .expect("cancellation ends the session")
        .unwrap();
    assert_eq!(*pairing.borrow(), PairingState::Off);
}

#[tokio::test]
async fn a_device_session_ending_leaves_a_waiting_pairing_alone() {
    let (pairing, _rx) = watch::channel(PairingState::Off);
    let (events, events_rx) = mpsc::channel(4);
    let (connected_device, _connected_device_rx) = watch::channel(None);
    let cancel = CancellationToken::new();
    let watcher = tokio::spawn(watch_device_peer(
        events_rx,
        pairing.clone(),
        Duration::from_secs(60),
        "dev-1".to_string(),
        test_driver_arc().await,
        connected_device,
        cancel,
    ));

    events.send(PeerEvent::Connected).await.unwrap();
    pairing
        .subscribe()
        .wait_for(|state| *state == PairingState::Connected)
        .await
        .unwrap();
    let waiting = waiting();
    pairing.send_replace(waiting.clone());

    drop(events);
    tokio::time::timeout(Duration::from_secs(5), watcher)
        .await
        .expect("the session ends when the peer does")
        .unwrap();
    assert_eq!(*pairing.borrow(), waiting);
}

#[test]
fn a_new_manager_is_not_armed() {
    assert!(!SignalManager::new().armed());
}

#[tokio::test]
async fn stopping_pairing_leaves_a_live_device_sessions_state_alone() {
    let mut manager = SignalManager::new();
    manager
        .connected_device_tx
        .send_replace(Some(ConnectedDevice {
            device_id: "dev-1".to_string(),
            name: "Phone".to_string(),
        }));
    manager.pairing_tx.send_replace(PairingState::Connected);

    manager.stop_pairing().await;

    assert_eq!(manager.pairing(), PairingState::Connected);
    assert!(manager.connected_device().is_some());
}

#[tokio::test]
async fn stopping_pairing_clears_a_pairing_sessions_own_connection() {
    let mut manager = SignalManager::new();
    manager.pairing_tx.send_replace(PairingState::Connected);

    manager.stop_pairing().await;

    assert_eq!(manager.pairing(), PairingState::Off);
}

#[tokio::test]
async fn stopping_pairing_closes_a_window_that_is_still_waiting() {
    let mut manager = SignalManager::new();
    manager.pairing_tx.send_replace(waiting());

    manager.stop_pairing().await;

    assert_eq!(manager.pairing(), PairingState::Off);
}

static RELINK_BACKOFF_ENV_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[tokio::test]
async fn meet_relink_backoff_honors_the_env_override() {
    let _lock = RELINK_BACKOFF_ENV_LOCK.lock().await;
    let previous = std::env::var_os(MEET_RELINK_BACKOFF_ENV);

    std::env::set_var(MEET_RELINK_BACKOFF_ENV, "250");
    assert_eq!(meet_relink_backoff(), Duration::from_millis(250));

    std::env::remove_var(MEET_RELINK_BACKOFF_ENV);
    assert_eq!(meet_relink_backoff(), MEET_RELINK_BACKOFF);

    match previous {
        Some(value) => std::env::set_var(MEET_RELINK_BACKOFF_ENV, value),
        None => std::env::remove_var(MEET_RELINK_BACKOFF_ENV),
    }
}

#[tokio::test]
async fn credential_mint_sends_a_credential_and_persists_the_device_on_ack() {
    let driver = test_driver_arc().await;
    let (pairing, _rx) = watch::channel(PairingState::Connected);
    let (ctl_out_tx, mut ctl_out_rx) = mpsc::channel(4);
    let (ctl_in_tx, ctl_in_rx) = mpsc::channel(4);
    let (minted_device_tx, minted_device_rx) = watch::channel(None);
    let cancel = CancellationToken::new();

    let mint = tokio::spawn(run_credential_mint(
        driver.clone(),
        pairing.subscribe(),
        ctl_out_tx,
        ctl_in_rx,
        Duration::from_secs(5),
        minted_device_tx.clone(),
        cancel,
    ));

    let envelope: serde_json::Value = serde_json::from_str(
        &tokio::time::timeout(Duration::from_secs(2), ctl_out_rx.recv())
            .await
            .expect("a credential is sent once connected")
            .expect("the mint task is still running"),
    )
    .unwrap();
    assert_eq!(envelope["type"], "device_credential");
    let device_id = envelope["data"]["deviceId"]
        .as_str()
        .expect("deviceId is a string")
        .to_string();
    let device_secret = envelope["data"]["deviceSecret"]
        .as_str()
        .expect("deviceSecret is a string")
        .to_string();
    assert_eq!(device_id.len(), 32, "16 bytes, hex");
    assert!(parse_hex32(&device_secret).is_some());
    assert!(envelope["data"]["meetRoom"].as_str().is_some());
    assert!(envelope["data"]["desktopName"].as_str().is_some());

    ctl_in_tx
        .send(serde_json::json!({
            "type": "device_credential",
            "data": { "name": "  My Phone  " }
        }))
        .await
        .unwrap();

    tokio::time::timeout(Duration::from_secs(5), mint)
        .await
        .expect("the mint task ends once the ack is handled")
        .unwrap();

    let devices = ps_db::signal_devices::list_devices(&*driver).await.unwrap();
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].device_id, device_id);
    assert_eq!(devices[0].secret_hex, device_secret);
    assert_eq!(devices[0].name, "My Phone", "the name is trimmed");
    assert_eq!(
        *minted_device_rx.borrow(),
        Some(device_id),
        "the session has to know which device it is serving, or a revocation cannot reach it"
    );
}

#[tokio::test]
async fn credential_mint_defaults_an_all_whitespace_ack_name() {
    let driver = test_driver_arc().await;
    let (pairing, _rx) = watch::channel(PairingState::Connected);
    let (ctl_out_tx, mut ctl_out_rx) = mpsc::channel(4);
    let (ctl_in_tx, ctl_in_rx) = mpsc::channel(4);
    let (minted_device_tx, _minted_device_rx) = watch::channel(None);
    let cancel = CancellationToken::new();

    let mint = tokio::spawn(run_credential_mint(
        driver.clone(),
        pairing.subscribe(),
        ctl_out_tx,
        ctl_in_rx,
        Duration::from_secs(5),
        minted_device_tx.clone(),
        cancel,
    ));
    ctl_out_rx.recv().await.expect("a credential is sent");
    ctl_in_tx
        .send(serde_json::json!({ "type": "device_credential", "data": { "name": "   " } }))
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(5), mint)
        .await
        .unwrap()
        .unwrap();

    let devices = ps_db::signal_devices::list_devices(&*driver).await.unwrap();
    assert_eq!(devices[0].name, "Paired device");
}

#[tokio::test]
async fn credential_mint_persists_nothing_without_an_ack() {
    let driver = test_driver_arc().await;
    let (pairing, _rx) = watch::channel(PairingState::Connected);
    let (ctl_out_tx, mut ctl_out_rx) = mpsc::channel(4);
    let (_ctl_in_tx, ctl_in_rx) = mpsc::channel(4);
    let (minted_device_tx, _minted_device_rx) = watch::channel(None);
    let cancel = CancellationToken::new();

    let mint = tokio::spawn(run_credential_mint(
        driver.clone(),
        pairing.subscribe(),
        ctl_out_tx,
        ctl_in_rx,
        Duration::from_millis(50),
        minted_device_tx.clone(),
        cancel,
    ));
    ctl_out_rx.recv().await.expect("a credential is sent");

    tokio::time::timeout(Duration::from_secs(5), mint)
        .await
        .expect("the mint task gives up once the ack window closes")
        .unwrap();

    assert!(ps_db::signal_devices::list_devices(&*driver)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn credential_mint_does_nothing_if_cancelled_before_the_session_connects() {
    let driver = test_driver_arc().await;
    let (pairing, _rx) = watch::channel(waiting());
    let (ctl_out_tx, mut ctl_out_rx) = mpsc::channel(4);
    let (_ctl_in_tx, ctl_in_rx) = mpsc::channel(4);
    let (minted_device_tx, _minted_device_rx) = watch::channel(None);
    let cancel = CancellationToken::new();
    cancel.cancel();

    tokio::time::timeout(
        Duration::from_secs(5),
        run_credential_mint(
            driver.clone(),
            pairing.subscribe(),
            ctl_out_tx,
            ctl_in_rx,
            Duration::from_secs(30),
            minted_device_tx.clone(),
            cancel,
        ),
    )
    .await
    .expect("a cancelled mint returns promptly");

    assert!(ctl_out_rx.try_recv().is_err(), "nothing was ever sent");
    assert!(ps_db::signal_devices::list_devices(&*driver)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn credential_mint_persists_nothing_if_cancelled_while_awaiting_the_ack() {
    let driver = test_driver_arc().await;
    let (pairing, _rx) = watch::channel(PairingState::Connected);
    let (ctl_out_tx, mut ctl_out_rx) = mpsc::channel(4);
    let (_ctl_in_tx, ctl_in_rx) = mpsc::channel(4);
    let (minted_device_tx, _minted_device_rx) = watch::channel(None);
    let cancel = CancellationToken::new();

    let mint = tokio::spawn(run_credential_mint(
        driver.clone(),
        pairing.subscribe(),
        ctl_out_tx,
        ctl_in_rx,
        Duration::from_secs(30),
        minted_device_tx.clone(),
        cancel.clone(),
    ));
    ctl_out_rx.recv().await.expect("a credential is sent");
    cancel.cancel();

    tokio::time::timeout(Duration::from_secs(5), mint)
        .await
        .expect("a cancelled mint returns promptly")
        .unwrap();

    assert!(ps_db::signal_devices::list_devices(&*driver)
        .await
        .unwrap()
        .is_empty());
}

static DEVICE_ACK_TIMEOUT_ENV_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[tokio::test]
async fn device_credential_ack_timeout_honors_the_env_override() {
    let _lock = DEVICE_ACK_TIMEOUT_ENV_LOCK.lock().await;
    let previous = std::env::var_os(DEVICE_CREDENTIAL_ACK_TIMEOUT_ENV);

    std::env::set_var(DEVICE_CREDENTIAL_ACK_TIMEOUT_ENV, "150");
    assert_eq!(device_credential_ack_timeout(), Duration::from_millis(150));

    std::env::remove_var(DEVICE_CREDENTIAL_ACK_TIMEOUT_ENV);
    assert_eq!(
        device_credential_ack_timeout(),
        DEVICE_CREDENTIAL_ACK_TIMEOUT
    );

    match previous {
        Some(value) => std::env::set_var(DEVICE_CREDENTIAL_ACK_TIMEOUT_ENV, value),
        None => std::env::remove_var(DEVICE_CREDENTIAL_ACK_TIMEOUT_ENV),
    }
}

#[test]
fn trimmed_or_default_falls_back_only_when_empty_after_trimming() {
    assert_eq!(
        trimmed_or_default("  My Phone  ", "Paired device"),
        "My Phone"
    );
    assert_eq!(trimmed_or_default("   ", "Paired device"), "Paired device");
    assert_eq!(trimmed_or_default("", "Paired device"), "Paired device");
}

#[test]
fn desktop_hostname_is_never_empty() {
    assert!(!desktop_hostname().trim().is_empty());
}

#[tokio::test]
async fn a_connected_device_session_touches_last_seen_and_publishes_the_connected_device() {
    let db = test_driver().await;
    ps_db::signal_devices::insert_device(&db, &device_row("dev-1", &DEVICE_SECRET))
        .await
        .unwrap();
    let driver: Arc<dyn ps_db::DbDriver> = Arc::new(db);
    let (pairing, _rx) = watch::channel(PairingState::Off);
    let (events, events_rx) = mpsc::channel(4);
    let (connected_device, mut connected_device_rx) = watch::channel(None);
    let cancel = CancellationToken::new();
    let before_ms = now_ms();

    let watcher = tokio::spawn(watch_device_peer(
        events_rx,
        pairing.clone(),
        Duration::from_secs(60),
        "dev-1".to_string(),
        driver.clone(),
        connected_device.clone(),
        cancel.clone(),
    ));

    events.send(PeerEvent::Connected).await.unwrap();
    connected_device_rx
        .wait_for(|value| value.is_some())
        .await
        .unwrap();
    assert_eq!(
        *connected_device_rx.borrow(),
        Some(ConnectedDevice {
            device_id: "dev-1".to_string(),
            name: "Phone".to_string(),
        })
    );

    let devices = ps_db::signal_devices::list_devices(&*driver).await.unwrap();
    assert!(devices[0].last_seen_ms.expect("touched on connect") >= before_ms);

    drop(events);
    tokio::time::timeout(Duration::from_secs(5), watcher)
        .await
        .expect("the session ends when the peer does")
        .unwrap();
    assert_eq!(
        *connected_device_rx.borrow(),
        None,
        "an ended session is no longer connected"
    );
}

#[tokio::test(start_paused = true)]
async fn a_reconnect_within_the_pumps_grace_window_leaves_status_untouched() {
    let (pairing, _rx) = watch::channel(PairingState::Connected);
    let (events, events_rx) = mpsc::channel(4);
    let cancel = CancellationToken::new();
    let link = cancel.child_token();
    let pump = tokio::spawn(pump_peer_events(
        events_rx,
        pairing.clone(),
        cancel.clone(),
        link,
    ));

    events.send(PeerEvent::Disconnected).await.unwrap();
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(
        *pairing.borrow(),
        PairingState::Connected,
        "still inside the grace"
    );

    events.send(PeerEvent::Connected).await.unwrap();
    tokio::time::sleep(STATUS_BLIP_GRACE + Duration::from_secs(1)).await;
    assert_eq!(
        *pairing.borrow(),
        PairingState::Connected,
        "the reconnect must have cancelled the pending flip"
    );

    drop(events);
    pump.await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_disconnect_with_no_reconnect_flips_the_pumps_status_off_after_the_grace() {
    let (pairing, _rx) = watch::channel(PairingState::Connected);
    let (events, events_rx) = mpsc::channel(4);
    let cancel = CancellationToken::new();
    let link = cancel.child_token();
    let pump = tokio::spawn(pump_peer_events(
        events_rx,
        pairing.clone(),
        cancel.clone(),
        link,
    ));

    events.send(PeerEvent::Disconnected).await.unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(
        *pairing.borrow(),
        PairingState::Connected,
        "still inside the grace"
    );

    tokio::time::sleep(STATUS_BLIP_GRACE + Duration::from_millis(1)).await;
    assert_eq!(*pairing.borrow(), PairingState::Off);

    drop(events);
    pump.await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_peer_that_truly_ends_skips_the_pumps_grace() {
    let (pairing, _rx) = watch::channel(PairingState::Connected);
    let (events, events_rx) = mpsc::channel(4);
    let cancel = CancellationToken::new();
    let link = cancel.child_token();
    let pump = tokio::spawn(pump_peer_events(events_rx, pairing.clone(), cancel, link));

    events.send(PeerEvent::Disconnected).await.unwrap();
    drop(events);

    tokio::time::timeout(Duration::from_secs(1), pump)
        .await
        .expect("the post-exit path must not wait out the grace")
        .unwrap();
    assert_eq!(*pairing.borrow(), PairingState::Off);
}

#[tokio::test]
async fn a_device_sessions_reconnect_within_the_grace_window_stays_connected() {
    let (pairing, _rx) = watch::channel(PairingState::Off);
    let (events, events_rx) = mpsc::channel(4);
    let (connected_device, _connected_device_rx) = watch::channel(None);
    let cancel = CancellationToken::new();
    let watcher = tokio::spawn(watch_device_peer(
        events_rx,
        pairing.clone(),
        Duration::from_secs(60),
        "dev-1".to_string(),
        test_driver_arc().await,
        connected_device,
        cancel.clone(),
    ));

    events.send(PeerEvent::Connected).await.unwrap();
    pairing
        .subscribe()
        .wait_for(|state| *state == PairingState::Connected)
        .await
        .unwrap();

    events.send(PeerEvent::Disconnected).await.unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(
        *pairing.borrow(),
        PairingState::Connected,
        "still inside the grace"
    );
    assert!(!watcher.is_finished());

    events.send(PeerEvent::Connected).await.unwrap();
    tokio::time::sleep(STATUS_BLIP_GRACE + Duration::from_millis(500)).await;
    assert_eq!(
        *pairing.borrow(),
        PairingState::Connected,
        "the reconnect must have cancelled the pending end"
    );
    assert!(!watcher.is_finished());

    drop(events);
    tokio::time::timeout(Duration::from_secs(5), watcher)
        .await
        .expect("the session ends when the peer does")
        .unwrap();
    assert_eq!(*pairing.borrow(), PairingState::Off);
}

#[tokio::test]
async fn a_device_sessions_disconnect_ends_the_session_after_the_grace() {
    let (pairing, _rx) = watch::channel(PairingState::Off);
    let (events, events_rx) = mpsc::channel(4);
    let (connected_device, _connected_device_rx) = watch::channel(None);
    let cancel = CancellationToken::new();
    let watcher = tokio::spawn(watch_device_peer(
        events_rx,
        pairing.clone(),
        Duration::from_secs(60),
        "dev-1".to_string(),
        test_driver_arc().await,
        connected_device,
        cancel,
    ));

    events.send(PeerEvent::Connected).await.unwrap();
    pairing
        .subscribe()
        .wait_for(|state| *state == PairingState::Connected)
        .await
        .unwrap();

    events.send(PeerEvent::Disconnected).await.unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(!watcher.is_finished(), "still inside the grace");

    tokio::time::timeout(Duration::from_secs(10), watcher)
        .await
        .expect("the grace must eventually end the session")
        .unwrap();
    assert_eq!(*pairing.borrow(), PairingState::Off);
}

#[tokio::test]
async fn a_device_sessions_peer_that_truly_ends_skips_the_grace() {
    let (pairing, _rx) = watch::channel(PairingState::Off);
    let (events, events_rx) = mpsc::channel(4);
    let (connected_device, _connected_device_rx) = watch::channel(None);
    let cancel = CancellationToken::new();
    let watcher = tokio::spawn(watch_device_peer(
        events_rx,
        pairing.clone(),
        Duration::from_secs(60),
        "dev-1".to_string(),
        test_driver_arc().await,
        connected_device,
        cancel,
    ));

    events.send(PeerEvent::Connected).await.unwrap();
    pairing
        .subscribe()
        .wait_for(|state| *state == PairingState::Connected)
        .await
        .unwrap();

    events.send(PeerEvent::Disconnected).await.unwrap();
    drop(events);

    tokio::time::timeout(Duration::from_secs(5), watcher)
        .await
        .expect("the post-exit path must not wait out the grace")
        .unwrap();
    assert_eq!(*pairing.borrow(), PairingState::Off);
}

#[tokio::test]
async fn pairing_url_honors_the_base_env_override_and_trims_trailing_slashes() {
    let _env_guard =
        SignalEnvGuard::acquire(&[(PAIRING_URL_BASE_ENV, Some("https://example.test/"))]).await;
    let code = generate_pairing_code();

    assert_eq!(
        pairing_url(&code),
        format!("https://example.test{PAIRING_URL_PATH}{code}")
    );

    std::env::remove_var(PAIRING_URL_BASE_ENV);
    assert_eq!(
        pairing_url(&code),
        format!("{PAIRING_URL_BASE_DEFAULT}{PAIRING_URL_PATH}{code}")
    );
}

#[tokio::test(start_paused = true)]
async fn cancelling_a_pump_with_a_pending_grace_leaves_a_live_devices_status_alone() {
    let (pairing, _rx) = watch::channel(PairingState::Connected);
    let (events, events_rx) = mpsc::channel(4);
    let cancel = CancellationToken::new();
    let link = cancel.child_token();
    let pump = tokio::spawn(pump_peer_events(
        events_rx,
        pairing.clone(),
        cancel.clone(),
        link,
    ));

    events.send(PeerEvent::Disconnected).await.unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(
        *pairing.borrow(),
        PairingState::Connected,
        "still inside the grace"
    );

    cancel.cancel();
    tokio::time::timeout(Duration::from_secs(1), pump)
        .await
        .expect("a cancelled pump must not linger")
        .unwrap();

    tokio::time::sleep(STATUS_BLIP_GRACE * 2).await;
    assert_eq!(
        *pairing.borrow(),
        PairingState::Connected,
        "a cancelled pump must never clobber a live device's status"
    );
}
