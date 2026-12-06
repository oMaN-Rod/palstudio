use std::path::PathBuf;
use std::sync::atomic::AtomicU64;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use ps_app::live::{LiveFrame, SignalSourceStatus};
use ps_app::AppState;
use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, mpsc, watch};
use tokio_util::sync::CancellationToken;

use super::broker_client::{
    default_broker_url, fetch_turn_ice_servers, run_host_broker_link, BrokerConfig, RoomKind,
};
use super::crypto::{
    derive_device_seal_key, derive_keys, derive_meet_room, generate_device_id,
    generate_pairing_code, generate_secret32, hex32, open, parse_hex32, PairingKeys,
};
use super::gamedata_source::{default_gamedata_path, run_file_source};
use super::peer::{HostPeer, IceServerConfig, PeerError, PeerEvent};
use super::remote_ctl;
use super::rest_source::{run_rest_source, RestSourceConfig};

const PAIRING_WINDOW: Duration = Duration::from_secs(5 * 60);
const PAIRING_URL_PATH: &str = "/signal#v1.";
const PAIRING_URL_BASE_DEFAULT: &str = "https://palstudio.app";
const PAIRING_URL_BASE_ENV: &str = "PS_SIGNAL_PAIRING_URL_BASE";
const STATUS_BLIP_GRACE: Duration = Duration::from_secs(5);
const CODE_GROUP_LEN: usize = 4;
const SIGNALING_CAPACITY: usize = 32;
const PEER_EVENT_CAPACITY: usize = 8;
const CTL_CAPACITY: usize = 16;

const IDENTITY_SECRET_KEY: &str = "signal_identity_secret_hex";
const ARMED_KEY: &str = "signal_armed";
const ARMED_FLAG_ON: &str = "1";
const ARMED_FLAG_OFF: &str = "0";
const MEET_RELINK_BACKOFF: Duration = Duration::from_secs(30);
const MEET_RELINK_BACKOFF_ENV: &str = "PS_SIGNAL_MEET_RELINK_BACKOFF_MS";
const REVOKE_CAPACITY: usize = 8;
const MEET_WRAPPER_VERSION: u8 = 1;
const ATTEMPT_TIMEOUT: Duration = Duration::from_secs(60);
const GUEST_AAD: &[u8] = b"guest";
const BASE64: base64::engine::general_purpose::GeneralPurpose =
    base64::engine::general_purpose::STANDARD;

const DEVICE_CREDENTIAL_ACK_TIMEOUT: Duration = Duration::from_secs(30);
const DEVICE_CREDENTIAL_ACK_TIMEOUT_ENV: &str = "PS_SIGNAL_DEVICE_ACK_TIMEOUT_MS";
const DEFAULT_DEVICE_NAME: &str = "Paired device";
const FALLBACK_DESKTOP_NAME: &str = "PalStudio";

const SESSION_END_FLUSH: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, PartialEq)]
pub enum SourceSelection {
    Off,
    File { path: Option<PathBuf> },
    Server { server_id: i64 },
}

#[derive(Debug, Clone, PartialEq)]
pub enum PairingState {
    Off,
    Waiting { code: String, expires_at_ms: i64 },
    Connected,
    Failed,
}

impl PairingState {
    pub fn label(&self) -> &'static str {
        match self {
            PairingState::Off => "off",
            PairingState::Waiting { .. } => "waiting",
            PairingState::Connected => "connected",
            PairingState::Failed => "failed",
        }
    }
}

pub fn group_code(code: &str) -> String {
    code.as_bytes()
        .chunks(CODE_GROUP_LEN)
        .map(|chunk| String::from_utf8_lossy(chunk).into_owned())
        .collect::<Vec<_>>()
        .join("-")
}

pub fn pairing_url(code: &str) -> String {
    format!("{}{PAIRING_URL_PATH}{code}", pairing_url_base())
}

fn pairing_url_base() -> String {
    std::env::var(PAIRING_URL_BASE_ENV)
        .ok()
        .map(|value| value.trim_end_matches('/').to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| PAIRING_URL_BASE_DEFAULT.to_string())
}

struct ActiveTask {
    cancel: CancellationToken,
    handle: tokio::task::JoinHandle<()>,
}

struct PairingSession {
    cancel: CancellationToken,
    tasks: Vec<tokio::task::JoinHandle<()>>,
    ctl_out: mpsc::Sender<String>,
    minted_device_rx: watch::Receiver<Option<String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectedDevice {
    pub device_id: String,
    pub name: String,
}

#[derive(Serialize, Deserialize)]
struct MeetWrapper {
    v: u8,
    device: String,
    blob: String,
}

#[derive(Debug, PartialEq)]
enum MeetRoute {
    Ignore,
    Forward,
    Redial,
    Open,
}

struct ArmedSession {
    cancel: CancellationToken,
    task: tokio::task::JoinHandle<()>,
    going_away: CancellationToken,
    revoke_tx: broadcast::Sender<String>,
}

#[derive(Clone)]
struct MeetChannels {
    state: Arc<AppState>,
    status_rx: watch::Receiver<SignalSourceStatus>,
    pairing_tx: watch::Sender<PairingState>,
    connected_device_tx: watch::Sender<Option<ConnectedDevice>>,
    revoke_tx: broadcast::Sender<String>,
    going_away: CancellationToken,
}

struct DeviceSession {
    device_id: String,
    seal_key: [u8; 32],
    open_blob: String,
    signaling_tx: mpsc::Sender<String>,
    cancel: CancellationToken,
    task: tokio::task::JoinHandle<()>,
    seq: u64,
}

pub struct SignalManager {
    active: Option<ActiveTask>,
    status_tx: watch::Sender<SignalSourceStatus>,
    status_rx: watch::Receiver<SignalSourceStatus>,
    pairing_tx: watch::Sender<PairingState>,
    pairing_rx: watch::Receiver<PairingState>,
    connected_device_tx: watch::Sender<Option<ConnectedDevice>>,
    connected_device_rx: watch::Receiver<Option<ConnectedDevice>>,
    pairing: Option<PairingSession>,
    armed: Option<ArmedSession>,
    frame_seq: Arc<AtomicU64>,
}

impl SignalManager {
    pub fn new() -> Self {
        let (status_tx, status_rx) = watch::channel(SignalSourceStatus::default());
        let (pairing_tx, pairing_rx) = watch::channel(PairingState::Off);
        let (connected_device_tx, connected_device_rx) = watch::channel(None);
        Self {
            active: None,
            status_tx,
            status_rx,
            pairing_tx,
            pairing_rx,
            connected_device_tx,
            connected_device_rx,
            pairing: None,
            armed: None,
            frame_seq: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn status(&self) -> SignalSourceStatus {
        self.status_rx.borrow().clone()
    }

    pub fn pairing(&self) -> PairingState {
        self.pairing_rx.borrow().clone()
    }

    pub fn connected_device(&self) -> Option<ConnectedDevice> {
        self.connected_device_rx.borrow().clone()
    }

    pub async fn set_source(
        &mut self,
        selection: SourceSelection,
        state: &Arc<AppState>,
    ) -> Result<(), String> {
        match selection {
            SourceSelection::Off => {
                self.cancel_active().await;
                state.live_bus.send_replace(None);
                self.status_tx.send_replace(SignalSourceStatus::default());
                Ok(())
            }
            SourceSelection::File { path } => {
                let path = match path {
                    Some(path) => path,
                    None => default_gamedata_path()
                        .ok_or_else(|| "No default game-data path on this platform".to_string())?,
                };
                self.cancel_active().await;
                let cancel = CancellationToken::new();
                let handle = tokio::spawn(run_file_source(
                    path,
                    state.live_bus.clone(),
                    self.status_tx.clone(),
                    self.frame_seq.clone(),
                    cancel.clone(),
                ));
                self.active = Some(ActiveTask { cancel, handle });
                Ok(())
            }
            SourceSelection::Server { server_id } => {
                let record = ps_db::servers::get_server(&*state.driver, server_id)
                    .await
                    .map_err(|error| error.to_string())?
                    .ok_or_else(|| "Server not found".to_string())?;
                let cfg = RestSourceConfig {
                    host: "127.0.0.1".to_string(),
                    port: record.rest_api_port as u16,
                    admin_password: record.admin_password,
                    endpoint_base: "v1/api".to_string(),
                };
                self.cancel_active().await;
                let cancel = CancellationToken::new();
                let handle = tokio::spawn(run_rest_source(
                    cfg,
                    state.live_bus.clone(),
                    self.status_tx.clone(),
                    self.frame_seq.clone(),
                    cancel.clone(),
                ));
                self.active = Some(ActiveTask { cancel, handle });
                Ok(())
            }
        }
    }

    pub async fn start_pairing(
        &mut self,
        state: &Arc<AppState>,
        ice_servers: Vec<IceServerConfig>,
    ) -> PairingState {
        self.cancel_pairing().await;

        let code = generate_pairing_code();
        let keys = derive_keys(&code);
        let room_id = keys.room_id.clone();
        let cancel = CancellationToken::new();
        let expires_at_ms = now_ms() + PAIRING_WINDOW.as_millis() as i64;
        self.pairing_tx.send_replace(PairingState::Waiting {
            code,
            expires_at_ms,
        });

        let (to_guest_tx, to_guest_rx) = mpsc::channel(SIGNALING_CAPACITY);
        let (from_guest_tx, from_guest_rx) = mpsc::channel(SIGNALING_CAPACITY);
        let (events_tx, events_rx) = mpsc::channel(PEER_EVENT_CAPACITY);
        let (ctl_out_tx, ctl_out_rx) = mpsc::channel(CTL_CAPACITY);
        let (ctl_in_tx, ctl_in_rx) = mpsc::channel(CTL_CAPACITY);

        let link_cancel = cancel.child_token();
        let link = tokio::spawn(run_host_broker_link(
            BrokerConfig {
                base_ws_url: default_broker_url(),
            },
            room_id,
            RoomKind::Pair,
            to_guest_rx,
            from_guest_tx,
            link_cancel.clone(),
        ));

        let mut ice = fetch_turn_ice_servers().await;
        ice.extend(ice_servers);

        let live_rx = state.live_bus.subscribe();
        let status_rx = self.status_rx.clone();
        let peer = tokio::spawn(run_peer_session(
            HostPeer::run(
                keys,
                ice,
                from_guest_rx,
                to_guest_tx,
                live_rx,
                status_rx,
                ctl_out_rx,
                ctl_in_tx,
                events_tx,
                cancel.clone(),
            ),
            self.pairing_tx.clone(),
            cancel.clone(),
        ));

        let pump = tokio::spawn(pump_peer_events(
            events_rx,
            self.pairing_tx.clone(),
            cancel.clone(),
            link_cancel,
        ));
        let window = tokio::spawn(run_pairing_window(
            PAIRING_WINDOW,
            self.pairing_tx.clone(),
            cancel.clone(),
        ));
        let (minted_device_tx, minted_device_rx) = watch::channel(None);
        let mint_driver = state.driver.clone();
        let mint_pairing_rx = self.pairing_tx.subscribe();
        let mint_ctl_out = ctl_out_tx.clone();
        let mint_ack_timeout = device_credential_ack_timeout();
        let mint_cancel = cancel.clone();
        let remote_ctl_app = Arc::clone(state);
        let remote_ctl_ctl_out = ctl_out_tx.clone();
        let remote_ctl_cancel = cancel.clone();
        let credential = tokio::spawn(async move {
            let ctl_in_rx = run_credential_mint(
                mint_driver,
                mint_pairing_rx,
                mint_ctl_out,
                ctl_in_rx,
                mint_ack_timeout,
                minted_device_tx,
                mint_cancel,
            )
            .await;
            remote_ctl::run_ctl_bridge(
                ctl_in_rx,
                remote_ctl_ctl_out,
                remote_ctl_app,
                remote_ctl_cancel,
            )
            .await;
        });

        self.pairing = Some(PairingSession {
            cancel,
            tasks: vec![link, peer, pump, window, credential],
            ctl_out: ctl_out_tx,
            minted_device_rx,
        });
        self.pairing()
    }

    fn pairing_guest_connected(&self) -> bool {
        self.pairing.is_some()
            && matches!(*self.pairing_rx.borrow(), PairingState::Connected)
            && self.connected_device_rx.borrow().is_none()
    }

    pub async fn stop_pairing(&mut self) {
        if self.pairing_guest_connected() {
            if let Some(session) = &self.pairing {
                send_session_end(&session.ctl_out, &session.cancel).await;
            }
        }
        self.cancel_pairing().await;
        let device_connected = self.connected_device_rx.borrow().is_some();
        self.pairing_tx.send_if_modified(|state| {
            if matches!(state, PairingState::Off)
                || (device_connected && matches!(state, PairingState::Connected))
            {
                return false;
            }
            *state = PairingState::Off;
            true
        });
    }

    pub fn armed(&self) -> bool {
        self.armed.is_some()
    }

    pub async fn set_armed(&mut self, armed: bool, state: &Arc<AppState>) -> Result<(), String> {
        let changed = armed != self.armed();
        if changed {
            if armed {
                self.arm(state).await?;
            } else {
                self.cancel_armed().await;
            }
        }
        let flag = if armed { ARMED_FLAG_ON } else { ARMED_FLAG_OFF };
        if let Err(error) = ps_db::meta::set(&*state.driver, ARMED_KEY, flag).await {
            if changed {
                self.revert_arming(armed, state).await;
            }
            return Err(error.to_string());
        }
        Ok(())
    }

    async fn revert_arming(&mut self, attempted: bool, state: &Arc<AppState>) {
        if attempted {
            self.cancel_armed().await;
        } else if let Err(error) = self.arm(state).await {
            tracing::warn!(
                %error,
                "signal: could not restore the meet link after a disarm that was never recorded"
            );
        }
    }

    pub async fn restore_armed(&mut self, state: &Arc<AppState>) -> Result<(), String> {
        let stored = ps_db::meta::get(&*state.driver, ARMED_KEY)
            .await
            .map_err(|error| error.to_string())?;
        if stored.as_deref() != Some(ARMED_FLAG_ON) {
            return Ok(());
        }
        self.arm(state).await
    }

    pub async fn reset_remote_access(&mut self, state: &Arc<AppState>) -> Result<(), String> {
        let armed = self.armed();
        self.cancel_armed().await;
        self.stop_pairing().await;
        ps_db::signal_devices::delete_all_devices(&*state.driver)
            .await
            .map_err(|error| error.to_string())?;
        ps_db::meta::set(
            &*state.driver,
            IDENTITY_SECRET_KEY,
            &hex32(&generate_secret32()),
        )
        .await
        .map_err(|error| error.to_string())?;
        if armed {
            self.arm(state).await?;
        }
        Ok(())
    }

    pub async fn revoke_device_session(&mut self, device_id: &str) {
        if let Some(session) = &self.armed {
            let _ = session.revoke_tx.send(device_id.to_string());
        }
        let minted = self
            .pairing
            .as_ref()
            .and_then(|session| session.minted_device_rx.borrow().clone());
        if minted.as_deref() == Some(device_id) {
            self.stop_pairing().await;
        }
    }

    async fn arm(&mut self, state: &Arc<AppState>) -> Result<(), String> {
        if self.armed() {
            return Ok(());
        }
        let identity = load_or_mint_identity(&*state.driver).await?;
        let room_id = derive_meet_room(&identity);
        let cancel = CancellationToken::new();
        let going_away = CancellationToken::new();
        let (revoke_tx, _) = broadcast::channel(REVOKE_CAPACITY);
        let task = tokio::spawn(run_armed_link(
            room_id,
            MeetChannels {
                state: state.clone(),
                status_rx: self.status_rx.clone(),
                pairing_tx: self.pairing_tx.clone(),
                connected_device_tx: self.connected_device_tx.clone(),
                revoke_tx: revoke_tx.clone(),
                going_away: going_away.clone(),
            },
            meet_relink_backoff(),
            cancel.clone(),
        ));

        self.armed = Some(ArmedSession {
            cancel,
            task,
            going_away,
            revoke_tx,
        });
        Ok(())
    }

    async fn cancel_active(&mut self) {
        if let Some(active) = self.active.take() {
            active.cancel.cancel();
            let _ = active.handle.await;
        }
    }

    async fn cancel_pairing(&mut self) {
        if let Some(session) = self.pairing.take() {
            session.cancel.cancel();
            for task in session.tasks {
                let _ = task.await;
            }
        }
    }

    async fn cancel_armed(&mut self) {
        if let Some(session) = self.armed.take() {
            session.cancel.cancel();
            let _ = session.task.await;
        }
    }

    pub async fn shutdown(&mut self) {
        self.cancel_active().await;
        if let Some(session) = &self.armed {
            session.going_away.cancel();
        }
        self.cancel_armed().await;
        self.stop_pairing().await;
    }
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

async fn send_session_end(ctl_out: &mpsc::Sender<String>, alive: &CancellationToken) {
    let envelope = serde_json::json!({ "type": "session_end", "data": {} }).to_string();
    let queued = tokio::select! {
        _ = alive.cancelled() => return,
        sent = tokio::time::timeout(SESSION_END_FLUSH, ctl_out.send(envelope)) => {
            matches!(sent, Ok(Ok(())))
        }
    };
    if !queued {
        return;
    }
    tokio::select! {
        _ = alive.cancelled() => {}
        _ = tokio::time::sleep(SESSION_END_FLUSH) => {}
    }
}

async fn load_or_mint_identity(db: &dyn ps_db::DbDriver) -> Result<[u8; 32], String> {
    let stored = ps_db::meta::get(db, IDENTITY_SECRET_KEY)
        .await
        .map_err(|error| error.to_string())?;
    if let Some(secret) = stored.as_deref().and_then(parse_hex32) {
        return Ok(secret);
    }
    let secret = generate_secret32();
    ps_db::meta::set(db, IDENTITY_SECRET_KEY, &hex32(&secret))
        .await
        .map_err(|error| error.to_string())?;
    Ok(secret)
}

async fn device_seal_key(db: &dyn ps_db::DbDriver, device_id: &str) -> Option<[u8; 32]> {
    let devices = ps_db::signal_devices::list_devices(db).await.ok()?;
    let device = devices
        .into_iter()
        .find(|device| device.device_id == device_id)?;
    parse_hex32(&device.secret_hex).map(|secret| derive_device_seal_key(&secret))
}

async fn device_name(db: &dyn ps_db::DbDriver, device_id: &str) -> Option<String> {
    let devices = ps_db::signal_devices::list_devices(db).await.ok()?;
    devices
        .into_iter()
        .find(|device| device.device_id == device_id)
        .map(|device| device.name)
}

fn device_credential_ack_timeout() -> Duration {
    std::env::var(DEVICE_CREDENTIAL_ACK_TIMEOUT_ENV)
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .map(Duration::from_millis)
        .unwrap_or(DEVICE_CREDENTIAL_ACK_TIMEOUT)
}

fn desktop_hostname() -> String {
    sysinfo::System::host_name()
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| FALLBACK_DESKTOP_NAME.to_string())
}

fn trimmed_or_default(name: &str, default: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        default.to_string()
    } else {
        trimmed.to_string()
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_credential_mint(
    driver: Arc<dyn ps_db::DbDriver>,
    mut pairing_rx: watch::Receiver<PairingState>,
    ctl_out_tx: mpsc::Sender<String>,
    mut ctl_in_rx: mpsc::Receiver<serde_json::Value>,
    ack_timeout: Duration,
    minted_device_tx: watch::Sender<Option<String>>,
    cancel: CancellationToken,
) -> mpsc::Receiver<serde_json::Value> {
    tokio::select! {
        _ = cancel.cancelled() => return ctl_in_rx,
        result = pairing_rx.wait_for(|state| matches!(state, PairingState::Connected)) => {
            if result.is_err() {
                return ctl_in_rx;
            }
        }
    }

    let identity = match load_or_mint_identity(&*driver).await {
        Ok(identity) => identity,
        Err(error) => {
            tracing::warn!(%error, "signal: failed to load or mint the identity secret while minting a device credential");
            return ctl_in_rx;
        }
    };
    let device_id = generate_device_id();
    let device_secret = generate_secret32();
    let envelope = serde_json::json!({
        "type": "device_credential",
        "data": {
            "deviceId": device_id,
            "deviceSecret": hex32(&device_secret),
            "meetRoom": derive_meet_room(&identity),
            "desktopName": desktop_hostname(),
        }
    })
    .to_string();
    tokio::select! {
        _ = cancel.cancelled() => return ctl_in_rx,
        sent = ctl_out_tx.send(envelope) => {
            if sent.is_err() {
                return ctl_in_rx;
            }
        }
    }

    let Some(name) = await_device_credential_ack(&mut ctl_in_rx, ack_timeout, &cancel).await else {
        return ctl_in_rx;
    };

    let device = ps_db::signal_devices::SignalDevice {
        device_id,
        secret_hex: hex32(&device_secret),
        name: trimmed_or_default(&name, DEFAULT_DEVICE_NAME),
        created_at_ms: now_ms(),
        last_seen_ms: None,
    };
    match ps_db::signal_devices::insert_device(&*driver, &device).await {
        Ok(()) => {
            minted_device_tx.send_replace(Some(device.device_id));
        }
        Err(error) => {
            tracing::warn!(%error, "signal: failed to persist a newly paired device")
        }
    }
    ctl_in_rx
}

async fn await_device_credential_ack(
    ctl_in_rx: &mut mpsc::Receiver<serde_json::Value>,
    timeout: Duration,
    cancel: &CancellationToken,
) -> Option<String> {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        tokio::select! {
            _ = cancel.cancelled() => return None,
            _ = tokio::time::sleep_until(deadline) => return None,
            envelope = ctl_in_rx.recv() => {
                let envelope = envelope?;
                if envelope.get("type").and_then(|t| t.as_str()) != Some("device_credential") {
                    continue;
                }
                return Some(
                    envelope["data"]["name"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string(),
                );
            }
        }
    }
}

fn parse_meet_wrapper(text: &str) -> Option<MeetWrapper> {
    let wrapper: MeetWrapper = serde_json::from_str(text).ok()?;
    (wrapper.v == MEET_WRAPPER_VERSION).then_some(wrapper)
}

fn route_wrapper(active: Option<(&str, &[u8; 32])>, device: &str, blob: &str) -> MeetRoute {
    match active {
        None => MeetRoute::Open,
        Some((active_device, seal_key)) if active_device == device => {
            if opens_as_offer(seal_key, blob) {
                MeetRoute::Redial
            } else {
                MeetRoute::Forward
            }
        }
        Some(_) => MeetRoute::Ignore,
    }
}

fn opens_as_offer(seal_key: &[u8; 32], blob: &str) -> bool {
    let Ok(sealed) = BASE64.decode(blob) else {
        return false;
    };
    let Ok(plaintext) = open(seal_key, &sealed, GUEST_AAD) else {
        return false;
    };
    let Ok(envelope) = serde_json::from_slice::<serde_json::Value>(&plaintext) else {
        return false;
    };
    envelope.get("t").and_then(|t| t.as_str()) == Some("offer")
}

fn meet_relink_backoff() -> Duration {
    std::env::var(MEET_RELINK_BACKOFF_ENV)
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .map(Duration::from_millis)
        .unwrap_or(MEET_RELINK_BACKOFF)
}

async fn run_armed_link(
    room_id: String,
    channels: MeetChannels,
    backoff: Duration,
    cancel: CancellationToken,
) {
    loop {
        let (to_guest_tx, to_guest_rx) = mpsc::channel(SIGNALING_CAPACITY);
        let (from_guest_tx, from_guest_rx) = mpsc::channel(SIGNALING_CAPACITY);

        let attempt = cancel.child_token();
        let mut link = tokio::spawn(run_host_broker_link(
            BrokerConfig {
                base_ws_url: default_broker_url(),
            },
            room_id.clone(),
            RoomKind::Meet,
            to_guest_rx,
            from_guest_tx,
            attempt.child_token(),
        ));
        let mut listener = tokio::spawn(run_meet_listener(
            room_id.clone(),
            from_guest_rx,
            to_guest_tx,
            channels.clone(),
            attempt.child_token(),
        ));

        let link_ended = tokio::select! {
            _ = &mut link => true,
            _ = &mut listener => false,
        };
        attempt.cancel();
        if link_ended {
            let _ = listener.await;
        } else {
            let _ = link.await;
        }
        if cancel.is_cancelled() {
            break;
        }

        tracing::warn!(
            backoff_ms = backoff.as_millis() as u64,
            "signal: the meet link ended while armed; dialing again after a backoff"
        );
        tokio::select! {
            _ = cancel.cancelled() => break,
            _ = tokio::time::sleep(backoff) => {}
        }
    }
}

async fn run_meet_listener(
    room_id: String,
    mut from_guest_rx: mpsc::Receiver<String>,
    to_guest_tx: mpsc::Sender<String>,
    channels: MeetChannels,
    cancel: CancellationToken,
) {
    let (ended_tx, mut ended_rx) = mpsc::channel::<u64>(4);
    let mut revoked_rx = channels.revoke_tx.subscribe();
    let mut active: Option<DeviceSession> = None;
    let mut sessions: u64 = 0;

    loop {
        tokio::select! {
            _ = cancel.cancelled() => break,
            revoked = revoked_rx.recv() => {
                let ends_the_session = match revoked {
                    Ok(device_id) => active
                        .as_ref()
                        .is_some_and(|session| session.device_id == device_id),
                    Err(broadcast::error::RecvError::Lagged(_)) => true,
                    Err(broadcast::error::RecvError::Closed) => break,
                };
                if ends_the_session {
                    if let Some(session) = active.take() {
                        session.cancel.cancel();
                        while ended_rx.try_recv().is_ok() {}
                        let _ = session.task.await;
                    }
                }
            }
            ended = ended_rx.recv() => {
                let Some(seq) = ended else { break };
                if active.as_ref().is_some_and(|session| session.seq == seq) {
                    if let Some(session) = active.take() {
                        let _ = session.task.await;
                    }
                }
            }
            incoming = from_guest_rx.recv() => {
                let Some(text) = incoming else { break };
                let Some(wrapper) = parse_meet_wrapper(&text) else { continue };
                if active
                    .as_ref()
                    .is_some_and(|session| session.open_blob == wrapper.blob)
                {
                    continue;
                }
                let route = route_wrapper(
                    active.as_ref().map(|s| (s.device_id.as_str(), &s.seal_key)),
                    &wrapper.device,
                    &wrapper.blob,
                );
                match route {
                    MeetRoute::Ignore => {}
                    MeetRoute::Forward => {
                        let Some(session) = active.as_ref() else { continue };
                        tokio::select! {
                            _ = cancel.cancelled() => break,
                            sent = session.signaling_tx.send(wrapper.blob) => { sent.ok(); }
                        }
                    }
                    MeetRoute::Redial => {
                        let Some(session) = active.take() else { continue };
                        let seal_key = session.seal_key;
                        session.cancel.cancel();
                        while ended_rx.try_recv().is_ok() {}
                        let _ = session.task.await;
                        sessions += 1;
                        active = Some(
                            start_device_session(
                                &room_id,
                                wrapper.device,
                                seal_key,
                                wrapper.blob,
                                &channels,
                                &to_guest_tx,
                                &ended_tx,
                                sessions,
                                &cancel,
                            )
                            .await,
                        );
                    }
                    MeetRoute::Open => {
                        let Some(seal_key) = device_seal_key(&*channels.state.driver, &wrapper.device).await else {
                            continue;
                        };
                        if !opens_as_offer(&seal_key, &wrapper.blob) {
                            continue;
                        }
                        sessions += 1;
                        active = Some(
                            start_device_session(
                                &room_id,
                                wrapper.device,
                                seal_key,
                                wrapper.blob,
                                &channels,
                                &to_guest_tx,
                                &ended_tx,
                                sessions,
                                &cancel,
                            )
                            .await,
                        );
                    }
                }
            }
        }
    }

    if let Some(session) = active.take() {
        session.cancel.cancel();
        while ended_rx.try_recv().is_ok() {}
        let _ = session.task.await;
    }
}

#[allow(clippy::too_many_arguments)]
async fn start_device_session(
    room_id: &str,
    device: String,
    seal_key: [u8; 32],
    offer: String,
    channels: &MeetChannels,
    to_guest_tx: &mpsc::Sender<String>,
    ended_tx: &mpsc::Sender<u64>,
    seq: u64,
    cancel: &CancellationToken,
) -> DeviceSession {
    let (signaling_tx, signaling_rx) = mpsc::channel(SIGNALING_CAPACITY);
    let open_blob = offer.clone();
    signaling_tx.send(offer).await.ok();
    let session_cancel = cancel.child_token();
    let task = tokio::spawn(run_device_session(
        PairingKeys {
            room_id: room_id.to_string(),
            seal_key,
        },
        signaling_rx,
        to_guest_tx.clone(),
        channels.state.live_bus.subscribe(),
        channels.status_rx.clone(),
        channels.pairing_tx.clone(),
        ended_tx.clone(),
        seq,
        device.clone(),
        channels.state.driver.clone(),
        Arc::clone(&channels.state),
        channels.connected_device_tx.clone(),
        channels.going_away.clone(),
        session_cancel.clone(),
    ));
    DeviceSession {
        device_id: device,
        seal_key,
        open_blob,
        signaling_tx,
        cancel: session_cancel,
        task,
        seq,
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_device_session(
    keys: PairingKeys,
    signaling_rx: mpsc::Receiver<String>,
    signaling_tx: mpsc::Sender<String>,
    live_rx: watch::Receiver<Option<LiveFrame>>,
    status_rx: watch::Receiver<SignalSourceStatus>,
    pairing_tx: watch::Sender<PairingState>,
    ended_tx: mpsc::Sender<u64>,
    seq: u64,
    device_id: String,
    driver: Arc<dyn ps_db::DbDriver>,
    app: Arc<AppState>,
    connected_device: watch::Sender<Option<ConnectedDevice>>,
    going_away: CancellationToken,
    cancel: CancellationToken,
) {
    let (events_tx, events_rx) = mpsc::channel(PEER_EVENT_CAPACITY);
    let (ctl_out_tx, ctl_out_rx) = mpsc::channel(CTL_CAPACITY);
    let (ctl_in_tx, ctl_in_rx) = mpsc::channel(CTL_CAPACITY);

    let peer_cancel = CancellationToken::new();
    let peer_token = peer_cancel.clone();
    let ice_servers = fetch_turn_ice_servers().await;
    let peer = tokio::spawn(async move {
        if let Err(error) = HostPeer::run(
            keys,
            ice_servers,
            signaling_rx,
            signaling_tx,
            live_rx,
            status_rx,
            ctl_out_rx,
            ctl_in_tx,
            events_tx,
            peer_token,
        )
        .await
        {
            tracing::warn!(%error, "signal device peer ended with an error");
        }
    });
    let remote_ctl_task = tokio::spawn(remote_ctl::run_ctl_bridge(
        ctl_in_rx,
        ctl_out_tx.clone(),
        app,
        cancel.clone(),
    ));

    let connected = watch_device_peer(
        events_rx,
        pairing_tx,
        ATTEMPT_TIMEOUT,
        device_id,
        driver,
        connected_device,
        cancel.clone(),
    )
    .await;
    if connected && cancel.is_cancelled() && !going_away.is_cancelled() {
        send_session_end(&ctl_out_tx, &peer_cancel).await;
    }
    cancel.cancel();
    peer_cancel.cancel();
    let _ = peer.await;
    let _ = remote_ctl_task.await;
    ended_tx.send(seq).await.ok();
}

#[allow(clippy::too_many_arguments)]
async fn watch_device_peer(
    mut events: mpsc::Receiver<PeerEvent>,
    pairing: watch::Sender<PairingState>,
    attempt_timeout: Duration,
    device_id: String,
    driver: Arc<dyn ps_db::DbDriver>,
    connected_device: watch::Sender<Option<ConnectedDevice>>,
    cancel: CancellationToken,
) -> bool {
    let deadline = tokio::time::Instant::now() + attempt_timeout;
    let mut connected = false;
    let mut pending_end_at: Option<tokio::time::Instant> = None;
    loop {
        tokio::select! {
            _ = cancel.cancelled() => break,
            _ = tokio::time::sleep_until(deadline), if !connected => {
                tracing::debug!("signal: abandoning a device session that never connected");
                break;
            }
            _ = sleep_until_or_forever(pending_end_at) => break,
            event = events.recv() => {
                let Some(event) = event else { break };
                match event {
                    PeerEvent::Connected => {
                        connected = true;
                        pending_end_at = None;
                        pairing.send_replace(PairingState::Connected);
                        if let Err(error) =
                            ps_db::signal_devices::touch_device(&*driver, &device_id, now_ms()).await
                        {
                            tracing::warn!(%error, "signal: failed to record a device's last-seen time");
                        }
                        let name = device_name(&*driver, &device_id).await.unwrap_or_default();
                        connected_device.send_replace(Some(ConnectedDevice {
                            device_id: device_id.clone(),
                            name,
                        }));
                    }
                    PeerEvent::Disconnected if connected => {
                        pending_end_at = Some(tokio::time::Instant::now() + STATUS_BLIP_GRACE);
                    }
                    PeerEvent::Disconnected | PeerEvent::Failed => break,
                }
            }
        }
    }
    if connected {
        pairing.send_if_modified(|state| {
            if matches!(state, PairingState::Connected) {
                *state = PairingState::Off;
                true
            } else {
                false
            }
        });
        connected_device.send_replace(None);
    }
    connected
}

async fn run_peer_session(
    peer: impl std::future::Future<Output = Result<(), PeerError>>,
    pairing: watch::Sender<PairingState>,
    cancel: CancellationToken,
) {
    if let Err(error) = peer.await {
        tracing::warn!(%error, "signal peer ended with an error");
    }
    if !cancel.is_cancelled() {
        pairing.send_if_modified(|state| {
            if matches!(state, PairingState::Waiting { .. }) {
                *state = PairingState::Failed;
                true
            } else {
                false
            }
        });
    }
    cancel.cancel();
}

async fn sleep_until_or_forever(deadline: Option<tokio::time::Instant>) {
    match deadline {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

async fn pump_peer_events(
    mut events: mpsc::Receiver<PeerEvent>,
    pairing: watch::Sender<PairingState>,
    cancel: CancellationToken,
    link: CancellationToken,
) {
    let mut pending_off_at: Option<tokio::time::Instant> = None;
    loop {
        tokio::select! {
            biased;
            _ = cancel.cancelled() => break,
            event = events.recv() => {
                let Some(event) = event else {
                    if pending_off_at.take().is_some() && !cancel.is_cancelled() {
                        pairing.send_replace(PairingState::Off);
                    }
                    break;
                };
                if cancel.is_cancelled() {
                    break;
                }
                match event {
                    PeerEvent::Connected => {
                        link.cancel();
                        pending_off_at = None;
                        pairing.send_replace(PairingState::Connected);
                    }
                    PeerEvent::Disconnected => {
                        pending_off_at = Some(tokio::time::Instant::now() + STATUS_BLIP_GRACE);
                    }
                    PeerEvent::Failed => {
                        pending_off_at = None;
                        pairing.send_replace(PairingState::Failed);
                    }
                }
            }
            _ = sleep_until_or_forever(pending_off_at) => {
                if !cancel.is_cancelled() {
                    pairing.send_replace(PairingState::Off);
                }
                pending_off_at = None;
            }
        }
    }
}

async fn run_pairing_window(
    window: Duration,
    pairing: watch::Sender<PairingState>,
    cancel: CancellationToken,
) {
    tokio::select! {
        _ = cancel.cancelled() => {}
        _ = tokio::time::sleep(window) => {
            let expired = pairing.send_if_modified(|state| {
                if matches!(state, PairingState::Waiting { .. }) {
                    *state = PairingState::Off;
                    true
                } else {
                    false
                }
            });
            if expired {
                cancel.cancel();
            }
        }
    }
}

impl Default for SignalManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests;
