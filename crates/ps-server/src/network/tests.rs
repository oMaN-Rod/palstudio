use super::*;

fn config_with_pin(scope: AuthScope) -> NetworkConfig {
    let mut config = NetworkConfig {
        listen: ListenMode::Lan,
        ..NetworkConfig::default()
    };
    config.auth.scope = scope;
    config.auth.pin = Some(ps_network::PinHash::generate("12345"));
    config
}

fn ip(s: &str) -> IpAddr {
    s.parse().unwrap()
}

#[test]
fn redacted_config_never_contains_the_pin_hash() {
    let raw = config_with_pin(AuthScope::NetworkOnly).to_json();
    let redacted =
        serde_json::to_string(&redact(&config_with_pin(AuthScope::NetworkOnly), false))
            .unwrap();
    let hash = raw
        .split("\"hash\":\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    assert!(!redacted.contains(hash));
    assert!(redacted.contains("\"pin_set\":true"));
}

#[test]
fn validate_rejects_bad_cidrs_ports_and_short_pins() {
    let update = NetworkConfigUpdate {
        listen: ListenMode::Wan,
        port: 0,
        allow: ps_network::AllowRules {
            connect: vec!["192.168.o.0/24".into()],
            write: vec!["10.0.0.999".into()],
            ..Default::default()
        },
        auth: AuthUpdate {
            scope: AuthScope::NetworkOnly,
            new_pin: Some("12".into()),
            session_ttl_secs: 60,
        },
        upnp_enabled: true,
        funnel_enabled: false,
        https_enabled: false,
        asset_transport: AssetTransport::Https,
    };
    let errors = validate(&update);
    assert!(errors.iter().any(|e| e.contains("port")));
    assert!(errors.iter().any(|e| e.contains("192.168.o.0/24")));
    assert!(errors.iter().any(|e| e.contains("10.0.0.999")));
    assert!(errors.iter().any(|e| e.contains("new_pin")));
}

#[test]
fn validate_accepts_a_sane_update() {
    let update = NetworkConfigUpdate {
        listen: ListenMode::Tailscale,
        port: 9000,
        allow: ps_network::AllowRules::default(),
        auth: AuthUpdate {
            scope: AuthScope::NetworkOnly,
            new_pin: None,
            session_ttl_secs: 60,
        },
        upnp_enabled: false,
        funnel_enabled: false,
        https_enabled: true,
        asset_transport: AssetTransport::HttpsHttp,
    };
    assert!(validate(&update).is_empty());

    // Native HTTPS and Funnel cannot both be on: Funnel forwards to the
    // port over plain HTTP and would break against a TLS listener.
    let mut conflict = update.clone();
    conflict.funnel_enabled = true;
    let errors = validate(&conflict);
    assert!(errors.iter().any(|e| e.contains("mutually exclusive")));
}

#[tokio::test]
async fn runtime_seeds_saves_and_reloads_config() {
    let dir = tempfile::tempdir().unwrap();
    let pool = ps_db::open(&dir.path().join("net.db")).await.unwrap();
    let driver = Arc::new(ps_db::SqlxSqliteDriver::new(pool));

    let runtime = NetworkRuntime::load(&*driver).await.unwrap();
    assert_eq!(runtime.config().listen, ListenMode::Localhost);

    let mut config = runtime.config();
    config.listen = ListenMode::Tailscale;
    config.port = 9001;
    runtime.set_config(config);
    runtime.save(&*driver).await.unwrap();

    let reloaded = NetworkRuntime::load(&*driver).await.unwrap();
    assert_eq!(reloaded.config().listen, ListenMode::Tailscale);
    assert_eq!(reloaded.effective_port(), 9001);
}

#[test]
fn gate_verdicts_come_from_the_policy() {
    // Spot-check the runtime↔policy wiring through the trait object the
    // WS layer consumes.
    let runtime = NetworkRuntime::new(config_with_pin(AuthScope::NetworkOnly));
    let policy: Arc<dyn NetworkPolicy> = Arc::new(runtime);
    let lan_peer = policy.acl_for(ip("192.168.1.30"));
    assert!(lan_peer.can_connect && lan_peer.auth_required);
    let local = policy.acl_for(ip("127.0.0.1"));
    assert!(local.can_connect && local.can_write && !local.auth_required);
    let public = policy.acl_for(ip("8.8.8.8"));
    assert!(!public.can_connect);
}

#[test]
fn session_cookie_round_trip() {
    let runtime = NetworkRuntime::new(config_with_pin(AuthScope::NetworkOnly));
    let token = runtime.sessions.issue(Duration::from_secs(60));
    let mut headers = axum::http::HeaderMap::new();
    headers.insert(
        header::COOKIE,
        HeaderValue::from_str(&format!("{SESSION_COOKIE}={token}")).unwrap(),
    );
    assert!(runtime.session_valid(&headers));
    runtime.sessions.revoke(&token);
    assert!(!runtime.session_valid(&headers));
}

#[test]
fn restart_flag_round_trip() {
    let runtime = NetworkRuntime::new(NetworkConfig::default());
    let flag = runtime.restart_flag();
    assert!(!flag.load(Ordering::SeqCst));
    runtime.request_restart();
    assert!(flag.load(Ordering::SeqCst));
}

#[test]
fn edits_lock_applies_only_to_locked_websuite_runs() {
    // Hosted and webapp tiers never lock, whatever the edit flag says.
    let hosted = NetworkRuntime::with_tier_and_edits(
        NetworkConfig::default(),
        NetworkTier::Hosted,
        false,
    );
    assert!(!hosted.edits_locked());
    // Websuite: locked without the flag, open with it.
    let locked = NetworkRuntime::with_tier_and_edits(
        NetworkConfig {
            listen: ListenMode::Localhost,
            ..NetworkConfig::default()
        },
        NetworkTier::WebSuite,
        false,
    );
    assert!(locked.edits_locked());
    assert_eq!(
        locked.effective_config().listen,
        ListenMode::Wan,
        "a locked websuite run is public regardless of the stored mode"
    );
    let open = NetworkRuntime::with_tier_and_edits(
        NetworkConfig {
            listen: ListenMode::Localhost,
            ..NetworkConfig::default()
        },
        NetworkTier::WebSuite,
        true,
    );
    assert!(!open.edits_locked());
    assert_eq!(
        open.effective_config().listen,
        ListenMode::Localhost,
        "--allow-network applies the stored policy untouched"
    );
    // The stored config is never mutated by the clamp.
    assert_eq!(locked.config().listen, ListenMode::Localhost);
}

#[test]
fn security_warnings_flag_exposure_and_missing_pins() {
    // The shipped default (localhost, no PIN) is quiet.
    assert!(security_warnings(&NetworkConfig::default()).is_empty());

    // The Docker default posture: LAN exposure without a PIN, plus the
    // HTTPS-required-but-none-hosted posture note.
    let exposed = NetworkConfig {
        listen: ListenMode::Lan,
        ..NetworkConfig::default()
    };
    let warnings = security_warnings(&exposed);
    assert_eq!(warnings.len(), 2);
    assert!(warnings.iter().any(|w| w.contains("without a PIN")));
    assert!(warnings.iter().any(|w| w.contains("none is hosted")));

    // A PIN neutralizes the exposure warning; hosting HTTPS (or Funnel)
    // neutralizes the transport one.
    let mut protected = config_with_pin(AuthScope::NetworkOnly);
    protected.https_enabled = true;
    assert!(security_warnings(&protected).is_empty());
    let protected = config_with_pin(AuthScope::NetworkOnly);
    assert_eq!(security_warnings(&protected).len(), 1);

    // Auth-on-without-PIN is called out even on localhost.
    let mut broken = NetworkConfig::default();
    broken.auth.scope = AuthScope::NetworkOnly;
    let warnings = security_warnings(&broken);
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("no PIN is set"));
}

#[test]
fn relaxed_asset_transport_earns_a_security_warning() {
    let mut config = config_with_pin(AuthScope::NetworkOnly);
    config.asset_transport = AssetTransport::HttpsHttp;
    let warnings = security_warnings(&config);
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("cleartext HTTP"));

    // Loopback-only streaming is stricter, not riskier — the warning
    // says remote peers stop working, not that traffic is exposed.
    config.asset_transport = AssetTransport::Loopback;
    let warnings = security_warnings(&config);
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("limited to this machine"));
}

#[test]
fn funnel_with_strict_empty_lists_warns_that_visitors_are_refused() {
    let mut config = config_with_pin(AuthScope::Always);
    config.funnel_enabled = true;
    config.allow.mode = AllowMode::Strict;
    let warnings = security_warnings(&config);
    assert!(
        warnings.iter().any(|warning| warning.contains("Funnel")),
        "got {warnings:?}"
    );

    // Naming any allowed address (or leaving balanced/open) silences it.
    config.allow.connect = vec!["203.0.113.9".into()];
    assert!(!security_warnings(&config)
        .iter()
        .any(|w| w.contains("Funnel")));
}

#[test]
fn forwarding_headers_are_trusted_only_on_loopback_sockets_with_funnel() {
    let mut headers = HeaderMap::new();
    headers.insert("x-forwarded-for", HeaderValue::from_static("74.133.65.35"));
    let loopback = ip("127.0.0.1");
    let remote = ip("192.168.1.50");

    assert!(matches!(
        forwarded_client(true, loopback, &headers),
        ForwardedClient::At(client) if client == ip("74.133.65.35")
    ));
    // Funnel off (the dev-proxy posture): the header is noise.
    assert!(matches!(
        forwarded_client(false, loopback, &headers),
        ForwardedClient::None
    ));
    // Funnel on but the socket is not the local proxy: still noise.
    assert!(matches!(
        forwarded_client(true, remote, &headers),
        ForwardedClient::None
    ));
    // A trusted proxy path with a garbage header fails closed.
    let mut garbage = HeaderMap::new();
    garbage.insert("x-forwarded-for", HeaderValue::from_static("not-an-ip"));
    assert!(matches!(
        forwarded_client(true, loopback, &garbage),
        ForwardedClient::Unparsable
    ));
    // Leftmost entry wins when hops are chained.
    let mut chained = HeaderMap::new();
    chained.insert(
        "x-forwarded-for",
        HeaderValue::from_static("203.0.113.9, 10.0.0.1"),
    );
    assert!(matches!(
        forwarded_client(true, loopback, &chained),
        ForwardedClient::At(client) if client == ip("203.0.113.9")
    ));
}

#[test]
fn evaluate_inbound_tracks_config_changes_for_forwarded_peers() {
    let mut config = NetworkConfig {
        listen: ListenMode::Lan,
        ..NetworkConfig::default()
    };
    config.funnel_enabled = true;
    config.allow.mode = AllowMode::Strict;
    config.allow.connect = vec!["74.133.65.35".into()];
    let runtime = NetworkRuntime::new(config);

    let mut headers = HeaderMap::new();
    headers.insert("x-forwarded-for", HeaderValue::from_static("74.133.65.35"));
    let inbound = runtime.inbound(ip("127.0.0.1"), &headers);
    assert!(inbound.forwarded());
    assert!(runtime.evaluate_inbound(&inbound).can_connect);

    // Saving without the address flips the verdict for the NEXT request;
    // nothing restarts.
    let mut removed = runtime.config();
    removed.allow.connect = Vec::new();
    runtime.set_config(removed);
    let inbound = runtime.inbound(ip("127.0.0.1"), &headers);
    assert!(!runtime.evaluate_inbound(&inbound).can_connect);
}
