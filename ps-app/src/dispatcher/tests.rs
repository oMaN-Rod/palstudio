use super::*;
use crate::envelope::Envelope;
use crate::test_support::TestContext;

/// Restores the previous panic hook on drop, so a failing assertion here
/// cannot leak the silenced hook into sibling tests in the same process.
#[allow(clippy::type_complexity)]
struct PanicHookGuard(
    Option<Box<dyn Fn(&std::panic::PanicHookInfo<'_>) + Sync + Send + 'static>>,
);

impl Drop for PanicHookGuard {
    fn drop(&mut self) {
        if let Some(previous_hook) = self.0.take() {
            std::panic::set_hook(previous_hook);
        }
    }
}

fn envelope(message_type: &str, data: serde_json::Value) -> Envelope {
    Envelope {
        message_type: message_type.into(),
        data,
    }
}

#[tokio::test]
async fn unknown_type_sends_nothing() {
    let mut test = TestContext::new(|_| {}).await;
    dispatch(
        envelope("definitely_not_a_type", serde_json::Value::Null),
        HandlerCtx {
            session: &mut test.session,
            app: &test.app,
            emitter: &test.emitter,
            blueprints: &mut test.blueprints,
            is_loopback: false,
            write_allowed: true,
            mod_verification_subscribed: None,
            attachment: None,
        },
    )
    .await;
    test.assert_no_more_frames();
}

#[tokio::test]
async fn valid_but_unimplemented_type_sends_nothing() {
    let mut test = TestContext::new(|_| {}).await;
    dispatch(
        envelope("progress_message", serde_json::Value::Null),
        HandlerCtx {
            session: &mut test.session,
            app: &test.app,
            emitter: &test.emitter,
            blueprints: &mut test.blueprints,
            is_loopback: false,
            write_allowed: true,
            mod_verification_subscribed: None,
            attachment: None,
        },
    )
    .await;
    test.assert_no_more_frames();
}

#[tokio::test]
async fn bad_payload_becomes_error_message() {
    let mut test = TestContext::new(|_| {}).await;
    dispatch(
        envelope("update_settings", serde_json::json!(42)),
        HandlerCtx {
            session: &mut test.session,
            app: &test.app,
            emitter: &test.emitter,
            blueprints: &mut test.blueprints,
            is_loopback: false,
            write_allowed: true,
            mod_verification_subscribed: None,
            attachment: None,
        },
    )
    .await;
    let frame = test.next_frame_json();
    assert_eq!(frame["type"], "error");
    assert!(frame["data"]["message"]
        .as_str()
        .unwrap()
        .contains("invalid payload"));
    assert!(frame["data"]["trace"].is_string());
    test.assert_no_more_frames();
}

#[tokio::test]
async fn sync_app_state_routes_and_emits_settings() {
    let mut test = TestContext::new(|_| {}).await;
    dispatch(
        envelope("sync_app_state", serde_json::Value::Null),
        HandlerCtx {
            session: &mut test.session,
            app: &test.app,
            emitter: &test.emitter,
            blueprints: &mut test.blueprints,
            is_loopback: false,
            write_allowed: true,
            mod_verification_subscribed: None,
            attachment: None,
        },
    )
    .await;
    assert_eq!(test.next_frame_json()["type"], "get_settings");
    test.assert_no_more_frames();
}

#[tokio::test]
async fn get_settings_routes_to_handler() {
    let mut test = TestContext::new(|_| {}).await;
    dispatch(
        envelope("get_settings", serde_json::Value::Null),
        HandlerCtx {
            session: &mut test.session,
            app: &test.app,
            emitter: &test.emitter,
            blueprints: &mut test.blueprints,
            is_loopback: false,
            write_allowed: true,
            mod_verification_subscribed: None,
            attachment: None,
        },
    )
    .await;
    assert_eq!(test.next_frame_json()["type"], "get_settings");
}

#[tokio::test]
async fn write_gate_refuses_mutations_for_view_only_peers() {
    let mut test = TestContext::new(|_| {}).await;
    dispatch(
        envelope("update_settings", serde_json::json!({"language": "en"})),
        HandlerCtx {
            session: &mut test.session,
            app: &test.app,
            emitter: &test.emitter,
            blueprints: &mut test.blueprints,
            is_loopback: false,
            write_allowed: false,
            mod_verification_subscribed: None,
            attachment: None,
        },
    )
    .await;
    let frame = test.next_frame_json();
    assert_eq!(frame["type"], "error");
    assert!(
        frame["data"]["message"]
            .as_str()
            .unwrap()
            .contains("read-only access"),
        "expected the read-only refusal, got {frame:?}"
    );
    test.assert_no_more_frames();
}

#[tokio::test]
async fn write_gate_still_serves_reads_to_view_only_peers() {
    let mut test = TestContext::new(|_| {}).await;
    dispatch(
        envelope("get_settings", serde_json::Value::Null),
        HandlerCtx {
            session: &mut test.session,
            app: &test.app,
            emitter: &test.emitter,
            blueprints: &mut test.blueprints,
            is_loopback: false,
            write_allowed: false,
            mod_verification_subscribed: None,
            attachment: None,
        },
    )
    .await;
    assert_eq!(test.next_frame_json()["type"], "get_settings");
    test.assert_no_more_frames();
}

#[tokio::test]
async fn write_gate_fail_closes_on_unlisted_types() {
    // start_server is owned by the ext router; anything the read
    // whitelist does not list must require write permission.
    let mut test = TestContext::new(|_| {}).await;
    dispatch(
        envelope("start_server", serde_json::json!({"id": "x"})),
        HandlerCtx {
            session: &mut test.session,
            app: &test.app,
            emitter: &test.emitter,
            blueprints: &mut test.blueprints,
            is_loopback: false,
            write_allowed: false,
            mod_verification_subscribed: None,
            attachment: None,
        },
    )
    .await;
    let frame = test.next_frame_json();
    assert_eq!(frame["type"], "error");
    assert!(frame["data"]["message"]
        .as_str()
        .unwrap()
        .contains("read-only access"));
    test.assert_no_more_frames();
}

#[tokio::test]
async fn get_map_layer_routes_with_its_payload() {
    let mut test = TestContext::new(|json_dir| {
        std::fs::write(json_dir.join("towers.json"), r#"{"Tower1": {"x": 7}}"#).unwrap();
    })
    .await;
    dispatch(
        envelope("get_map_layer", serde_json::json!({"layers": ["towers"]})),
        HandlerCtx {
            session: &mut test.session,
            app: &test.app,
            emitter: &test.emitter,
            blueprints: &mut test.blueprints,
            is_loopback: false,
            write_allowed: true,
            mod_verification_subscribed: None,
            attachment: None,
        },
    )
    .await;
    let frame = test.next_frame_json();
    assert_eq!(frame["type"], "get_map_layer");
    assert_eq!(
        frame["data"]["layers"]["towers"],
        serde_json::json!({"Tower1": {"x": 7}})
    );
    test.assert_no_more_frames();
}

#[tokio::test]
async fn ext_router_receives_unmatched_native_types() {
    use std::sync::atomic::{AtomicBool, Ordering};

    struct RecordingExt(std::sync::Arc<AtomicBool>);

    #[async_trait::async_trait]
    impl ExtRouter for RecordingExt {
        async fn route(
            &self,
            message_type: MessageType,
            _data: serde_json::Value,
            _ctx: &mut HandlerCtx<'_>,
        ) -> Option<Result<(), HandlerError>> {
            assert_eq!(message_type, MessageType::ListServers);
            self.0.store(true, Ordering::SeqCst);
            Some(Ok(()))
        }
    }

    let hit = std::sync::Arc::new(AtomicBool::new(false));
    let mut test = TestContext::with_ext(
        |_| {},
        std::sync::Arc::new(RecordingExt(std::sync::Arc::clone(&hit))),
    )
    .await;
    dispatch(
        envelope("list_servers", serde_json::Value::Null),
        HandlerCtx {
            session: &mut test.session,
            app: &test.app,
            emitter: &test.emitter,
            blueprints: &mut test.blueprints,
            is_loopback: false,
            write_allowed: true,
            mod_verification_subscribed: None,
            attachment: None,
        },
    )
    .await;
    assert!(hit.load(Ordering::SeqCst), "ext router was not consulted");
    test.assert_no_more_frames();
}

#[tokio::test]
async fn catch_handler_panic_converts_panics_into_error_frames() {
    let _hook_guard = PanicHookGuard(Some(std::panic::take_hook()));
    std::panic::set_hook(Box::new(|_| {}));

    let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
    let emitter = Emitter::new(sender);

    let result = catch_handler_panic(async { panic!("boom") }, "get_settings", &emitter).await;
    assert!(
        result.is_ok(),
        "a caught panic must not propagate out of catch_handler_panic"
    );
    let frame = crate::test_support::next_frame_json_from(&mut receiver);
    assert_eq!(frame["type"], "error");
    assert!(
        frame["data"]["message"].as_str().unwrap().contains("boom"),
        "expected the panic's own text in the error frame, got {frame:?}"
    );

    let result =
        catch_handler_panic(async { panic!("boom-{}", 42) }, "get_settings", &emitter).await;
    assert!(result.is_ok());
    let frame = crate::test_support::next_frame_json_from(&mut receiver);
    assert_eq!(frame["type"], "error");
    assert!(
        frame["data"]["message"]
            .as_str()
            .unwrap()
            .contains("boom-42"),
        "expected the formatted panic text in the error frame, got {frame:?}"
    );

    let result = catch_handler_panic(
        async { std::panic::panic_any(42i32) },
        "get_settings",
        &emitter,
    )
    .await;
    assert!(result.is_ok());
    let frame = crate::test_support::next_frame_json_from(&mut receiver);
    assert_eq!(frame["type"], "error");
    assert_eq!(frame["data"]["message"], "handler panicked");

    assert!(
        receiver.try_recv().is_err(),
        "expected exactly three frames, no more"
    );
}
