//! The CLI end of the Android operator's frame transport.
//!
//! `u32 length (BE) | 32-byte HMAC-SHA256 | body (UTF-8 JSON)`. A frame's
//! length is checked before its body is read, and its MAC before the body is
//! parsed. The hello MACs are `c2s|hello|<body>` and
//! `s2c|hello|<clientNonce><body>`; every later frame MACs
//! `<dir>|<clientNonce>|<serverNonce>|<seq u64 BE>|<body>`, `seq` from 1 per
//! direction, so a replayed, reordered or cross-connection frame fails.

use super::OperatorError;
use hmac::{Hmac, KeyInit, Mac};
use serde_json::{Value, json};
use sha2::Sha256;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

pub(crate) const HEADER: usize = 36;
/// CLI → device.
pub(crate) const MAX_TO_DEVICE: usize = 64 * 1024;
/// Device → CLI: a snapshot is the largest reply.
pub(crate) const MAX_FROM_DEVICE: usize = 4 * 1024 * 1024;
/// The server's hello must arrive within this of ours.
pub(crate) const HELLO_WITHIN: Duration = Duration::from_secs(2);
/// On top of an op's own bound: the trip to the phone and back.
pub(crate) const REPLY_MARGIN: Duration = Duration::from_secs(2);

/// A broken transport: the operator connection is dead after any of these.
pub(crate) const LOST: &str = "operator_lost";

pub(crate) fn hmac(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("HMAC takes a key of any size");
    for part in parts {
        mac.update(part);
    }
    mac.finalize().into_bytes().into()
}

pub(crate) fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn lost(message: impl Into<String>) -> OperatorError {
    OperatorError::new(LOST, message)
}

/// One frame: header, the length check, then exactly the body.
pub(crate) fn read_frame(
    stream: &mut impl Read,
    cap: usize,
) -> Result<([u8; 32], Vec<u8>), OperatorError> {
    let mut header = [0u8; HEADER];
    stream
        .read_exact(&mut header)
        .map_err(|err| lost(format!("reading a frame header: {err}")))?;
    let length = u32::from_be_bytes(header[..4].try_into().expect("4 bytes")) as usize;
    if length > cap {
        return Err(lost(format!(
            "a frame of {length} bytes is over the {cap} byte cap"
        )));
    }
    let mut body = vec![0u8; length];
    stream
        .read_exact(&mut body)
        .map_err(|err| lost(format!("reading a frame body: {err}")))?;
    let mac: [u8; 32] = header[4..].try_into().expect("32 bytes");
    Ok((mac, body))
}

pub(crate) fn write_frame(
    stream: &mut impl Write,
    mac: &[u8; 32],
    body: &[u8],
) -> Result<(), OperatorError> {
    let mut frame = Vec::with_capacity(HEADER + body.len());
    frame.extend_from_slice(&(body.len() as u32).to_be_bytes());
    frame.extend_from_slice(mac);
    frame.extend_from_slice(body);
    stream
        .write_all(&frame)
        .and_then(|()| stream.flush())
        .map_err(|err| lost(format!("writing a frame: {err}")))
}

/// What the client needs from its stream beyond bytes.
pub(crate) trait Stream: Read + Write + Send {
    fn set_read_timeout(&self, timeout: Option<Duration>) -> std::io::Result<()>;
    fn set_write_timeout(&self, timeout: Option<Duration>) -> std::io::Result<()>;
}

impl Stream for TcpStream {
    fn set_read_timeout(&self, timeout: Option<Duration>) -> std::io::Result<()> {
        TcpStream::set_read_timeout(self, timeout)
    }
    fn set_write_timeout(&self, timeout: Option<Duration>) -> std::io::Result<()> {
        TcpStream::set_write_timeout(self, timeout)
    }
}

/// Reads and writes that share one absolute deadline: a trickle of partial
/// reads cannot stretch an op past its bound.
struct By<'a, S: Stream> {
    stream: &'a mut S,
    deadline: Instant,
}

impl<S: Stream> By<'_, S> {
    fn left(&self) -> std::io::Result<Duration> {
        let left = self.deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "the deadline passed",
            ));
        }
        Ok(left)
    }
}

impl<S: Stream> Read for By<'_, S> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let left = self.left()?;
        self.stream.set_read_timeout(Some(left))?;
        self.stream.read(buf)
    }
}

impl<S: Stream> Write for By<'_, S> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let left = self.left()?;
        self.stream.set_write_timeout(Some(left))?;
        self.stream.write(buf)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.stream.flush()
    }
}

/// An authenticated connection to one operator start.
pub(crate) struct Client<S: Stream> {
    stream: S,
    key: [u8; 32],
    client_nonce: String,
    server_nonce: String,
    sent: u64,
    received: u64,
    next_id: u64,
    /// The build the server's MAC'd hello named.
    pub(crate) build: String,
}

impl<S: Stream> Client<S> {
    /// The hello: ours, then the server's within [`HELLO_WITHIN`].
    pub(crate) fn handshake(mut stream: S, key: [u8; 32]) -> Result<Self, OperatorError> {
        let mut nonce = [0u8; 16];
        rand::Rng::fill_bytes(&mut rand::rng(), &mut nonce);
        let client_nonce = hex(&nonce);
        let hello =
            serde_json::to_vec(&json!({ "hello": { "clientNonce": client_nonce } })).expect("JSON");
        let mut by = By {
            stream: &mut stream,
            deadline: Instant::now() + HELLO_WITHIN,
        };
        write_frame(&mut by, &hmac(&key, &[b"c2s|hello|", &hello]), &hello)?;
        let (mac, body) = read_frame(&mut by, MAX_FROM_DEVICE)
            .map_err(|err| lost(format!("no hello from the operator: {}", err.message)))?;
        let expected = hmac(&key, &[b"s2c|hello|", client_nonce.as_bytes(), &body]);
        if !constant_time_eq(&mac, &expected) {
            return Err(lost(
                "the operator's hello does not verify under this start's secret",
            ));
        }
        let hello: Value = serde_json::from_slice(&body).map_err(|err| lost(err.to_string()))?;
        let field = |name: &str| {
            hello
                .pointer(&format!("/hello/{name}"))
                .and_then(Value::as_str)
                .map(str::to_string)
        };
        let server_nonce = field("serverNonce")
            .filter(|nonce| nonce.len() == 32 && nonce.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or_else(|| lost("the operator's hello has no server nonce"))?;
        let build = field("build").ok_or_else(|| lost("the operator's hello names no build"))?;
        Ok(Self {
            stream,
            key,
            client_nonce,
            server_nonce,
            sent: 0,
            received: 0,
            next_id: 1,
            build,
        })
    }

    fn send(&mut self, body: &[u8], deadline: Instant) -> Result<(), OperatorError> {
        self.sent += 1;
        let mac = self.mac("c2s", self.sent, body);
        write_frame(
            &mut By {
                stream: &mut self.stream,
                deadline,
            },
            &mac,
            body,
        )
    }

    fn mac(&self, direction: &str, seq: u64, body: &[u8]) -> [u8; 32] {
        hmac(
            &self.key,
            &[
                format!("{direction}|{}|{}|", self.client_nonce, self.server_nonce).as_bytes(),
                &seq.to_be_bytes(),
                b"|",
                body,
            ],
        )
    }

    /// One op and its reply. Any transport or MAC failure is [`LOST`]; the
    /// connection must not be used after it.
    pub(crate) fn call(
        &mut self,
        op: &str,
        args: Value,
        timeout: Duration,
    ) -> Result<Value, OperatorError> {
        let id = self.next_id;
        self.next_id += 1;
        let body = serde_json::to_vec(&json!({ "id": id, "op": op, "args": args })).expect("JSON");
        if body.len() > MAX_TO_DEVICE {
            return Err(OperatorError::new(
                "usage",
                format!(
                    "`{op}` is {} bytes, over the {MAX_TO_DEVICE} byte cap",
                    body.len()
                ),
            ));
        }
        let deadline = Instant::now() + timeout + REPLY_MARGIN;
        self.send(&body, deadline)?;
        loop {
            let read = read_frame(
                &mut By {
                    stream: &mut self.stream,
                    deadline,
                },
                MAX_FROM_DEVICE,
            );
            let (mac, body) = match read {
                Ok(frame) => frame,
                Err(err) => {
                    // Best effort: the device stops acting; this connection is dead either way.
                    let cancel =
                        serde_json::to_vec(&json!({ "op": "cancel", "args": { "id": id } }))
                            .expect("JSON");
                    let _ = self.send(&cancel, Instant::now() + Duration::from_millis(200));
                    return Err(lost(format!(
                        "`{op}` got no reply within {}s: {}",
                        (timeout + REPLY_MARGIN).as_secs(),
                        err.message
                    )));
                }
            };
            let expected = self.mac("s2c", self.received + 1, &body);
            if !constant_time_eq(&mac, &expected) {
                return Err(lost("a reply from the operator does not verify"));
            }
            self.received += 1;
            let reply: Value =
                serde_json::from_slice(&body).map_err(|err| lost(err.to_string()))?;
            // A late answer to an op this side gave up on is skipped.
            if reply.get("id").and_then(Value::as_u64) != Some(id) {
                continue;
            }
            if let Some(error) = reply.get("error") {
                let code = error
                    .get("code")
                    .and_then(Value::as_str)
                    .unwrap_or("failed");
                let message = error
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("the operator reported a failure");
                return Err(OperatorError::new(code, message));
            }
            return Ok(reply.get("result").cloned().unwrap_or(Value::Null));
        }
    }
}
