//! The /ws/{client_id} endpoint: one connection loop per client.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use futures::{SinkExt, StreamExt};

use uuid::Uuid;

use ps_core::session::Session;

use crate::dispatcher::{dispatch, HandlerCtx, SessionAttachment};
use crate::emitter::Emitter;
use crate::envelope::Envelope;
use crate::messages::MessageType;
use crate::AppState;

/// Network messages are deliberately bounded. A save import must fit inside
/// this limit, but a peer must never be able to reserve a gigabyte per frame.
pub const MAX_WS_MESSAGE_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_WS_FRAME_BYTES: usize = MAX_WS_MESSAGE_BYTES;
/// Per-connection outgoing byte budget: frames may pile up while the client
/// is slow, but a client that stops draining entirely is disconnected rather
/// than allowed to grow the queue without bound.
const WS_MAX_QUEUED_BYTES: usize = 64 * 1024 * 1024;
const WS_WRITE_TIMEOUT: Duration = Duration::from_secs(30);
const WS_IDLE_TIMEOUT: Duration = Duration::from_secs(5 * 60);
const POLICY_POLL_INTERVAL: Duration = Duration::from_secs(1);

pub async fn ws_upgrade(
    upgrade: WebSocketUpgrade,
    Path(client_id): Path<String>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    State(app): State<Arc<AppState>>,
    axum::Extension(runtime): axum::Extension<Arc<crate::network::NetworkRuntime>>,
) -> Response {
    // The network gate has already refused disallowed/unauthenticated peers;
    // here the verdict is stamped onto the connection so the dispatcher can
    // enforce the write allowlist per message. Funnel-forwarded clients are
    // judged by their forwarded address, never as the proxy's loopback.
    // Websocket upgrades bypass CORS and every browser same-origin guard:
    // a page anywhere on the web can dial `ws://127.0.0.1:<port>/ws/…` and
    // inherit this server's verdict for the visitor's own loopback address
    // — the trusted seat. Browsers always send `Origin` on websocket dials
    // and cannot forge it, so refuse upgrades whose origin is neither this
    // server's own authority nor a loopback origin (dev servers and
    // proxies on localhost). Clients that send no `Origin` (curl, the
    // wire-contract test client, headless tooling) are unaffected.
    if !ws_origin_allowed(&headers) {
        tracing::warn!(%client_id, "websocket upgrade refused: cross-site origin");
        return (StatusCode::FORBIDDEN, "cross-site websocket origin refused").into_response();
    }
    let inbound = runtime.inbound(peer.ip(), &headers);
    let direct = matches!(inbound, crate::network::InboundPeer::Direct(_));
    let peer_ip = inbound.effective();
    let acl = if direct {
        crate::network_policy::acl_for(&app.network_policy, peer_ip)
    } else {
        crate::network_policy::acl_for_forwarded(&app.network_policy, peer_ip)
    };
    let is_loopback = is_loopback_peer(peer) && direct;
    let policy_generation = crate::network_policy::policy_generation(&app.network_policy);
    let session_token = crate::network::session_token_from(&headers);
    upgrade
        .max_message_size(MAX_WS_MESSAGE_BYTES)
        .max_frame_size(MAX_WS_FRAME_BYTES)
        .on_upgrade(move |socket| {
            connection_loop(
                socket,
                client_id,
                peer_ip,
                !direct,
                is_loopback,
                acl.can_write,
                policy_generation,
                session_token,
                app,
            )
        })
}

fn is_loopback_peer(peer: SocketAddr) -> bool {
    peer.ip().to_canonical().is_loopback()
}

/// True when the upgrade's `Origin` is acceptable: same authority as the
/// request's `Host`, or a loopback origin (`localhost`, a loopback IP).
///
/// A loopback origin is accepted whatever the `Host` says, port included: a
/// dev server or proxy on `localhost:5173` that forwards to this server as
/// `localhost:5174` presents the same host name with two different ports,
/// and refusing that pair (while accepting `localhost` against any other
/// host) broke every page opened at `localhost` instead of `127.0.0.1`.
///
/// The port comparison only applies when BOTH authorities state one: an
/// omitted port is the scheme default (80/443 — e.g. a Tailscale Funnel
/// hostname behind its TLS terminator) and must not fail the match, while
/// two explicit ports on the same host are genuinely different origins.
fn ws_origin_allowed(headers: &HeaderMap) -> bool {
    let Some(origin) = headers
        .get(axum::http::header::ORIGIN)
        .and_then(|value| value.to_str().ok())
    else {
        return true;
    };
    // Sandboxed frames send the literal "null"; nothing legitimate here
    // runs in one.
    if origin.eq_ignore_ascii_case("null") {
        return false;
    }
    let Some((_scheme, authority)) = origin.split_once("://") else {
        return false;
    };
    let origin_authority = authority.split(['/', '?', '#']).next().unwrap_or("");
    let (origin_host, origin_port) = split_authority(origin_authority);
    if is_loopback_host(origin_host) {
        return true;
    }
    let Some(host_header) = headers
        .get(axum::http::header::HOST)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
    else {
        // No Host to compare against, and the origin is not loopback.
        return false;
    };
    let (host_name, host_port) = split_authority(host_header);
    origin_host.eq_ignore_ascii_case(host_name)
        && match (origin_port, host_port) {
            (Some(origin_port), Some(host_port)) => origin_port == host_port,
            _ => true,
        }
}

fn is_loopback_host(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<IpAddr>()
            .map(|ip| ip.is_loopback())
            .unwrap_or(false)
}

/// Splits `host[:port]` (IPv6 in brackets) into its name and optional port.
fn split_authority(authority: &str) -> (&str, Option<u16>) {
    if let Some(rest) = authority.strip_prefix('[') {
        if let Some((host, tail)) = rest.split_once(']') {
            return (host, tail.strip_prefix(':').and_then(|p| p.parse().ok()));
        }
    }
    match authority.rsplit_once(':') {
        Some((host, port)) => match port.parse::<u16>() {
            Ok(port) => (host, Some(port)),
            Err(_) => (authority, None),
        },
        None => (authority, None),
    }
}

/// Increments `AppState::live_connections` on construction and decrements it on
/// drop, so the gauge also unwinds on an early `return` or a panic inside
/// `connection_loop`. The increment lives in `new` so the pairing is structural:
/// no edit can slip a fallible call between "increment" and "build the guard".
struct LiveConnectionGuard(tokio::sync::watch::Sender<usize>);

impl LiveConnectionGuard {
    fn new(sender: tokio::sync::watch::Sender<usize>) -> Self {
        sender.send_modify(|count| *count += 1);
        Self(sender)
    }
}

impl Drop for LiveConnectionGuard {
    fn drop(&mut self) {
        self.0.send_modify(|count| *count = count.saturating_sub(1));
    }
}

/// Receives text frames until the client disconnects. Each connection owns its
/// own `Session`, so two browser tabs never clobber each other.
async fn connection_loop(
    socket: WebSocket,
    client_id: String,
    peer: IpAddr,
    forwarded: bool,
    is_loopback: bool,
    write_allowed: bool,
    policy_generation: u64,
    session_token: Option<String>,
    app: Arc<AppState>,
) {
    tracing::info!(%client_id, %peer, forwarded, is_loopback, write_allowed, "client connected");
    let _live_connection_guard = LiveConnectionGuard::new(app.live_connections.clone());

    let (mut outgoing_sink, mut incoming_stream) = socket.split();
    let (frame_sender, mut frame_receiver) = tokio::sync::mpsc::unbounded_channel::<String>();
    let queue_guard = ps_app::emitter::OutgoingQueueGuard::new(WS_MAX_QUEUED_BYTES);

    // Drains the mpsc channel onto the socket so handlers never block on I/O.
    // Exits when the channel closes (all Emitters dropped) or the send fails
    // (client gone) — either way `frame_receiver.recv()` eventually returns
    // `None` or the loop `break`s, so this task always terminates. A client
    // that stops draining trips the queue budget and is disconnected here:
    // frames are never dropped one by one from a live connection.
    let writer_guard = Arc::clone(&queue_guard);
    let writer_task = tokio::spawn(async move {
        while let Some(frame) = frame_receiver.recv().await {
            if writer_guard.is_terminated() {
                tracing::warn!("websocket writer terminating an over-budget connection");
                break;
            }
            match tokio::time::timeout(
                WS_WRITE_TIMEOUT,
                outgoing_sink.send(Message::Text(frame.clone().into())),
            )
            .await
            {
                Ok(Ok(())) => writer_guard.release(frame.len()),
                Ok(Err(error)) => {
                    tracing::debug!(%error, "websocket writer closed");
                    break;
                }
                Err(_) => {
                    tracing::warn!("websocket writer timed out; closing connection");
                    break;
                }
            }
        }
    });

    let emitter = Emitter::new_network(frame_sender, MAX_WS_MESSAGE_BYTES, queue_guard);

    // The connection owns ONE session `Arc` slot, reused for every message so
    // per-connection state (a loaded save, gamepass scan results, a transfer
    // source) persists across messages. A load registers this `Arc` in
    // `AppState::sessions` under a fresh id; `reattach_session` can REPLACE the
    // slot with the store's arc for another id, so it is `mut`.
    let mut current_session: Arc<tokio::sync::Mutex<Session>> =
        Arc::new(tokio::sync::Mutex::new(Session::new()));
    let mut current_session_id: Option<Uuid> = None;
    // Owned per-connection, dropped when the socket closes; lives across every
    // message the connection dispatches.
    let mut blueprints = crate::blueprint_registry::BlueprintRegistry::default();
    // Independent of `current_session`: a reattach or reset must not carry
    // this flag in from a dead connection, or drop it while this one is
    // still subscribed.
    let mut mod_verification_subscribed = false;

    // `incoming_stream.next()` returns `None` on a clean disconnect and
    // `Some(Err(_))` on a protocol error (e.g. the client vanishing mid-frame
    // without a Close handshake); handlers run serially, each awaited before the
    // next frame is read. So the loop always terminates via one of the arms below.
    let idle_deadline = tokio::time::Instant::now() + WS_IDLE_TIMEOUT;
    let mut idle_deadline = idle_deadline;
    loop {
        // Polling the generation makes policy changes revoke already-open WS
        // sessions within one second, even when the browser is idle. The
        // connection is also re-evaluated immediately before every dispatch.
        if crate::network_policy::policy_generation(&app.network_policy) != policy_generation {
            tracing::info!(%client_id, "websocket invalidated by network policy change");
            break;
        }
        let remaining = idle_deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            tracing::info!(%client_id, "websocket idle timeout");
            break;
        }
        tokio::select! {
            _ = tokio::time::sleep(POLICY_POLL_INTERVAL) => continue,
            incoming = tokio::time::timeout(remaining, incoming_stream.next()) => match incoming {
            Ok(Some(Ok(Message::Text(text)))) => {
                idle_deadline = tokio::time::Instant::now() + WS_IDLE_TIMEOUT;
                if crate::network_policy::policy_generation(&app.network_policy) != policy_generation {
                    tracing::info!(%client_id, "websocket invalidated before dispatch");
                    break;
                }
                let acl = if forwarded {
                    crate::network_policy::acl_for_forwarded(&app.network_policy, peer)
                } else {
                    crate::network_policy::acl_for(&app.network_policy, peer)
                };
                if !acl.can_connect {
                    tracing::info!(%client_id, %peer, "websocket peer is no longer admitted");
                    break;
                }
                if acl.auth_required
                    && !session_token.as_deref().is_some_and(|token| {
                        app.network_policy
                            .as_ref()
                            .is_some_and(|policy| policy.has_valid_session(token))
                    })
                {
                    tracing::info!(%client_id, %peer, "websocket session expired or was revoked");
                    break;
                }
                process_text_frame(
                    text.as_str(),
                    &mut current_session,
                    &mut current_session_id,
                    &app,
                    &emitter,
                    &mut blueprints,
                    &mut mod_verification_subscribed,
                    is_loopback,
                    acl.can_write,
                )
                .await;
            }
            Ok(Some(Ok(Message::Close(_)))) => break,
            // Ping/pong handled by axum; binary frames are not part of the protocol.
            Ok(Some(Ok(_))) => {
                idle_deadline = tokio::time::Instant::now() + WS_IDLE_TIMEOUT;
            }
            Ok(Some(Err(protocol_error))) => {
                tracing::warn!(%client_id, %protocol_error, "websocket protocol error; closing connection");
                break;
            }
            Ok(None) => break,
            Err(_) => {
                tracing::info!(%client_id, "websocket idle timeout");
                break;
            }
            }
        }
    }

    drop(emitter); // closes the channel → writer task exits
    let _ = writer_task.await;
    tracing::warn!(%client_id, "client disconnected");
}

#[allow(clippy::too_many_arguments)]
async fn process_text_frame(
    text: &str,
    current_session: &mut Arc<tokio::sync::Mutex<Session>>,
    current_session_id: &mut Option<Uuid>,
    app: &Arc<AppState>,
    emitter: &Emitter,
    blueprints: &mut crate::blueprint_registry::BlueprintRegistry,
    mod_verification_subscribed: &mut bool,
    is_loopback: bool,
    write_allowed: bool,
) {
    // A JSON decode failure sends an `error` message whose `data` is a plain
    // STRING, not the usual {message, trace} object.
    let raw_value: serde_json::Value = match serde_json::from_str(text) {
        Ok(value) => value,
        Err(parse_error) => {
            tracing::error!(%parse_error, "invalid JSON received");
            emitter.emit(
                MessageType::Error,
                &format!("Invalid JSON received:\n{parse_error}"),
            );
            return;
        }
    };

    // A malformed envelope (valid JSON, missing/odd "type") instead sends the
    // OBJECT shape: {"message": ..., "trace": ...}.
    let envelope: Envelope = match serde_json::from_value(raw_value) {
        Ok(envelope) => envelope,
        Err(shape_error) => {
            tracing::error!(%shape_error, "message missing envelope fields");
            emitter.emit_error(&shape_error.to_string(), &format!("{shape_error:?}"));
            return;
        }
    };

    tracing::debug!(message_type = %envelope.message_type, "processing message");

    // reattach_session / eject_session must NOT run under the connection's own
    // per-session guard: they lock a DIFFERENT arc (the target), and holding two
    // per-session guards on one task lets two mutually-reattaching connections
    // deadlock. They get a scratch session and lock at most the single arc they
    // need via `attachment.arc`.
    let holds_own_session_lock = !matches!(
        MessageType::from_wire(&envelope.message_type),
        Some(MessageType::ReattachSession | MessageType::EjectSession)
    );

    if holds_own_session_lock {
        // Lock a CLONE of the connection's current arc, not the slot itself, so
        // the slot stays mutably free for a reattach swap. The guard is held
        // across the handler's `.await`s (a `tokio::Mutex`), so the map lock
        // never is.
        let session_arc = Arc::clone(current_session);
        let mut session_guard = session_arc.lock().await;
        dispatch(
            envelope,
            HandlerCtx {
                session: &mut session_guard,
                app,
                emitter,
                blueprints,
                is_loopback,
                write_allowed,
                mod_verification_subscribed: Some(mod_verification_subscribed),
                attachment: Some(SessionAttachment {
                    current_id: current_session_id,
                    arc: current_session,
                }),
            },
        )
        .await;
    } else {
        let mut scratch_session = Session::new();
        dispatch(
            envelope,
            HandlerCtx {
                session: &mut scratch_session,
                app,
                emitter,
                blueprints,
                is_loopback,
                write_allowed,
                mod_verification_subscribed: Some(mod_verification_subscribed),
                attachment: Some(SessionAttachment {
                    current_id: current_session_id,
                    arc: current_session,
                }),
            },
        )
        .await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn max_ws_message_and_frame_bytes_are_bounded() {
        assert_eq!(MAX_WS_MESSAGE_BYTES, 64 * 1024 * 1024);
        assert_eq!(MAX_WS_FRAME_BYTES, MAX_WS_MESSAGE_BYTES);
    }

    #[test]
    fn an_ipv4_mapped_loopback_peer_is_recognized_as_loopback() {
        let peer: SocketAddr = "[::ffff:127.0.0.1]:12345".parse().unwrap();
        assert!(is_loopback_peer(peer));
    }

    #[test]
    fn a_plain_loopback_peer_is_recognized_as_loopback() {
        let peer: SocketAddr = "127.0.0.1:12345".parse().unwrap();
        assert!(is_loopback_peer(peer));
        let peer: SocketAddr = "[::1]:12345".parse().unwrap();
        assert!(is_loopback_peer(peer));
    }

    fn upgrade_headers(origin: Option<&str>, host: Option<&str>) -> HeaderMap {
        let mut headers = HeaderMap::new();
        if let Some(origin) = origin {
            headers.insert(axum::http::header::ORIGIN, origin.parse().unwrap());
        }
        if let Some(host) = host {
            headers.insert(axum::http::header::HOST, host.parse().unwrap());
        }
        headers
    }

    #[test]
    fn a_loopback_origin_is_accepted_against_any_host_and_port() {
        for origin in [
            "http://localhost:5173",
            "http://127.0.0.1:5173",
            "https://[::1]:5173",
        ] {
            for host in [
                Some("localhost:5174"),
                Some("127.0.0.1:5174"),
                Some("palstudio.example"),
                None,
            ] {
                assert!(
                    ws_origin_allowed(&upgrade_headers(Some(origin), host)),
                    "{origin} against {host:?}"
                );
            }
        }
    }

    #[test]
    fn a_same_authority_origin_is_accepted() {
        let headers = upgrade_headers(Some("https://ps.example:8443"), Some("ps.example:8443"));
        assert!(ws_origin_allowed(&headers));
        // An omitted port is the scheme default and does not fail the match.
        let headers = upgrade_headers(Some("https://ps.example"), Some("ps.example:443"));
        assert!(ws_origin_allowed(&headers));
    }

    #[test]
    fn a_cross_site_origin_is_refused() {
        let headers = upgrade_headers(Some("https://evil.example"), Some("127.0.0.1:5174"));
        assert!(!ws_origin_allowed(&headers));
        let headers = upgrade_headers(Some("https://evil.example"), None);
        assert!(!ws_origin_allowed(&headers));
        // Same host, different explicit port, not loopback: a different origin.
        let headers = upgrade_headers(Some("http://ps.example:8080"), Some("ps.example:5174"));
        assert!(!ws_origin_allowed(&headers));
        let headers = upgrade_headers(Some("null"), Some("127.0.0.1:5174"));
        assert!(!ws_origin_allowed(&headers));
        let headers = upgrade_headers(Some("http://localhost.evil.example"), Some("127.0.0.1:5174"));
        assert!(!ws_origin_allowed(&headers));
    }

    #[test]
    fn an_upgrade_without_an_origin_is_accepted() {
        assert!(ws_origin_allowed(&upgrade_headers(None, Some("127.0.0.1:5174"))));
    }

    #[test]
    fn a_remote_peer_is_not_loopback() {
        let peer: SocketAddr = "203.0.113.5:12345".parse().unwrap();
        assert!(!is_loopback_peer(peer));
    }
}
