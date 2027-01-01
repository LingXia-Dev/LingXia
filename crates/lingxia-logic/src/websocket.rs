//! `lx.network.webSocket`: `websocket.js` is the connection Logic holds, this is its transport.

use crate::i18n::{
    host_error_from_business_code_with_detail, js_error_from_business_code_with_detail,
    js_internal_error, js_invalid_parameter_error, js_timeout_error,
};
use futures::stream::{FuturesUnordered, SplitSink, SplitStream};
use futures::{SinkExt, StreamExt};
use lxapp::{
    LxApp,
    network_access::{self, UrlCheckError},
};
use rong::error::ErrorData;
use rong::{
    HostError, JSArrayBuffer, JSContext, JSFunc, JSObject, JSResult, JSValue, RongJSError, Source,
};
use std::{
    collections::{BTreeMap, VecDeque},
    future::Future,
    io,
    net::{IpAddr, SocketAddr},
    pin::Pin,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    task::{Context, Poll},
    time::Duration,
};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;
use tokio::sync::{Notify, OwnedSemaphorePermit, Semaphore, mpsc, oneshot, watch};
use tokio::time::Instant;
use tokio_tungstenite::tungstenite;
use tungstenite::{
    Message,
    client::IntoClientRequest,
    error::{CapacityError, ProtocolError},
    http::{HeaderName, HeaderValue},
    protocol::{CloseFrame, WebSocketConfig},
};

const API: &str = "network.webSocket";
/// The largest message, either way.
const MESSAGE: usize = 4 * 1024 * 1024;
/// The bytes that may wait, unread or unsent.
const BACKLOG: usize = 16 * 1024 * 1024;
/// What an empty message counts for, so a flood of them is bounded too.
const MESSAGE_FLOOR: usize = 64;
/// The most response body an error carries, as `lx.network.sse` keeps it.
const ERROR_BODY: usize = 64 * 1024;
const ERROR_BODY_WAIT: Duration = Duration::from_secs(2);
/// How long one address may try alone before the next one starts.
const HEAD_START: Duration = Duration::from_millis(300);
const STALL: Duration = Duration::from_secs(15);
const CLOSE: Duration = Duration::from_secs(5);
/// How long an aborted socket tries to tell the peer.
const PARTING: Duration = Duration::from_secs(1);
/// The cause when this side let go, which nobody needs to hear about.
const DROPPED: &str = "the connection was dropped";

fn invalid(detail: impl AsRef<str>) -> RongJSError {
    js_invalid_parameter_error(format!("{API} {}", detail.as_ref()))
}

fn cost(message: &Message) -> usize {
    message.len().max(MESSAGE_FLOOR)
}

type Request = tungstenite::handshake::client::Request;
type Response = tungstenite::handshake::client::Response;
type Socket = tokio_tungstenite::WebSocketStream<Lent>;

/// The URL is left out of every refusal: its query may carry a token.
fn request(url: &str, headers: &str, protocols: &str) -> JSResult<Request> {
    let url = url::Url::parse(url)
        .ok()
        .filter(|url| matches!(url.scheme(), "ws" | "wss"))
        .ok_or_else(|| invalid("url must be an absolute wss or ws URL"))?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err(invalid("url must not carry a user name or password"));
    }
    if url.fragment().is_some() {
        return Err(invalid("url must not have a fragment"));
    }
    let mut request = url
        .as_str()
        .into_client_request()
        .map_err(|_| invalid("url is not valid"))?;
    let agent = HeaderValue::from_str(&rong::get_user_agent())
        .map_err(|_| js_internal_error("the User-Agent is not a header value"))?;
    request.headers_mut().insert("user-agent", agent);
    let headers: Vec<(String, String)> = serde_json::from_str(headers)
        .map_err(|_| invalid("headers must be an object of strings"))?;
    for (key, value) in headers {
        let name = HeaderName::from_bytes(key.as_bytes())
            .map_err(|_| invalid(format!("header name '{key}' is not an HTTP token")))?;
        if matches!(
            name.as_str(),
            "host" | "upgrade" | "connection" | "content-length" | "transfer-encoding"
        ) || name.as_str().starts_with("sec-websocket-")
        {
            return Err(invalid(format!("header '{key}' belongs to the handshake")));
        }
        let value = HeaderValue::from_str(&value)
            .map_err(|_| invalid(format!("header '{key}' has a byte HTTP refuses")))?;
        request.headers_mut().insert(name, value);
    }
    let protocols: Vec<String> = serde_json::from_str(protocols)
        .map_err(|_| invalid("protocols must be an array of strings"))?;
    for (at, protocol) in protocols.iter().enumerate() {
        if !crate::sse::is_token(protocol) {
            return Err(invalid(format!(
                "protocol '{protocol}' is not an HTTP token"
            )));
        }
        if protocols[..at].contains(protocol) {
            return Err(invalid(format!("protocol '{protocol}' is listed twice")));
        }
    }
    if !protocols.is_empty() {
        let value = HeaderValue::from_str(&protocols.join(", "))
            .map_err(|_| invalid("protocols are not a header value"))?;
        request
            .headers_mut()
            .insert("sec-websocket-protocol", value);
    }
    Ok(request)
}

/// What the TCP connection has moved: a waiting write is alive while `written` changes, the
/// connection while `heard` does.
struct Traffic {
    since: Instant,
    written: AtomicU64,
    /// Microseconds from `since` to the last byte received.
    heard: AtomicU64,
}

impl Traffic {
    fn new() -> Self {
        Self {
            since: Instant::now(),
            written: AtomicU64::new(0),
            heard: AtomicU64::new(0),
        }
    }

    fn written(&self) -> u64 {
        self.written.load(Ordering::Relaxed)
    }

    fn heard(&self) -> Instant {
        self.since + Duration::from_micros(self.heard.load(Ordering::Relaxed))
    }
}

struct Metered {
    tcp: TcpStream,
    traffic: Arc<Traffic>,
}

impl AsyncRead for Metered {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let before = buf.filled().len();
        let polled = Pin::new(&mut self.tcp).poll_read(cx, buf);
        if buf.filled().len() > before {
            let at = self.traffic.since.elapsed().as_micros() as u64;
            self.traffic.heard.store(at, Ordering::Relaxed);
        }
        polled
    }
}

impl AsyncWrite for Metered {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let polled = Pin::new(&mut self.tcp).poll_write(cx, buf);
        if matches!(polled, Poll::Ready(Ok(n)) if n > 0) {
            self.traffic.written.fetch_add(1, Ordering::Relaxed);
        }
        polled
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.tcp).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.tcp).poll_shutdown(cx)
    }
}

trait Transport: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> Transport for T {}

/// The stream as the handshake borrows it. A refused handshake drops it with the response body
/// unread; `back` returns it.
struct Lent {
    stream: Option<Box<dyn Transport>>,
    back: Option<oneshot::Sender<Box<dyn Transport>>>,
}

impl Lent {
    fn stream(&mut self) -> Pin<&mut dyn Transport> {
        Pin::new(self.stream.as_mut().expect("held until drop").as_mut())
    }
}

impl Drop for Lent {
    fn drop(&mut self) {
        if let (Some(stream), Some(back)) = (self.stream.take(), self.back.take()) {
            let _ = back.send(stream);
        }
    }
}

impl AsyncRead for Lent {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        self.stream().poll_read(cx, buf)
    }
}

impl AsyncWrite for Lent {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        self.stream().poll_write(cx, buf)
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.stream().poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.stream().poll_shutdown(cx)
    }
}

fn tls_config() -> Arc<rustls::ClientConfig> {
    static CONFIG: OnceLock<Arc<rustls::ClientConfig>> = OnceLock::new();
    CONFIG
        .get_or_init(|| {
            install_tls_provider();
            let mut roots = rustls::RootCertStore::empty();
            roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
            Arc::new(
                rustls::ClientConfig::builder()
                    .with_root_certificates(roots)
                    .with_no_client_auth(),
            )
        })
        .clone()
}

/// Hosts can link both rustls providers, and rustls panics when it has to choose: use rong's.
fn install_tls_provider() {
    if rustls::crypto::CryptoProvider::get_default().is_some() {
        return;
    }
    #[cfg(any(
        target_os = "android",
        target_os = "ios",
        all(target_os = "linux", target_env = "ohos")
    ))]
    let provider = rustls::crypto::ring::default_provider();
    #[cfg(not(any(
        target_os = "android",
        target_os = "ios",
        all(target_os = "linux", target_env = "ohos")
    )))]
    let provider = rustls::crypto::aws_lc_rs::default_provider();
    let _ = provider.install_default();
}

/// Whose network policy applies.
enum Policy {
    Lxapp(Arc<LxApp>),
    #[cfg(test)]
    Open,
}

enum OpenError {
    Denied(String),
    Timeout(Duration),
    Status {
        status: u16,
        headers: BTreeMap<String, String>,
        body: String,
    },
    Failed(String),
}

impl OpenError {
    fn message(&self) -> String {
        match self {
            Self::Denied(why) => why.clone(),
            Self::Timeout(after) => format!(
                "the WebSocket handshake timed out after {} ms",
                after.as_millis()
            ),
            Self::Status { status, .. } => {
                format!("the server refused the WebSocket handshake with status {status}")
            }
            Self::Failed(why) => format!("the WebSocket connection failed: {why}"),
        }
    }

    fn into_js(self) -> RongJSError {
        let message = self.message();
        match self {
            Self::Denied(_) => js_error_from_business_code_with_detail(3000, message),
            Self::Timeout(_) => js_timeout_error(message),
            Self::Failed(_) => js_error_from_business_code_with_detail(5004, message),
            Self::Status {
                status,
                headers,
                body,
            } => {
                let data = BTreeMap::<String, ErrorData>::from([
                    ("status".into(), status.into()),
                    ("headers".into(), headers.into()),
                    ("body".into(), body.into()),
                ]);
                host_error_from_business_code_with_detail(5003, message)
                    .with_data(data)
                    .into()
            }
        }
    }
}

/// The addresses to dial: the ones the policy judged, so no second lookup can answer differently.
fn resolve(app: &LxApp, url: &str, host: &str) -> Result<Vec<IpAddr>, OpenError> {
    network_access::check_url_policy(app, url).map_err(|e| OpenError::Denied(e.message()))?;
    // RFC 6761: `.invalid` never resolves, whatever a resolver answers for it.
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    if host == "invalid" || host.ends_with(".invalid") {
        return Err(OpenError::Failed(format!(
            "failed to resolve domain '{host}'"
        )));
    }
    network_access::resolve_allowed(app, url).map_err(|error| match error {
        // Some resolvers answer `0.0.0.0` for a name that does not exist.
        UrlCheckError::Denied(_) if resolves_to_nothing(&host) => {
            OpenError::Failed(format!("failed to resolve domain '{host}'"))
        }
        UrlCheckError::Denied(why) => OpenError::Denied(why),
        UrlCheckError::InvalidUrl(why) | UrlCheckError::ResolveFailed(why) => {
            OpenError::Failed(why)
        }
    })
}

fn resolves_to_nothing(host: &str) -> bool {
    use std::net::ToSocketAddrs;
    (host, 0)
        .to_socket_addrs()
        .is_ok_and(|mut found| found.all(|address| address.ip().is_unspecified()))
}

/// The resolver's order, with the address families taking turns.
fn alternate(addresses: Vec<IpAddr>) -> Vec<IpAddr> {
    let first_is_v6 = addresses.first().is_some_and(IpAddr::is_ipv6);
    let (first, second): (Vec<_>, Vec<_>) = addresses
        .into_iter()
        .partition(|address| address.is_ipv6() == first_is_v6);
    let (mut first, mut second) = (first.into_iter(), second.into_iter());
    let mut turns = Vec::new();
    loop {
        let pair = [first.next(), second.next()];
        if pair == [None, None] {
            return turns;
        }
        turns.extend(pair.into_iter().flatten());
    }
}

/// The first address to answer. The next one starts when the last fails, or after `HEAD_START`.
async fn race<T, F>(
    addresses: Vec<IpAddr>,
    mut dial: impl FnMut(IpAddr) -> F,
) -> Result<T, io::Error>
where
    F: Future<Output = io::Result<T>>,
{
    let mut waiting = alternate(addresses).into_iter();
    let mut dialing = FuturesUnordered::new();
    let mut failure = None;
    loop {
        dialing.extend(waiting.next().map(&mut dial));
        tokio::select! {
            Some(answer) = dialing.next() => match answer {
                Ok(connected) => return Ok(connected),
                Err(error) => failure = Some(failure.unwrap_or(error)),
            },
            () = tokio::time::sleep(HEAD_START), if waiting.len() > 0 => {}
            else => return Err(failure.unwrap_or_else(|| io::ErrorKind::AddrNotAvailable.into())),
        }
    }
}

/// A response that is no upgrade, and the stream its body is still on.
struct Refusal {
    response: Response,
    stream: Option<Box<dyn Transport>>,
}

enum Handshake {
    Done(Socket, String),
    Refused(Refusal),
}

async fn connect(
    policy: Policy,
    request: Request,
    traffic: Arc<Traffic>,
) -> Result<Handshake, OpenError> {
    let uri = request.uri().clone();
    let tls = uri.scheme_str() == Some("wss");
    let port = uri.port_u16().unwrap_or(if tls { 443 } else { 80 });
    let host = uri.host().unwrap_or_default();
    let host = host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_owned();
    let addresses = match policy {
        Policy::Lxapp(app) => {
            let (url, host) = (uri.to_string(), host.clone());
            tokio::task::spawn_blocking(move || resolve(&app, &url, &host))
                .await
                .map_err(|error| OpenError::Failed(error.to_string()))??
        }
        #[cfg(test)]
        Policy::Open => vec![host.parse().expect("tests dial an address")],
    };
    let tcp = race(addresses, |ip| {
        TcpStream::connect(SocketAddr::new(ip, port))
    })
    .await
    .map_err(|error| OpenError::Failed(error.to_string()))?;
    let _ = tcp.set_nodelay(true);
    let tcp = Metered { tcp, traffic };
    let stream: Box<dyn Transport> = if tls {
        let name = rustls::pki_types::ServerName::try_from(host)
            .map_err(|error| OpenError::Failed(error.to_string()))?;
        let connector = tokio_rustls::TlsConnector::from(tls_config());
        Box::new(
            connector
                .connect(name, tcp)
                .await
                .map_err(|error| OpenError::Failed(error.to_string()))?,
        )
    } else {
        Box::new(tcp)
    };
    let (back, mut returned) = oneshot::channel();
    let lent = Lent {
        stream: Some(stream),
        back: Some(back),
    };
    let config = WebSocketConfig::default()
        .max_message_size(Some(MESSAGE))
        .max_frame_size(Some(MESSAGE));
    match tokio_tungstenite::client_async_with_config(request, lent, Some(config)).await {
        Ok((socket, response)) => {
            let protocol = response
                .headers()
                .get("sec-websocket-protocol")
                .and_then(|protocol| protocol.to_str().ok())
                .unwrap_or_default();
            Ok(Handshake::Done(socket, protocol.to_owned()))
        }
        Err(tungstenite::Error::Http(response)) => Ok(Handshake::Refused(Refusal {
            response: *response,
            stream: returned.try_recv().ok(),
        })),
        Err(error) => Err(OpenError::Failed(error.to_string())),
    }
}

/// The bytes of a chunked body received so far, and whether it is complete.
fn dechunk(mut raw: &[u8]) -> (Vec<u8>, bool) {
    let mut body = Vec::new();
    loop {
        let Some(end) = raw.windows(2).position(|pair| pair == b"\r\n") else {
            return (body, false);
        };
        let size = std::str::from_utf8(&raw[..end])
            .ok()
            .and_then(|line| line.split(';').next())
            .and_then(|size| usize::from_str_radix(size.trim(), 16).ok());
        raw = &raw[end + 2..];
        match size {
            None | Some(0) => return (body, true),
            Some(size) if raw.len() < size.saturating_add(2) => {
                body.extend_from_slice(&raw[..raw.len().min(size)]);
                return (body, false);
            }
            Some(size) => {
                body.extend_from_slice(&raw[..size]);
                raw = &raw[size + 2..];
            }
        }
    }
}

async fn read_refusal(refusal: Refusal, until: Instant) -> OpenError {
    let Refusal { response, stream } = refusal;
    let (parts, head) = response.into_parts();
    let status = parts.status.as_u16();
    let mut headers = BTreeMap::<String, String>::new();
    for (name, value) in &parts.headers {
        let value = String::from_utf8_lossy(value.as_bytes());
        headers
            .entry(name.as_str().to_owned())
            .and_modify(|held| {
                held.push_str(", ");
                held.push_str(&value);
            })
            .or_insert_with(|| value.into_owned());
    }
    let chunked = headers
        .get("transfer-encoding")
        .is_some_and(|coding| coding.to_ascii_lowercase().contains("chunked"));
    let length = headers
        .get("content-length")
        .and_then(|length| length.trim().parse::<usize>().ok());
    let mut raw = head.unwrap_or_default();
    if matches!(status, 100..=199 | 204 | 304) {
        raw.clear();
    } else if let Some(mut stream) = stream {
        // Chunk sizes take room of their own.
        while raw.len() < ERROR_BODY * 2
            && !(chunked && dechunk(&raw).1)
            && !(!chunked && length.is_some_and(|length| raw.len() >= length))
        {
            match tokio::time::timeout_at(until, stream.read_buf(&mut raw)).await {
                Ok(Ok(count)) if count > 0 => {}
                _ => break,
            }
        }
    }
    if chunked {
        raw = dechunk(&raw).0;
    } else if let Some(length) = length {
        raw.truncate(length);
    }
    let mut body = String::from_utf8_lossy(&raw).into_owned();
    if body.len() > ERROR_BODY {
        let mut end = ERROR_BODY;
        while !body.is_char_boundary(end) {
            end -= 1;
        }
        body.truncate(end);
    }
    OpenError::Status {
        status,
        headers,
        body,
    }
}

async fn open_socket(
    policy: Policy,
    request: Request,
    traffic: Arc<Traffic>,
    limit: Duration,
) -> Result<(Socket, String), OpenError> {
    let deadline = Instant::now() + limit;
    match tokio::time::timeout_at(deadline, connect(policy, request, traffic)).await {
        Err(_) => Err(OpenError::Timeout(limit)),
        Ok(Err(error)) => Err(error),
        Ok(Ok(Handshake::Done(socket, protocol))) => Ok((socket, protocol)),
        Ok(Ok(Handshake::Refused(refusal))) => {
            let until = deadline.min(Instant::now() + ERROR_BODY_WAIT);
            Err(read_refusal(refusal, until).await)
        }
    }
}

/// How the connection ended.
#[derive(Debug, PartialEq)]
struct End {
    code: u16,
    reason: String,
    clean: bool,
    /// Why it was lost; empty for a close frame.
    cause: String,
    /// It was lost to `idleTimeoutMs`.
    silent: bool,
}

impl End {
    fn lost(cause: impl Into<String>) -> Self {
        Self {
            code: 1006,
            reason: String::new(),
            clean: false,
            cause: cause.into(),
            silent: false,
        }
    }

    fn silent(idle: Duration) -> Self {
        Self {
            silent: true,
            ..Self::lost(format!(
                "nothing came from the server for {} ms",
                idle.as_millis()
            ))
        }
    }

    fn closed(frame: Option<CloseFrame>, clean: bool) -> Self {
        let (code, reason) = frame.map_or((1005, String::new()), |frame| {
            (frame.code.into(), frame.reason.to_string())
        });
        Self {
            code,
            reason,
            clean,
            cause: String::new(),
            silent: false,
        }
    }
}

/// What `messages` and `send` reject with after `End`.
fn lost_error(code: u16, reason: String, clean: bool, cause: String, silent: bool) -> RongJSError {
    if silent {
        return HostError::new(
            rong::error::E_TIMEOUT,
            format!("the WebSocket connection was lost: {cause}"),
        )
        .into();
    }
    if code == 1006 {
        return js_error_from_business_code_with_detail(
            5004,
            format!("the WebSocket connection was lost: {cause}"),
        );
    }
    let said = if reason.is_empty() {
        String::new()
    } else {
        format!(": {reason}")
    };
    let data = BTreeMap::<String, ErrorData>::from([
        ("code".into(), code.into()),
        ("reason".into(), reason.into()),
        ("wasClean".into(), clean.into()),
    ]);
    host_error_from_business_code_with_detail(
        5000,
        format!("the WebSocket connection was closed with code {code}{said}"),
    )
    .with_reason("connectionClosed")
    .with_data(data)
    .into()
}

#[derive(Default)]
struct Unread {
    messages: VecDeque<Message>,
    bytes: usize,
    /// Our side is closing: what still arrives is dropped, so nothing holds up the close.
    leaving: bool,
    ended: bool,
}

/// Received messages waiting for the one reader.
#[derive(Default)]
struct Inbox {
    unread: Mutex<Unread>,
    arrived: Notify,
    room: Notify,
}

impl Inbox {
    fn lock(&self) -> std::sync::MutexGuard<'_, Unread> {
        self.unread.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn push(&self, message: Message) {
        let mut unread = self.lock();
        if !unread.leaving {
            unread.bytes += cost(&message);
            unread.messages.push_back(message);
            self.arrived.notify_one();
        }
    }

    fn full(&self) -> bool {
        let unread = self.lock();
        !unread.leaving && unread.bytes >= BACKLOG
    }

    fn leave(&self) {
        self.lock().leaving = true;
        self.room.notify_one();
        self.arrived.notify_one();
    }

    fn end(&self) {
        self.lock().ended = true;
        self.arrived.notify_one();
    }

    fn discard(&self) {
        let mut unread = self.lock();
        unread.messages.clear();
        unread.bytes = 0;
        self.room.notify_one();
    }

    /// The next message, or `None` once none is left and none will come.
    async fn next(&self) -> Option<Message> {
        loop {
            {
                let mut unread = self.lock();
                if let Some(message) = unread.messages.pop_front() {
                    unread.bytes -= cost(&message);
                    self.room.notify_one();
                    return Some(message);
                }
                if unread.ended || unread.leaving {
                    return None;
                }
            }
            self.arrived.notified().await;
        }
    }
}

struct Write {
    message: Message,
    /// Its share of `BACKLOG`; a close takes none.
    room: Option<OwnedSemaphorePermit>,
    sent: oneshot::Sender<()>,
}

#[derive(Clone, Copy)]
struct Limits {
    /// A waiting write fails once the peer takes nothing for this long, whatever it sends.
    stall: Duration,
    idle: Duration,
}

/// The close frame for a stream we cannot read on, if the peer may still hear it.
fn objection(error: &tungstenite::Error) -> Option<CloseFrame> {
    use tungstenite::Error;
    let (code, reason) = match error {
        Error::Capacity(CapacityError::MessageTooLong { .. }) => (1009, "message over 4 MiB"),
        Error::Utf8(_) => (1007, "text is not UTF-8"),
        Error::Protocol(
            ProtocolError::ResetWithoutClosingHandshake | ProtocolError::SendAfterClosing,
        ) => return None,
        Error::Protocol(_) => (1002, "protocol error"),
        _ => return None,
    };
    Some(CloseFrame {
        code: u16::into(code),
        reason: reason.into(),
    })
}

/// Reads on for a while, so that closing on unread bytes does not reset the connection before
/// the peer has our close frame.
async fn linger(mut socket: Socket) {
    let mut scrap = vec![0; 16 * 1024];
    let _ = tokio::time::timeout(CLOSE, async {
        while matches!(socket.get_mut().read(&mut scrap).await, Ok(count) if count > 0) {}
    })
    .await;
}

/// Tells the peer we are leaving, as a browser does for a page that closes. Nobody waits for it.
async fn part(mut sink: SplitSink<Socket, Message>, stream: SplitStream<Socket>, closing: bool) {
    let leave = async {
        if !closing {
            sink.feed(Message::Close(Some(CloseFrame {
                code: 1001.into(),
                reason: "".into(),
            })))
            .await?;
        }
        sink.flush().await
    };
    if let Ok(Ok(())) = tokio::time::timeout(PARTING, leave).await
        && let Ok(socket) = sink.reunite(stream)
    {
        linger(socket).await;
    }
}

// Each side goes on while the other waits: writes while the unread messages are at their limit,
// reads while the peer is slow to take a message.
async fn pump(
    socket: Socket,
    traffic: &Traffic,
    limits: Limits,
    mut writes: mpsc::UnboundedReceiver<Write>,
    inbox: &Inbox,
    gone: impl Future<Output = ()>,
) -> End {
    tokio::pin!(gone);
    let Limits { stall, idle } = limits;
    let half = idle / 2;
    let (mut sink, mut stream) = socket.split();
    let (mut closing, mut flushing, mut paused) = (false, false, false);
    let mut waiter: Option<(Option<OwnedSemaphorePermit>, oneshot::Sender<()>)> = None;
    let mut seen = None;
    let mut pinged: Option<Instant> = None;
    // Silence counts from here: while we do not read, the server's bytes go unheard.
    let mut listening = Instant::now();
    let write_check = tokio::time::sleep(Duration::ZERO);
    let quiet_check = tokio::time::sleep(half);
    tokio::pin!(write_check, quiet_check);
    loop {
        if flushing && seen.is_none() {
            seen = Some(traffic.written());
            write_check.as_mut().reset(Instant::now() + stall);
        }
        let full = !closing && inbox.full();
        if paused && !full {
            listening = Instant::now();
            pinged = None;
            quiet_check.as_mut().reset(listening + half);
        }
        paused = full;
        let broken = tokio::select! {
            () = &mut gone => {
                // A close already queued is the one the server gets.
                tokio::spawn(part(sink, stream, closing));
                return End::lost(DROPPED);
            }
            () = &mut write_check, if flushing || closing => {
                if !flushing {
                    return End::lost("the server did not answer the close");
                }
                if seen == Some(traffic.written()) {
                    return End::lost("the server stopped taking data");
                }
                seen = None;
                None
            }
            // A ping waits its turn behind a message; that message has its own time limit.
            () = &mut quiet_check, if !full && !closing && (!flushing || pinged.is_some()) => {
                let now = Instant::now();
                let last = traffic.heard().max(listening);
                pinged = pinged.filter(|at| *at >= last);
                let mut broken = None;
                let next = match pinged {
                    Some(at) => {
                        let lost_at = (last + idle).max(at + half);
                        if now >= lost_at {
                            return End::silent(idle);
                        }
                        lost_at
                    }
                    None if now >= last + half => {
                        broken = sink.feed(Message::Ping(Default::default())).await.err();
                        flushing = true;
                        pinged = Some(now);
                        (last + idle).max(now + half)
                    }
                    None => last + half,
                };
                quiet_check.as_mut().reset(next);
                broken
            }
            write = writes.recv(), if !flushing && !closing => {
                let Some(Write { message, room, sent }) = write else {
                    return End::lost(DROPPED);
                };
                closing = message.is_close();
                // Only queues it; the flush below sends it.
                let broken = sink.feed(message).await.err();
                waiter = Some((room, sent));
                flushing = true;
                broken
            }
            flushed = sink.flush(), if flushing => match flushed {
                Ok(()) => {
                    flushing = false;
                    seen = None;
                    if let Some((room, sent)) = waiter.take() {
                        drop(room);
                        let _ = sent.send(());
                    }
                    if closing {
                        write_check.as_mut().reset(Instant::now() + CLOSE);
                    }
                    None
                }
                Err(error) => Some(error),
            },
            () = inbox.room.notified(), if full => None,
            frame = stream.next(), if !full => match frame {
                None => return End::lost("the server ended the connection"),
                Some(Err(error)) => {
                    let Some(frame) = objection(&error).filter(|_| !closing) else {
                        return End::lost(error.to_string());
                    };
                    let told = sink.send(Message::Close(Some(frame.clone())));
                    let _ = tokio::time::timeout(CLOSE.min(stall), told).await;
                    if let Ok(socket) = sink.reunite(stream) {
                        tokio::spawn(linger(socket));
                    }
                    return End::closed(Some(frame), false);
                }
                Some(Ok(Message::Close(frame))) => {
                    let replied = async {
                        match sink.flush().await {
                            // A frame still waiting in the sink is refused; the next flush sends
                            // the reply.
                            Err(tungstenite::Error::Protocol(_)) => sink.flush().await.is_ok(),
                            flushed => flushed.is_ok(),
                        }
                    };
                    let clean = (closing && !flushing)
                        || tokio::time::timeout(CLOSE.min(stall), replied)
                            .await
                            .unwrap_or(false);
                    return End::closed(frame, clean);
                }
                // The pong is queued; after our own close none is due.
                Some(Ok(Message::Ping(_))) => {
                    flushing |= !closing;
                    None
                }
                Some(Ok(message @ (Message::Text(_) | Message::Binary(_)))) => {
                    if !closing {
                        inbox.push(message);
                    }
                    None
                }
                Some(Ok(_)) => None,
            }
        };
        if let Some(error) = broken {
            // A server that closes while we write leaves its close frame to be read.
            let last_words = async {
                while !inbox.full() {
                    match stream.next().await {
                        Some(Ok(Message::Close(frame))) => return Some(frame),
                        Some(Ok(message @ (Message::Text(_) | Message::Binary(_)))) => {
                            inbox.push(message);
                        }
                        Some(Ok(_)) => {}
                        _ => return None,
                    }
                }
                None
            };
            return match tokio::time::timeout(Duration::from_secs(1), last_words).await {
                Ok(Some(frame)) => End::closed(frame, false),
                _ => End::lost(error.to_string()),
            };
        }
    }
}

/// Runs the handshake and then the connection; the object is the transport `websocket.js` drives.
fn attach(
    ctx: &JSContext,
    policy: Policy,
    request: Request,
    start_timeout: Duration,
    limits: Limits,
) -> JSResult<JSObject> {
    let host = request.uri().host().unwrap_or_default().to_owned();
    let (ready, opened) = oneshot::channel();
    let (tx, writes) = mpsc::unbounded_channel::<Write>();
    let (cancel, mut cancelled) = watch::channel(());
    let (finish, finished) = oneshot::channel();
    let inbox = Arc::new(Inbox::default());
    let app = match &policy {
        Policy::Lxapp(app) => Some(app.clone()),
        #[cfg(test)]
        Policy::Open => None,
    };
    let pumped = inbox.clone();
    std::mem::drop(rong::RongExecutor::global().spawn(async move {
        // Aborted, or the JS side is gone.
        let mut dropped = cancelled.clone();
        let run = async {
            let traffic = Arc::new(Traffic::new());
            let opening = tokio::select! {
                _ = dropped.changed() => return End::lost(DROPPED),
                opening = open_socket(policy, request, traffic.clone(), start_timeout) => opening,
            };
            match opening {
                Ok((socket, protocol)) => {
                    if ready.send(Ok(protocol)).is_err() {
                        return End::lost(DROPPED);
                    }
                    let gone = async move {
                        let _ = cancelled.changed().await;
                    };
                    let end = pump(socket, &traffic, limits, writes, &pumped, gone).await;
                    if !end.cause.is_empty() && end.cause != DROPPED {
                        log::warn!("lx.network.webSocket to {host} was lost: {}", end.cause);
                    }
                    end
                }
                Err(error) => {
                    let cause = error.message();
                    log::warn!("lx.network.webSocket to {host} did not open: {cause}");
                    let _ = ready.send(Err(error));
                    End::lost(cause)
                }
            }
        };
        let end = match &app {
            Some(app) => network_access::while_alive(app, run)
                .await
                .unwrap_or_else(|| End::lost("the lxapp closed")),
            None => run.await,
        };
        pumped.end();
        let _ = finish.send(end);
    }));

    let socket = JSObject::new(ctx);
    socket.set(
        "ready",
        rong::Promise::from_future(ctx, None, async move {
            match opened.await {
                Ok(Ok(protocol)) => Ok(protocol),
                Ok(Err(error)) => Err(error.into_js()),
                Err(_) => Err(OpenError::Failed("the connection was dropped".into()).into_js()),
            }
        })?,
    )?;
    let context = ctx.clone();
    socket.set(
        "closed",
        rong::Promise::from_future(ctx, None, async move {
            let end = finished.await.unwrap_or_else(|_| End::lost(DROPPED));
            let info = JSObject::new(&context);
            info.set("code", u32::from(end.code))?;
            info.set("reason", end.reason)?;
            info.set("wasClean", end.clean)?;
            let ended = JSObject::new(&context);
            ended.set("info", info)?;
            ended.set("cause", end.cause)?;
            ended.set("silent", end.silent)?;
            Ok::<_, RongJSError>(ended)
        })?,
    )?;
    socket.set(
        "abort",
        JSFunc::new(ctx, move || {
            let _ = cancel.send(());
        })?,
    )?;
    let discarded = inbox.clone();
    socket.set("discard", JSFunc::new(ctx, move || discarded.discard())?)?;
    let (close, left) = (tx.clone(), inbox.clone());
    socket.set(
        "close",
        JSFunc::new(
            ctx,
            move |code: u32, reason: String, act: bool| -> JSResult<()> {
                if reason.len() > 123 {
                    return Err(invalid("close reason must be at most 123 bytes"));
                }
                if act {
                    let frame = CloseFrame {
                        code: (code as u16).into(),
                        reason: reason.into(),
                    };
                    left.leave();
                    // Refused only once the transport has ended, which `closed` reports.
                    let _ = close.send(Write {
                        message: Message::Close(Some(frame)),
                        room: None,
                        sent: oneshot::channel().0,
                    });
                }
                Ok(())
            },
        )?,
    )?;
    let quota = Arc::new(Semaphore::new(BACKLOG));
    // Resolves `false` when the connection ends first.
    socket.set(
        "send",
        JSFunc::new(
            ctx,
            move |ctx: JSContext, data: JSValue| -> JSResult<rong::Promise> {
                let message = if data.is_string() {
                    Message::text(data.to_rust::<String>()?)
                } else {
                    Message::binary(crate::fs::js_value_to_bytes(data, None, API)?)
                };
                if message.len() > MESSAGE {
                    return Err(invalid("message must be at most 4 MiB"));
                }
                let room = quota
                    .clone()
                    .try_acquire_many_owned(cost(&message) as u32)
                    .map_err(|_| {
                        HostError::new(
                            lingxia_error::code::QUOTA,
                            "over 16 MiB is already waiting to be sent; await send()",
                        )
                        .with_reason("messageBacklogFull")
                    })?;
                let (sent, outcome) = oneshot::channel();
                let _ = tx.send(Write {
                    message,
                    room: Some(room),
                    sent,
                });
                rong::Promise::from_future(&ctx, None, async move {
                    Ok::<_, RongJSError>(outcome.await.is_ok())
                })
            },
        )?,
    )?;
    socket.set(
        "read",
        JSFunc::new(ctx, move |ctx: JSContext| {
            let inbox = inbox.clone();
            async move {
                match inbox.next().await {
                    Some(Message::Text(text)) => Ok(JSValue::from_rust(&ctx, text.to_string())),
                    Some(message) => Ok(JSValue::from_rust(
                        &ctx,
                        JSArrayBuffer::from_bytes_owned(&ctx, message.into_data().to_vec())?,
                    )),
                    None => Ok::<_, RongJSError>(JSValue::undefined(&ctx)),
                }
            }
        })?,
    )?;
    Ok(socket)
}

fn open_with(
    ctx: &JSContext,
    policy: Policy,
    url: &str,
    headers: &str,
    protocols: &str,
    (start_ms, idle_ms): (f64, f64),
) -> JSResult<JSObject> {
    let request = request(url, headers, protocols)?;
    // A timer takes no longer wait than this, 49 days.
    let wait = |ms: f64| Duration::from_secs_f64(ms.min(f64::from(u32::MAX)) / 1000.0);
    let limits = Limits {
        stall: STALL,
        idle: wait(idle_ms),
    };
    attach(ctx, policy, request, wait(start_ms), limits)
}

fn open(
    ctx: JSContext,
    url: String,
    headers: String,
    protocols: String,
    start_ms: f64,
    idle_ms: f64,
) -> JSResult<JSObject> {
    let policy = Policy::Lxapp(LxApp::from_ctx(&ctx)?);
    open_with(
        &ctx,
        policy,
        &url,
        &headers,
        &protocols,
        (start_ms, idle_ms),
    )
}

/// `websocket.js` over `open`.
fn api(ctx: &JSContext, open: JSFunc) -> JSResult<JSFunc> {
    let host = JSObject::new(ctx);
    host.set("open", open)?;
    host.set(
        "invalid",
        JSFunc::new(ctx, |detail: String| -> JSResult<()> {
            Err(invalid(detail))
        })?,
    )?;
    host.set(
        "aborted",
        JSFunc::new(ctx, |ctx: JSContext, signal: JSObject| -> JSResult<()> {
            Err(crate::task_object::signal_abort_error(&ctx, &signal))
        })?,
    )?;
    host.set(
        "lost",
        JSFunc::new(
            ctx,
            |code: u32, reason: String, clean: bool, cause: String, silent: bool| -> JSResult<()> {
                Err(lost_error(code as u16, reason, clean, cause, silent))
            },
        )?,
    )?;
    host.set(
        "left",
        JSFunc::new(ctx, || -> JSResult<()> {
            Err(HostError::new(
                rong::error::E_INVALID_STATE,
                "close() was called on this WebSocket",
            )
            .into())
        })?,
    )?;
    host.set(
        "taken",
        JSFunc::new(ctx, || -> JSResult<()> {
            Err(HostError::new(
                rong::error::E_INVALID_STATE,
                "a WebSocket has one reader of its messages",
            )
            .into())
        })?,
    )?;
    host.set(
        "watch",
        crate::callback::watcher(ctx, "lx.network.webSocket().state.watch")?,
    )?;
    let factory: JSFunc = ctx.eval(Source::from_bytes(include_str!("websocket.js")))?;
    factory.call(None, (host,))
}

pub(crate) fn init(ctx: &JSContext) -> JSResult<()> {
    let api = api(ctx, JSFunc::new(ctx, open)?)?;
    crate::namespace::network(ctx)?.set("webSocket", api)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rong::JSEngine;
    use serde_json::{Value, json};
    use tokio::io::AsyncWriteExt;
    use tokio::net::TcpListener;
    use tokio_tungstenite::{WebSocketStream, accept_async};

    const IDLE: Duration = Duration::from_secs(60);

    #[test]
    fn a_refused_argument_names_its_field_and_never_the_url() {
        let refusal = |url: &str, headers: &str, protocols: &str| {
            request(url, headers, protocols).unwrap_err().to_string()
        };
        for name in ["Host", "Upgrade", "Sec-WebSocket-Key", "Transfer-Encoding"] {
            let headers = format!(r#"[["{name}","x"]]"#);
            let said = refusal("wss://example.org/?token=t0p", &headers, "[]");
            assert!(said.contains(&format!("header '{name}'")), "{said}");
            assert!(!said.contains("t0p"), "{said}");
        }
        let said = refusal(
            "wss://example.org/",
            r#"[["Authorization","se\ncret"]]"#,
            "[]",
        );
        assert!(
            said.contains("Authorization") && !said.contains("cret"),
            "{said}"
        );
        assert!(!refusal("wss://me:s3cret@example.org/", "[]", "[]").contains("s3cret"));
        assert!(refusal("https://example.org/", "[]", "[]").contains("url"));
        assert!(refusal("wss://example.org/", "[]", r#"["a","a"]"#).contains("'a'"));
    }

    #[test]
    fn the_handshake_carries_the_headers_and_the_user_agent_of_fetch() {
        let sent = request(
            "wss://example.org/",
            r#"[["Authorization","Bearer token"]]"#,
            r#"["speech","text"]"#,
        )
        .unwrap();
        let header = |name: &str| sent.headers()[name].to_str().unwrap().to_owned();
        assert_eq!(header("authorization"), "Bearer token");
        assert_eq!(header("sec-websocket-protocol"), "speech, text");
        assert_eq!(header("user-agent"), rong::get_user_agent());
        let own = request("wss://example.org/", r#"[["User-Agent","mine"]]"#, "[]").unwrap();
        assert_eq!(own.headers()["user-agent"], "mine");
    }

    #[test]
    fn a_chunked_body_is_joined_as_far_as_it_has_come() {
        assert_eq!(
            dechunk(b"3\r\nabc\r\n2;x=1\r\nde\r\n0\r\n\r\n"),
            (b"abcde".to_vec(), true)
        );
        assert_eq!(dechunk(b"3\r\nabc\r\n5\r\nde"), (b"abcde".to_vec(), false));
        assert_eq!(dechunk(b"3\r\nabc\r\n5"), (b"abc".to_vec(), false));
    }

    #[test]
    fn address_families_take_turns() {
        let ip = |text: &str| text.parse::<IpAddr>().unwrap();
        assert_eq!(
            alternate(vec![ip("::1"), ip("::2"), ip("::3"), ip("1.1.1.1")]),
            [ip("::1"), ip("1.1.1.1"), ip("::2"), ip("::3")]
        );
        assert_eq!(alternate(vec![]), Vec::<IpAddr>::new());
    }

    #[tokio::test]
    async fn an_address_that_never_answers_does_not_hold_up_the_next() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let addresses = vec!["2001:db8::1".parse().unwrap(), "127.0.0.1".parse().unwrap()];
        let started = Instant::now();
        let tcp = race(addresses, |ip| async move {
            if ip.is_ipv6() {
                return std::future::pending().await;
            }
            TcpStream::connect(SocketAddr::new(ip, port)).await
        })
        .await
        .unwrap();
        assert_eq!(tcp.peer_addr().unwrap().port(), port);
        assert!(started.elapsed() >= HEAD_START && started.elapsed() < Duration::from_secs(5));
    }

    #[tokio::test]
    async fn a_refused_address_starts_the_next_at_once_and_the_first_error_is_kept() {
        let addresses: Vec<IpAddr> =
            vec!["2001:db8::1".parse().unwrap(), "127.0.0.1".parse().unwrap()];
        let started = Instant::now();
        let error = race::<(), _>(addresses, |ip| async move {
            Err(io::Error::other(ip.to_string()))
        })
        .await
        .unwrap_err();
        assert_eq!(error.to_string(), "2001:db8::1");
        assert!(started.elapsed() < HEAD_START);
    }

    // ---- Through `websocket.js`, against a server on the loopback ----

    type Peer = WebSocketStream<TcpStream>;

    fn close_frame(code: u16, reason: &str) -> Message {
        Message::Close(Some(CloseFrame {
            code: code.into(),
            reason: reason.to_owned().into(),
        }))
    }

    async fn serve(tcp: TcpStream) {
        let mut head = [0; 1024];
        let read = tcp.peek(&mut head).await.unwrap();
        let head = String::from_utf8_lossy(&head[..read]).into_owned();
        let path = head.split(' ').nth(1).unwrap_or_default().to_owned();
        if path == "/401" {
            return refuse(tcp, 401, &[("x-why", "expired")], &["no ", "entry"]).await;
        }
        if path == "/302" {
            return refuse(tcp, 302, &[("location", "/echo")], &[]).await;
        }
        if path == "/mute" {
            return std::future::pending().await;
        }
        let mut peer: Peer = accept_async(tcp).await.unwrap();
        match path.as_str() {
            "/echo" => {
                while let Some(Ok(message)) = peer.next().await {
                    if !message.is_close()
                        && !message.is_pong()
                        && peer.send(message).await.is_err()
                    {
                        break;
                    }
                }
            }
            "/hold" => std::future::pending().await,
            "/drop" => {
                peer.send(Message::text("last")).await.unwrap();
            }
            "/big" => {
                let _ = peer.send(Message::binary(vec![1; MESSAGE + 1])).await;
                while let Some(Ok(_)) = peer.next().await {}
            }
            "/flood" => {
                for at in 0..500 {
                    peer.send(Message::text(at.to_string())).await.unwrap();
                }
                peer.send(Message::Ping("still there?".into()))
                    .await
                    .unwrap();
                let answer = tokio::time::timeout(Duration::from_secs(5), peer.next()).await;
                let answered = matches!(answer, Ok(Some(Ok(Message::Pong(_)))));
                let code = if answered { 4001 } else { 4002 };
                let _ = peer.send(close_frame(code, "flooded")).await;
                while let Some(Ok(_)) = peer.next().await {}
            }
            "/full" => {
                // Past the limit the client stops reading, so this waits for its reader.
                for _ in 0..8 {
                    peer.send(Message::binary(vec![0; MESSAGE])).await.unwrap();
                }
                let _ = peer.send(close_frame(1000, "")).await;
                while let Some(Ok(_)) = peer.next().await {}
            }
            _ => {
                let code = path.strip_prefix("/close/").unwrap().parse().unwrap();
                peer.send(Message::text("last")).await.unwrap();
                let _ = peer.send(close_frame(code, "bye")).await;
                while let Some(Ok(_)) = peer.next().await {}
            }
        }
    }

    /// The body comes in chunks, each after the head has been read.
    async fn refuse(mut tcp: TcpStream, status: u16, headers: &[(&str, &str)], body: &[&str]) {
        let mut response = format!("HTTP/1.1 {status} No\r\ntransfer-encoding: chunked\r\n");
        for (name, value) in headers {
            response += &format!("{name}: {value}\r\n");
        }
        tcp.write_all((response + "\r\n").as_bytes()).await.unwrap();
        for part in body {
            tokio::time::sleep(Duration::from_millis(30)).await;
            let chunk = format!("{:x}\r\n{part}\r\n", part.len());
            tcp.write_all(chunk.as_bytes()).await.unwrap();
        }
        tcp.write_all(b"0\r\n\r\n").await.unwrap();
        // Kept open, as a server with keep-alive does.
        std::future::pending().await
    }

    /// Runs `script`; `base` is the server and `caught` shapes the error a promise rejects with.
    fn run(script: &str) -> Value {
        let runtime = <rong::RongJS as JSEngine>::runtime();
        let ctx = runtime.context();
        crate::errors::init(&ctx).unwrap();
        let open = JSFunc::new(
            &ctx,
            |ctx: JSContext,
             url: String,
             headers: String,
             protocols: String,
             start: f64,
             idle: f64| {
                open_with(
                    &ctx,
                    Policy::Open,
                    &url,
                    &headers,
                    &protocols,
                    (start, idle),
                )
            },
        )
        .unwrap();
        ctx.global()
            .set("webSocket", api(&ctx, open).unwrap())
            .unwrap();
        ctx.eval::<()>(Source::from_bytes(
            r#"
            globalThis.caught = (promise) => promise.then(
              (value) => ({ value }),
              (e) => ({ code: e.code, reason: e.reason, data: e.data, message: e.message,
                lx: e instanceof globalThis[Symbol.for('lingxia.LxError')] }));
            globalThis.signaled = () => {
              const listeners = new Set();
              return { aborted: false,
                addEventListener(_, listener) { listeners.add(listener); },
                removeEventListener(_, listener) { listeners.delete(listener); },
                abort() { this.aborted = true; for (const listener of [...listeners]) listener(); } };
            };
            globalThis.readAll = async (socket, into = []) => {
              for await (const message of socket.messages) into.push(message);
              return into;
            };
            "#,
        ))
        .unwrap();
        let local = tokio::task::LocalSet::new();
        let out = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(local.run_until(async {
                let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
                let base = format!("ws://{}", listener.local_addr().unwrap());
                tokio::spawn(async move {
                    while let Ok((tcp, _)) = listener.accept().await {
                        tokio::spawn(serve(tcp));
                    }
                });
                let source = format!(
                    "(async () => {{ const base = '{base}'; \
                     return JSON.stringify(await (async () => {{ {script} }})()); }})()"
                );
                tokio::time::timeout(
                    Duration::from_secs(20),
                    ctx.eval_async::<String>(Source::from_bytes(source)),
                )
                .await
                .expect("the script settles")
            }))
            .unwrap();
        serde_json::from_str(&out).unwrap()
    }

    #[test]
    fn text_and_bytes_go_both_ways_in_order() {
        let out = run(r#"
          const socket = await webSocket({ href: base + '/echo' }, { headers: { 'X-None': undefined } });
          const states = [];
          socket.state.watch((state) => states.push(state));
          await Promise.all([socket.send('one'), socket.send(Uint8Array.of(1, 2)),
            socket.send(new DataView(Uint8Array.of(8, 9).buffer, 1)), socket.send(Uint8Array.of(3).buffer)]);
          const seen = [];
          for await (const message of socket.messages) {
            seen.push(typeof message === 'string' ? message : [message instanceof Uint8Array, ...message]);
            if (seen.length === 4) break;
          }
          const closed = await socket.closed;
          return { seen, closed, states, late: (await caught(socket.send('x'))) };
        "#);
        assert_eq!(
            out["seen"],
            json!(["one", [true, 1, 2], [true, 9], [true, 3]])
        );
        // Leaving the loop is a close.
        assert_eq!(
            out["closed"],
            json!({ "code": 1000, "reason": "", "wasClean": true })
        );
        assert_eq!(out["states"], json!(["open", "closing", "closed"]));
        assert_eq!(out["late"]["code"], "E_INVALID_STATE");
    }

    #[test]
    fn an_unread_flood_keeps_pings_answered_and_the_close_seen() {
        let out = run(r#"
          const socket = await webSocket(base + '/flood');
          const closed = await socket.closed;
          const read = [];
          const error = await caught(readAll(socket, read));
          return { closed, count: read.length, first: read[0], last: read[499], error };
        "#);
        let info = json!({ "code": 4001, "reason": "flooded", "wasClean": true });
        assert_eq!(out["closed"], info);
        assert_eq!(
            (&out["count"], &out["first"], &out["last"]),
            (&json!(500), &json!("0"), &json!("499"))
        );
        assert_eq!(out["error"]["reason"], "connectionClosed");
        assert_eq!(out["error"]["data"], info);
    }

    #[test]
    fn a_reader_behind_the_unread_limit_still_gets_every_byte() {
        let out = run(r#"
          const socket = await webSocket(base + '/full', { idleTimeoutMs: 200 });
          // Longer than the idle limit: while it does not read, silence says nothing.
          await caught(webSocket(base + '/mute', { startTimeoutMs: 700 }));
          const early = socket.state.get();
          const all = await readAll(socket);
          return { early, sizes: all.map((bytes) => bytes.length), code: (await socket.closed).code };
        "#);
        assert_eq!(out["early"], "open");
        assert_eq!(out["sizes"], json!(vec![MESSAGE; 8]));
        assert_eq!(out["code"], 1000);
    }

    #[test]
    fn a_refused_handshake_carries_the_response() {
        let out = run(r#"
          return [await caught(webSocket(base + '/401', { headers: { Authorization: 'Bearer s3cret' } })),
            await caught(webSocket(base + '/302'))];
        "#);
        let refused = &out[0];
        assert_eq!(
            (&refused["code"], &refused["reason"], &refused["lx"]),
            (
                &json!("E_NETWORK"),
                &json!("serverErrorStatus"),
                &json!(true)
            )
        );
        assert_eq!(refused["data"]["status"], 401);
        assert_eq!(refused["data"]["body"], "no entry");
        assert_eq!(refused["data"]["headers"]["x-why"], "expired");
        assert!(!refused.to_string().contains("s3cret"), "{refused}");
        assert_eq!(out[1]["data"]["status"], 302);
        assert_eq!(out[1]["data"]["headers"]["location"], "/echo");
    }

    #[test]
    fn other_handshake_failures_say_why() {
        let gone = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = gone.local_addr().unwrap().port();
        drop(gone);
        let out = run(&format!(
            r#"return [await caught(webSocket('ws://127.0.0.1:{port}/')),
              await caught(webSocket(base + '/echo', {{ protocols: ['speech'] }})),
              await caught(webSocket(base.replace('ws:', 'wss:') + '/echo')),
              await caught(webSocket(base + '/mute', {{ startTimeoutMs: 50 }}))];"#
        ));
        for (at, cause) in [(0, "refused"), (1, "subprotocol"), (2, "")] {
            assert_eq!(out[at]["reason"], "connectionFailed", "{out}");
            let said = out[at]["message"].as_str().unwrap();
            assert!(said.contains(cause), "{said}");
        }
        assert_eq!(out[3]["code"], "E_TIMEOUT");
    }

    #[test]
    fn a_peer_close_is_one_error_for_messages_and_send() {
        let out = run(r#"
          const ends = {};
          for (const code of [4001, 1001, 1000]) {
            const socket = await webSocket(`${base}/close/${code}`);
            const read = [], errors = [];
            await readAll(socket, read).catch((e) => errors.push(e));
            await socket.send('late').catch((e) => errors.push(e));
            ends[code] = { read, closed: await socket.closed, state: socket.state.get(),
              same: errors[0] === errors[1], sent: await caught(socket.send('late')) };
          }
          return ends;
        "#);
        for code in [4001, 1001, 1000] {
            let end = &out[code.to_string()];
            let info = json!({ "code": code, "reason": "bye", "wasClean": true });
            assert_eq!(end["read"], json!(["last"]));
            assert_eq!(end["closed"], info);
            assert_eq!(end["state"], "closed");
            // A normal close ends the loop, so only `send` has an error to give.
            assert_eq!(end["same"], code != 1000, "{code}");
            assert_eq!(end["sent"]["reason"], "connectionClosed");
            assert_eq!(end["sent"]["data"], info);
        }
    }

    #[test]
    fn a_lost_connection_is_1006_after_what_had_arrived() {
        let out = run(r#"
          const socket = await webSocket(base + '/drop');
          const closed = await socket.closed;
          const read = [];
          return { closed, error: await caught(readAll(socket, read)), sent: await caught(socket.send('x')), read };
        "#);
        assert_eq!(out["closed"]["code"], 1006);
        assert_eq!(out["read"], json!(["last"]));
        assert_eq!(out["error"]["reason"], "connectionFailed");
        assert_eq!(out["sent"], out["error"]);
    }

    #[test]
    fn a_silent_server_is_lost_and_a_quiet_one_is_not() {
        let out = run(r#"
          const silent = await webSocket(base + '/hold', { idleTimeoutMs: 200 });
          const quiet = await webSocket(base + '/echo', { idleTimeoutMs: 200 });
          const started = Date.now();
          const closed = await silent.closed;
          const after = Date.now() - started;
          // Several times its idle limit, with nothing but pings.
          for (const again of [1, 2]) await (await webSocket(base + '/hold', { idleTimeoutMs: 200 })).closed;
          return { closed, after, error: await caught(readAll(silent)), quiet: quiet.state.get() };
        "#);
        assert_eq!(
            out["closed"],
            json!({ "code": 1006, "reason": "", "wasClean": false })
        );
        assert!(out["after"].as_f64().unwrap() >= 150.0, "{out}");
        assert_eq!(out["error"]["code"], "E_TIMEOUT");
        assert_eq!(out["quiet"], "open");
    }

    #[test]
    fn sends_are_bounded_by_bytes_and_not_by_count() {
        let out = run(r#"
          const many = await webSocket(base + '/echo');
          await Promise.all(Array.from({ length: 200 }, (_, at) => many.send(String(at))));
          const echoed = [];
          for await (const message of many.messages) if (echoed.push(message) === 200) break;
          const held = await webSocket(base + '/hold');
          const block = new Uint8Array(4 * 1024 * 1024);
          const waiting = Array.from({ length: 4 }, () => caught(held.send(block)));
          const over = await caught(held.send('x'));
          const large = await caught(held.send(new Uint8Array(4 * 1024 * 1024 + 1)));
          const wrong = await caught(held.send(7));
          return { inOrder: echoed.every((message, at) => message === String(at)), over, large, wrong };
        "#);
        assert_eq!(out["inOrder"], true);
        assert_eq!(out["over"]["code"], "E_QUOTA");
        assert_eq!(out["over"]["reason"], "messageBacklogFull");
        assert_eq!(out["large"]["code"], "E_INVALID_ARG");
        assert_eq!(out["wrong"]["code"], "E_INVALID_ARG");
    }

    #[test]
    fn a_message_over_the_limit_closes_with_1009() {
        let out = run(r#"
          const socket = await webSocket(base + '/big');
          return { closed: await socket.closed, error: await caught(readAll(socket)) };
        "#);
        assert_eq!(out["closed"]["code"], 1009);
        assert_eq!(out["error"]["data"]["code"], 1009);
    }

    #[test]
    fn an_abort_ends_the_handshake_the_reader_and_the_sends() {
        let out = run(r#"
          const opening = signaled();
          const handshake = caught(webSocket(base + '/mute', { signal: opening }));
          opening.abort();
          const signal = signaled();
          const socket = await webSocket(base + '/hold', { signal });
          const block = new Uint8Array(4 * 1024 * 1024);
          const pending = [caught(readAll(socket)), caught(socket.send(block))];
          signal.abort();
          const codes = (await Promise.all([handshake, ...pending, caught(socket.send('x'))])).map((e) => e.code);
          return { codes, closed: (await socket.closed).code };
        "#);
        assert_eq!(out["codes"], json!(vec!["E_ABORT"; 4]));
        assert_eq!(out["closed"], 1006);
    }

    #[test]
    fn a_bad_argument_is_refused_by_name() {
        let out = run(r#"
          const socket = await webSocket(base + '/echo');
          const attempt = async (run) => caught((async () => run())());
          const refused = {};
          for (const [field, options] of Object.entries({
            startTimeoutMs: { startTimeoutMs: 0 }, idleTimeoutMs: { idleTimeoutMs: 'soon' },
            'headers.Accept': { headers: { Accept: 1 } }, protocols: { protocols: 'chat' },
            signal: { signal: {} }, options: 'x',
          })) refused[field] = await caught(webSocket(base + '/echo', options));
          refused.code = await attempt(() => socket.close(1001));
          refused.reason = await attempt(() => socket.close(1000, 'x'.repeat(124)));
          refused.url = await caught(webSocket({ url: base }));
          refused.parameter = await attempt(() => socket.state.watch());
          return { refused, state: socket.state.get() };
        "#);
        for (field, error) in out["refused"].as_object().unwrap() {
            assert_eq!(error["code"], "E_INVALID_ARG", "{field}: {error}");
            if field != "parameter" {
                let said = error["message"].as_str().unwrap();
                assert!(said.contains(field.as_str()), "{field}: {said}");
            }
        }
        assert_eq!(out["state"], "open");
    }

    // ---- The pump alone, for what the limits above keep from arising ----

    fn limits(stall: Duration) -> Limits {
        Limits { stall, idle: IDLE }
    }

    async fn dial(addr: SocketAddr) -> (Socket, Arc<Traffic>) {
        let traffic = Arc::new(Traffic::new());
        let tcp = Metered {
            tcp: TcpStream::connect(addr).await.unwrap(),
            traffic: traffic.clone(),
        };
        let lent = Lent {
            stream: Some(Box::new(tcp)),
            back: None,
        };
        let req = request(&format!("ws://{addr}/"), "[]", "[]").unwrap();
        let config = WebSocketConfig::default().max_frame_size(Some(MESSAGE));
        let (socket, _) = tokio_tungstenite::client_async_with_config(req, lent, Some(config))
            .await
            .unwrap();
        (socket, traffic)
    }

    /// A connected client whose server runs `peer`.
    async fn pair<F>(peer: impl FnOnce(Peer) -> F) -> (Socket, Arc<Traffic>)
    where
        F: Future<Output = ()> + Send + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (socket, server) = tokio::join!(dial(addr), async {
            accept_async(listener.accept().await.unwrap().0)
                .await
                .unwrap()
        });
        tokio::spawn(peer(server));
        socket
    }

    fn write(message: Message) -> (Write, oneshot::Receiver<()>) {
        let (sent, outcome) = oneshot::channel();
        let room = None;
        (
            Write {
                message,
                room,
                sent,
            },
            outcome,
        )
    }

    // More than the loopback's own buffers take.
    fn bulky() -> Message {
        Message::binary(vec![7; 12 * 1024 * 1024])
    }

    async fn within<T>(work: impl Future<Output = T>) -> T {
        tokio::time::timeout(Duration::from_secs(10), work)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn read_while_the_peer_leaves_a_write_waiting() {
        within(async {
            let (resume, resumed) = oneshot::channel::<()>();
            let (socket, traffic) = pair(|mut server| async move {
                server.get_ref().readable().await.unwrap();
                server.send(Message::text("busy")).await.unwrap();
                resumed.await.unwrap();
                assert!(server.next().await.unwrap().unwrap() == bulky());
                std::future::pending::<()>().await;
            })
            .await;
            let (tx, writes) = mpsc::unbounded_channel();
            let inbox = Arc::new(Inbox::default());
            let filled = inbox.clone();
            let driver = tokio::spawn(async move {
                pump(
                    socket,
                    &traffic,
                    limits(STALL),
                    writes,
                    &filled,
                    std::future::pending(),
                )
                .await
            });
            let (bulk, mut sent) = write(bulky());
            tx.send(bulk).ok().unwrap();
            assert_eq!(inbox.next().await.unwrap(), Message::text("busy"));
            assert!(sent.try_recv().is_err());
            resume.send(()).unwrap();
            sent.await.unwrap();
            driver.abort();
        })
        .await;
    }

    #[tokio::test]
    async fn an_aborted_socket_tells_the_peer_it_is_going_away() {
        within(async {
            let (told, heard) = oneshot::channel();
            let (socket, traffic) = pair(|mut server| async move {
                while let Some(Ok(message)) = server.next().await {
                    if let Message::Close(Some(frame)) = message {
                        let _ = told.send(u16::from(frame.code));
                        return;
                    }
                }
            })
            .await;
            let (_tx, writes) = mpsc::unbounded_channel();
            let end = pump(
                socket,
                &traffic,
                limits(STALL),
                writes,
                &Inbox::default(),
                std::future::ready(()),
            )
            .await;
            assert_eq!(end.code, 1006);
            assert_eq!(heard.await.unwrap(), 1001);
        })
        .await;
    }

    #[tokio::test]
    async fn a_peer_that_never_reads_ends_a_waiting_write_whatever_it_sends() {
        for chatty in [false, true] {
            within(async {
                let (socket, traffic) = pair(move |mut server| async move {
                    while chatty && server.send(Message::text("busy")).await.is_ok() {
                        tokio::time::sleep(Duration::from_millis(10)).await;
                    }
                    std::future::pending::<()>().await;
                })
                .await;
                let (tx, writes) = mpsc::unbounded_channel();
                let (bulk, sent) = write(bulky());
                tx.send(bulk).ok().unwrap();
                tx.send(write(Message::Close(None)).0).ok().unwrap();
                let inbox = Inbox::default();
                let stall = Duration::from_millis(300);
                let end = pump(
                    socket,
                    &traffic,
                    limits(stall),
                    writes,
                    &inbox,
                    std::future::pending(),
                )
                .await;
                assert_eq!(end.code, 1006);
                assert!(sent.await.is_err());
                assert_eq!(!inbox.lock().messages.is_empty(), chatty);
            })
            .await;
        }
    }

    #[tokio::test]
    async fn a_peer_close_we_cannot_answer_keeps_its_reason_but_is_not_clean() {
        within(async {
            let (socket, traffic) = pair(|mut server| async move {
                // Wait for the write to begin, without taking any of it.
                server.get_ref().peek(&mut [0; 1]).await.unwrap();
                server.send(close_frame(1009, "too big")).await.unwrap();
                std::future::pending::<()>().await;
            })
            .await;
            let (tx, writes) = mpsc::unbounded_channel();
            let (bulk, sent) = write(bulky());
            tx.send(bulk).ok().unwrap();
            let stall = Duration::from_millis(500);
            let end = pump(
                socket,
                &traffic,
                limits(stall),
                writes,
                &Inbox::default(),
                std::future::pending(),
            )
            .await;
            assert_eq!(
                (end.code, end.reason.as_str(), end.clean),
                (1009, "too big", false)
            );
            assert!(sent.await.is_err());
        })
        .await;
    }

    #[tokio::test]
    async fn a_server_over_the_limit_is_told_so_and_not_reset() {
        within(async {
            let (told, heard) = oneshot::channel();
            let (socket, traffic) = pair(|mut server| async move {
                let _ = server.send(Message::binary(vec![1; MESSAGE * 2])).await;
                let _ = told.send(server.next().await);
            })
            .await;
            let (_tx, writes) = mpsc::unbounded_channel();
            let end = pump(
                socket,
                &traffic,
                limits(STALL),
                writes,
                &Inbox::default(),
                std::future::pending(),
            )
            .await;
            assert_eq!((end.code, end.clean), (1009, false));
            let Some(Ok(Message::Close(Some(frame)))) = heard.await.unwrap() else {
                panic!("the server got no close frame");
            };
            assert_eq!(u16::from(frame.code), 1009);
        })
        .await;
    }
}
