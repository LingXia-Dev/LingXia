use super::{
    LxApp, LxAppCtx, ServiceMessage, begin_logic_context, lx_error_classes, lxapp_service_handler,
};
use crate::appservice::LxAppWorkers;
use crate::lxapp::{AppSessionClass, TestApp, register_synthetic_lxapp};
use rong::{JSResult, Rong, RongJS, Source};
use rong_http::NetworkAccessGuard;
use rong_rt::http::{HttpError, NetworkAccessGuard as RuntimeGuard, Uri};
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

fn app() -> (tempfile::TempDir, TestApp) {
    network_app(
        AppSessionClass::StandardApp,
        Some(&[
            "api.test",
            "127.0.0.1",
            "198.18.1",
            "1.example.com",
            "example.com",
        ]),
    )
}

fn network_app(class: AppSessionClass, grant: Option<&[&str]>) -> (tempfile::TempDir, TestApp) {
    let root = tempfile::tempdir().unwrap();
    let dir = |name: &str| root.path().join(name).display().to_string();
    let platform = lingxia_platform::Platform::new(dir("data"), dir("cache"), "en-US").unwrap();
    let id = format!("test.network.{}", uuid::Uuid::new_v4());
    register_synthetic_lxapp(&id);
    let (workers, _messages) = LxAppWorkers::manual_for_test(Duration::from_secs(1));
    let mut app =
        LxApp::new_with_session_class_for_test(id, Arc::new(platform), workers, class).unwrap();
    if class == AppSessionClass::ControlApp {
        app.approve_unrestricted_permissions_for_test();
    } else if let Some(hosts) = grant {
        app.grant_permissions_for_test(crate::provider::LxAppPermissions::network(
            hosts.iter().copied(),
        ));
    } else {
        app.start_guest_permissions_for_test();
    }
    let app = TestApp(Arc::new(app));
    app.bind_arc();
    (root, app)
}

async fn logic(
    app: Arc<LxApp>,
    dns: Option<Arc<DnsState>>,
    url: String,
    script: &'static str,
) -> String {
    let pool = Rong::<RongJS>::builder()
        .shared()
        .workers(1)
        .build()
        .unwrap();
    let worker = pool.worker(0).unwrap();
    let task = worker
        .spawn(async move |runtime, _| -> JSResult<String> {
            let mut current = None;
            app.logic_contexts.send_replace(1);
            let create = ServiceMessage::CreateAppSvc {
                context: begin_logic_context(&app),
                lxapp: app.clone(),
            };
            lxapp_service_handler(0, runtime.clone(), create, &mut current).await;
            let ctx = current.as_ref().expect("app service did not start");
            let guard =
                rong::network::runtime_guard().expect("CreateAppSvc must install the guard");
            rong::network::check_access("api.test")?;
            assert!(
                guard
                    .check_access(&"https://other.test/".parse().unwrap())
                    .is_err()
            );
            let dns = dns.map(|state| {
                rong_http::set_network_access_guard_scoped(Box::new(TestDns { guard, state }))
            });
            let classes = lx_error_classes(ctx, true)?;
            for name in ["Error", "TypeError"] {
                ctx.register_error_class(name, classes.get(name)?)?;
            }
            drop(classes);
            ctx.global().set("url", url)?;
            let result = ctx.eval_async(Source::from_bytes(script)).await;
            drop(dns);
            let (ack_tx, _ack_rx) = tokio::sync::oneshot::channel();
            let terminate = ServiceMessage::TerminateAppSvc {
                lxapp: app,
                worker_id: 0,
                ack_tx,
            };
            lxapp_service_handler(0, runtime, terminate, &mut current).await;
            result
        })
        .await
        .unwrap();
    let result = task.join_with_timeout(Duration::from_secs(5)).await;
    pool.shutdown().unwrap();
    result.unwrap()
}

#[derive(Default)]
struct DnsState {
    loopback: AtomicBool,
    refused_addresses: AtomicUsize,
    refused_urls: AtomicUsize,
}

// The two loopback hosts stand in for a public origin and its intranet redirect.
#[derive(Clone)]
struct TestDns {
    guard: Arc<dyn RuntimeGuard>,
    state: Arc<DnsState>,
}

impl NetworkAccessGuard for TestDns {
    fn check_access(&self, domain: &str) -> JSResult<()> {
        assert!(matches!(domain, "localhost" | "127.0.0.1"));
        Ok(())
    }

    fn runtime_guard(&self) -> Option<Arc<dyn RuntimeGuard>> {
        Some(Arc::new(self.clone()))
    }
}

impl RuntimeGuard for TestDns {
    fn check_access(&self, uri: &Uri) -> Result<(), HttpError> {
        let url = match uri.host() {
            Some("localhost") => "https://api.test/",
            Some("127.0.0.1") => "https://erp.corp.example.com/",
            host => panic!("unexpected host {host:?}"),
        };
        self.guard
            .check_access(&url.parse().unwrap())
            .inspect_err(|_| {
                self.state.refused_urls.fetch_add(1, Ordering::SeqCst);
            })
    }

    fn check_resolved_address(&self, host: &str, address: IpAddr) -> Result<(), HttpError> {
        assert!(address.is_loopback());
        let (name, initial) = match host {
            "localhost" => ("api.test", PUBLIC),
            "127.0.0.1" => (ERP, PRIVATE),
            _ => panic!("unexpected host {host}"),
        };
        let answer = if self.state.loopback.load(Ordering::SeqCst) {
            address
        } else {
            initial
        };
        self.guard
            .check_resolved_address(name, answer)
            .inspect_err(|_| {
                self.state.refused_addresses.fetch_add(1, Ordering::SeqCst);
            })
    }
}

const ERP: &str = "erp.corp.example.com";
const PRIVATE: IpAddr = IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1));
const PUBLIC: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 0, 1, 0));

const DENIALS: &str = r#"(async () => {
    const code = async (call) => {
        try { await call(); return 'allowed'; } catch (e) {
            return e instanceof TypeError ? [e.name, e.cause.name, e.cause.code].join(':') : e.name + ':' + e.code;
        }
    };
    const reconnect = { enabled: true, baseDelayMs: 1, maxRetries: 2 };
    return [await code(() => fetch(url)), await code(() => new Rong.SSE(url, { reconnect }).next())].join(' ');
})()"#;
const DENIED: &str = "TypeError:LxError:E_PERMISSION_DENIED LxError:E_PERMISSION_DENIED";

#[test]
fn numeric_hosts_are_refused_before_the_grant_on_every_path() {
    use crate::network_access::{check_url_classified, check_url_policy, guard, resolve_allowed};
    let (_root, app) = app();
    let guard = guard(app.clone());
    for host in ["198.18.1", "0x7f.1", "example.0Xff."] {
        let url = format!("https://{host}/");
        let message = check_url_policy(&app, &url).unwrap_err().message();
        assert!(message.contains("numeric last label"), "{message}");
        assert_eq!(
            guard
                .check_access(&url.parse().unwrap())
                .unwrap_err()
                .message(),
            message
        );
        assert_eq!(
            check_url_classified(&app, &url).unwrap_err().message(),
            message
        );
        assert_eq!(resolve_allowed(&app, &url).unwrap_err().message(), message);
    }
    for url in ["https://1.example.com/", "https://example.com./"] {
        check_url_policy(&app, url).unwrap();
        guard.check_access(&url.parse().unwrap()).unwrap();
    }
}

#[tokio::test]
async fn create_app_svc_enforces_the_apps_grant_without_a_test_guard() {
    let (_root, app) = app();
    let url = "https://other.test/".to_owned();
    assert_eq!(logic(app.clone(), None, url, DENIALS).await, DENIED);
}

#[tokio::test]
async fn fetch_and_sse_refuse_a_private_answer_for_a_granted_name() {
    let (_root, app) = app();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let url = format!(
        "https://localhost:{}/",
        listener.local_addr().unwrap().port()
    );
    let dns = Arc::new(DnsState::default());
    dns.loopback.store(true, Ordering::SeqCst);
    assert_eq!(
        logic(app.clone(), Some(dns.clone()), url, DENIALS).await,
        DENIED
    );
    assert_eq!(dns.refused_addresses.load(Ordering::SeqCst), 2);
}

async fn request(listener: &TcpListener) -> tokio::net::TcpStream {
    let (mut socket, _) = listener.accept().await.unwrap();
    let mut bytes = [0; 4096];
    let mut used = 0;
    while !bytes[..used].ends_with(b"\r\n\r\n") {
        let n = socket.read(&mut bytes[used..]).await.unwrap();
        assert_ne!(n, 0);
        used += n;
    }
    socket
}

const OK: &[u8] = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok";
const REDIRECT: &[u8] =
    b"HTTP/1.1 302 Found\r\nLocation: /next\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
const EVENT: &[u8] =
    b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\ndata: first\n\n";

#[tokio::test]
async fn fetch_accepts_a_public_answer_and_rechecks_after_redirect() {
    let (_root, app) = app();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let url = format!(
        "http://localhost:{}/",
        listener.local_addr().unwrap().port()
    );
    let dns = Arc::new(DnsState::default());
    let answer = dns.clone();
    let server = tokio::spawn(async move {
        request(&listener).await.write_all(OK).await.unwrap();
        let mut socket = request(&listener).await;
        answer.loopback.store(true, Ordering::SeqCst);
        socket.write_all(REDIRECT).await.unwrap();
    });
    let result = logic(
        app.clone(),
        Some(dns),
        url,
        r#"(async () => {
            const body = await (await fetch(url)).text();
            try { await fetch(url); return 'allowed'; } catch (e) { return body + ':' + e.cause.code; }
        })()"#,
    )
    .await;
    assert_eq!(result, "ok:E_PERMISSION_DENIED");
    server.await.unwrap();
}

#[tokio::test]
async fn private_network_grants_and_redirects() {
    use crate::network_access::{guard, public_only_guard};
    use AppSessionClass::{ControlApp, StandardApp};

    // App config is process-wide and immutable.
    if std::env::var_os("LX_TEST_PRIVATE_NETWORK").is_none() {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("private_network_grants_and_redirects")
            .env("LX_TEST_PRIVATE_NETWORK", "1")
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let config = lingxia_host_config::AppConfig::parse_and_validate(
        r#"{
            "productName": "Test",
            "productVersion": "1.0.0",
            "privateNetwork": {"hosts": ["erp.corp.example.com", "*.intra.example.com"]}
        }"#,
    )
    .unwrap();
    lingxia_host_config::set_app_config(config).unwrap();
    let (_root, home) = network_app(ControlApp, None);
    let control = guard(home.clone());
    for host in [ERP, "one.two.intra.example.com", "ERP.CORP.EXAMPLE.COM."] {
        control.check_resolved_address(host, PRIVATE).unwrap();
        assert!(
            public_only_guard()
                .check_resolved_address(host, PRIVATE)
                .is_err()
        );
    }
    for host in ["api.test", "intra.example.com", "otherintra.example.com"] {
        control.check_resolved_address(host, PUBLIC).unwrap();
        assert!(control.check_resolved_address(host, PRIVATE).is_err());
    }
    let uri = format!("https://{ERP}/").parse().unwrap();
    for grant in [
        &[ERP][..],
        &["*.corp.example.com"],
        &["*", ERP],
        &["*", "*.corp.example.com"],
    ] {
        let (_root, guest) = network_app(StandardApp, Some(grant));
        let guard = guard(guest.clone());
        guard.check_access(&uri).unwrap();
        guard.check_resolved_address(ERP, PRIVATE).unwrap();
        if grant.contains(&"*") {
            guard.check_resolved_address("api.test", PUBLIC).unwrap();
        }
        guard.check_access(&uri).unwrap();
        let error = guard
            .check_resolved_address(ERP, Ipv4Addr::LOCALHOST.into())
            .unwrap_err();
        assert!(error.message().contains("loopback or reserved"));
        assert!(!error.message().contains("127.0.0.1"));
        assert!(
            guard
                .check_resolved_address("one.intra.example.com", PRIVATE)
                .is_err()
        );
    }
    for grant in [Some(&["*"][..]), None] {
        let (_root, guest) = network_app(StandardApp, grant);
        let guard = guard(guest.clone());
        guard.check_access(&uri).unwrap();
        guard.check_resolved_address(ERP, PUBLIC).unwrap();
        let error = guard.check_resolved_address(ERP, PRIVATE).unwrap_err();
        assert!(error.message().contains("privateNetwork.hosts"));
        assert!(!error.message().contains("10.0.0.1"));
    }

    let stopped = crate::network_access::guard_for("test.network.stopped");
    stopped.check_resolved_address(ERP, PUBLIC).unwrap();
    let error = stopped.check_resolved_address(ERP, PRIVATE).unwrap_err();
    assert!(error.message().contains("lxapp is not running"));
    assert!(!error.message().contains("privateNetwork.hosts"));

    redirect_then_rebind().await;
}

async fn redirect_then_rebind() {
    let (_root, guest) = network_app(AppSessionClass::StandardApp, Some(&["api.test", ERP]));
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let url = format!("http://localhost:{port}/");
    let dns = Arc::new(DnsState::default());
    let answer = dns.clone();
    let server = tokio::spawn(async move {
        let response = format!(
            "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:{port}/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        request(&listener)
            .await
            .write_all(response.as_bytes())
            .await
            .unwrap();
        let mut socket = request(&listener).await;
        answer.loopback.store(true, Ordering::SeqCst);
        socket.write_all(OK).await.unwrap();
        listener
    });
    let result = logic(
        guest.clone(),
        Some(dns.clone()),
        url,
        r#"(async () => {
            const response = await fetch(url);
            const body = await response.text();
            try { await fetch(response.url); return 'allowed'; }
            catch (e) { return [body, response.redirected, e.cause.code].join(':'); }
        })()"#,
    )
    .await;
    assert_eq!(result, "ok:true:E_PERMISSION_DENIED");
    assert_eq!(dns.refused_addresses.load(Ordering::SeqCst), 1);
    assert_no_connection(server.await.unwrap());
}

fn assert_no_connection(listener: TcpListener) {
    let listener = listener.into_std().unwrap();
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
}

#[tokio::test]
async fn sse_rechecks_the_address_on_reconnect() {
    let dns = sse_reconnect(false).await;
    assert_eq!(dns.refused_addresses.load(Ordering::SeqCst), 2);
    assert_eq!(dns.refused_urls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn an_ended_session_stops_sse_at_the_reconnect_url() {
    let dns = sse_reconnect(true).await;
    assert_eq!(dns.refused_urls.load(Ordering::SeqCst), 1);
    assert_eq!(dns.refused_addresses.load(Ordering::SeqCst), 0);
}

async fn sse_reconnect(end_session: bool) -> Arc<DnsState> {
    let (_root, app) = app();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let url = format!(
        "http://localhost:{}/",
        listener.local_addr().unwrap().port()
    );
    let dns = Arc::new(DnsState::default());
    let answer = dns.clone();
    let streaming_app = app.clone();
    let server = tokio::spawn(async move {
        let mut socket = request(&listener).await;
        socket.write_all(EVENT).await.unwrap();
        if end_session {
            streaming_app.session.cancel();
        } else {
            answer.loopback.store(true, Ordering::SeqCst);
        }
        drop(socket);
        listener
    });
    let result = logic(
        app.clone(),
        Some(dns.clone()),
        url,
        r#"(async () => {
            const reconnect = { enabled: true, baseDelayMs: 1, maxRetries: 2 };
            const events = new Rong.SSE(url, { reconnect });
            const first = await events.next();
            try { await events.next(); return 'allowed'; }
            catch (e) { return [first.value.data, e.name, e.code].join(':'); }
        })()"#,
    )
    .await;
    assert_no_connection(server.await.unwrap());
    assert_eq!(result, "first:LxError:E_PERMISSION_DENIED");
    dns
}

#[tokio::test]
async fn a_private_literal_requires_a_dev_session() {
    let (_root, app) = app();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let address = listener.local_addr().unwrap();
    if crate::is_dev_session() {
        let url = format!("http://{address}/");
        crate::network_access::guard(app.clone())
            .check_resolved_address("api.test", address.ip())
            .unwrap_err();
        let server = tokio::spawn(async move {
            request(&listener).await.write_all(OK).await.unwrap();
        });
        assert_eq!(
            logic(app.clone(), None, url, "fetch(url).then(r => r.text())").await,
            "ok"
        );
        server.await.unwrap();
    } else {
        assert_eq!(
            logic(app.clone(), None, format!("https://{address}/"), DENIALS).await,
            DENIED
        );
        // The dev flag is process-wide. Keep it out of concurrent tests.
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("a_private_literal_requires_a_dev_session")
            .env("LINGXIA_DEV_WS_URL", "ws://127.0.0.1/")
            .status()
            .unwrap();
        assert!(status.success());
    }
}

#[test]
fn an_outstanding_guard_cannot_authorize_a_closed_session() {
    let (_root, app) = app();
    let context = LxAppCtx::new(app.clone());
    let guard = context.runtime_guard().unwrap();
    let uri = "https://api.test/".parse().unwrap();
    assert!(
        guard
            .check_access(&"https://other.test/".parse().unwrap())
            .is_err()
    );
    guard.check_access(&uri).unwrap();
    guard.check_resolved_address("api.test", PUBLIC).unwrap();
    guard
        .check_resolved_address("api.test", "198.18.0.1".parse().unwrap())
        .unwrap();
    app.session.cancel();
    assert!(context.check_access("api.test").is_err());
    assert!(guard.check_access(&uri).is_err());
    assert!(guard.check_resolved_address("api.test", PUBLIC).is_err());
    app.session.revive();
    assert!(context.runtime_guard().unwrap().check_access(&uri).is_err());
    assert!(guard.check_resolved_address("api.test", PUBLIC).is_err());
    LxAppCtx::new(app.clone())
        .runtime_guard()
        .unwrap()
        .check_access(&uri)
        .unwrap();
}
