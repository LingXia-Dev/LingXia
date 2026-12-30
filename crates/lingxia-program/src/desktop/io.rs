//! Bounded pipe readers and write accounting shared with the relay.

use super::routes::Event;
use crate::MAX_LINE_BYTES;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::{Notify, mpsc, watch};

pub(crate) const BATCH: usize = 64 * 1024;
const MAX_WRITES: usize = 256;
const WRITE_BYTES: usize = 32 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Gate {
    Open,
    Paused,
    Stop,
}

#[derive(Clone)]
pub(crate) struct Output {
    pub tx: mpsc::Sender<Vec<Event>>,
    pub gate: watch::Receiver<Gate>,
}

impl Output {
    pub async fn stopped(&self) {
        let mut gate = self.gate.clone();
        let _ = gate.wait_for(|state| *state == Gate::Stop).await;
    }
}

impl Event {
    pub fn cost(&self) -> usize {
        64 + match self {
            Self::Line { line } => line.len(),
            Self::RelayLine { line, channel } => line.len() + channel.len(),
            Self::RelayConnection { channel, .. }
            | Self::LineDropped {
                channel: Some(channel),
            } => channel.len(),
            Self::Stderr { text } => text.len(),
            Self::Error { message } => message.len(),
            _ => 0,
        }
    }
}

#[derive(Default)]
pub(crate) struct Tail {
    queue: VecDeque<String>,
    bytes: usize,
    lost: usize,
}

impl Tail {
    fn push(&mut self, mut text: String, truncated: bool) {
        if truncated || text.len() > BATCH - 64 {
            text.truncate(text.floor_char_boundary(BATCH - 64 - '…'.len_utf8()));
            text.push('…');
            text.shrink_to_fit();
        }
        self.bytes += text.len() + 64;
        self.queue.push_back(text);
        while self.bytes > BATCH {
            self.bytes -= self.queue.pop_front().unwrap().len() + 64;
            self.lost = self.lost.saturating_add(1);
        }
    }

    fn take(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        if self.lost != 0 {
            events.push(Event::StderrDropped {
                lines: std::mem::take(&mut self.lost),
            });
        }
        events.extend(self.queue.drain(..).map(|text| Event::Stderr { text }));
        self.bytes = 0;
        events
    }
}

#[derive(Default)]
pub(crate) struct Stderr {
    tail: Mutex<Tail>,
    pub ready: Notify,
}

impl Stderr {
    pub fn take(&self) -> Vec<Event> {
        self.tail.lock().unwrap().take()
    }
}

pub(crate) async fn stderr(mut pipe: impl AsyncRead + Unpin, tail: Arc<Stderr>, output: Output) {
    let mut buf = vec![0; BATCH];
    let mut line = Vec::new();
    let mut truncated = false;
    loop {
        let n = match tokio::select! {
            biased;
            _ = output.stopped() => Ok(0),
            result = pipe.read(&mut buf) => result,
        } {
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => {
                let _ = output
                    .tx
                    .send(vec![Event::Error {
                        message: "stderr read failed".into(),
                    }])
                    .await;
                return;
            }
        };
        if n == 0 && line.is_empty() {
            return;
        }
        let mut ready = false;
        let mut ring = tail.tail.lock().unwrap();
        for part in buf[..n]
            .split_inclusive(|b| *b == b'\n')
            .chain((n == 0).then_some(&[][..]))
        {
            let body = part.strip_suffix(b"\n").unwrap_or(part);
            let keep = body.len().min(BATCH - line.len());
            line.extend_from_slice(&body[..keep]);
            truncated |= keep < body.len();
            if n == 0 || body.len() != part.len() {
                ring.push(text(&line), truncated);
                ready = true;
                truncated = false;
                line.clear();
            }
        }
        drop(ring);
        if ready {
            tail.ready.notify_one();
        }
        if n == 0 {
            return;
        }
    }
}

fn text(line: &[u8]) -> String {
    String::from_utf8_lossy(line.strip_suffix(b"\r").unwrap_or(line)).into_owned()
}

// Keep partial lines in memory only. At most 32 relay peers and stdout
// can each hold 16 MiB plus a possible CR before the newline.
#[derive(Default)]
struct Line {
    bytes: Vec<u8>,
    len: usize,
}

impl Line {
    fn append(&mut self, part: &[u8]) {
        self.len = self.len.saturating_add(part.len());
        if self.len > MAX_LINE_BYTES + 1 {
            self.bytes = Vec::new();
            return;
        }
        if self.len > self.bytes.capacity() {
            let capacity = self
                .len
                .max(2 * self.bytes.capacity())
                .min(MAX_LINE_BYTES + 1);
            self.bytes.reserve_exact(capacity - self.bytes.len());
        }
        self.bytes.extend_from_slice(part);
    }

    fn finish(mut self, channel: Option<&str>) -> Event {
        if self.bytes.last() == Some(&b'\r') {
            self.bytes.pop();
            self.len -= 1;
        }
        if self.len > MAX_LINE_BYTES {
            return Event::LineDropped {
                channel: channel.map(str::to_owned),
            };
        }
        let line = String::from_utf8(self.bytes)
            .unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned());
        match channel {
            Some(c) => Event::RelayLine {
                channel: c.to_owned(),
                line,
            },
            None => Event::Line { line },
        }
    }
}

pub(crate) async fn lines(
    mut pipe: impl AsyncRead + Unpin,
    channel: Option<&str>,
    output: Output,
    replaced: impl Future<Output = ()>,
) {
    let Output {
        tx: output,
        mut gate,
    } = output;
    tokio::pin!(replaced);
    let result: std::io::Result<()> = async {
        let mut buf = vec![0; BATCH];
        let mut line = Line::default();
        loop {
            // Stop only between reads. A batch already read must still reach
            // the caller when a peer is replaced or the drain deadline fires.
            let state = *gate.borrow_and_update();
            // Treat the deadline like EOF for an unterminated final line.
            let read = if state == Gate::Stop {
                Ok(0)
            } else {
                tokio::select! {
                    biased;
                    _ = &mut replaced => return Ok(()),
                    changed = gate.changed() => {
                        if changed.is_err() { return Ok(()); }
                        continue;
                    }
                    result = pipe.read(&mut buf), if state == Gate::Open => result,
                }
            };
            let n = match read {
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                result => result?,
            };
            if n == 0 && line.len == 0 {
                return Ok(());
            }
            let mut batch = Vec::new();
            let mut cost = 0;
            for part in buf[..n]
                .split_inclusive(|b| *b == b'\n')
                .chain((n == 0).then_some(&[][..]))
            {
                let body = part.strip_suffix(b"\n").unwrap_or(part);
                line.append(body);
                if n != 0 && body.len() == part.len() {
                    continue;
                }
                let complete = std::mem::take(&mut line);
                if complete.len >= BATCH {
                    if !batch.is_empty() && output.send(std::mem::take(&mut batch)).await.is_err() {
                        return Ok(());
                    }
                    cost = 0;
                    // Wait for space before decoding a large line.
                    let Ok(slot) = output.reserve().await else {
                        return Ok(());
                    };
                    slot.send(vec![complete.finish(channel)]);
                } else {
                    let event = complete.finish(channel);
                    cost += event.cost();
                    batch.push(event);
                    if cost >= BATCH {
                        if output.send(std::mem::take(&mut batch)).await.is_err() {
                            return Ok(());
                        }
                        cost = 0;
                    }
                }
            }
            if !batch.is_empty() && output.send(batch).await.is_err() {
                return Ok(());
            }
            if n == 0 {
                return Ok(());
            }
        }
    }
    .await;
    if result.is_err() {
        let _ = output
            .send(vec![Event::Error {
                message: "line read failed".into(),
            }])
            .await;
    }
}

#[derive(Default)]
struct Budget {
    count: usize,
    bytes: usize,
}

impl Budget {
    fn reserve(&mut self, bytes: usize) -> bool {
        if self.count == MAX_WRITES || (self.count > 0 && self.bytes + bytes > WRITE_BYTES) {
            return false;
        }
        self.count += 1;
        self.bytes += bytes;
        true
    }

    fn release(&mut self, bytes: usize) {
        self.bytes -= bytes;
        self.count -= 1;
    }
}

pub(crate) type WriteResult = Result<(), Option<f64>>;

struct Completion {
    bytes: usize,
    peer: Option<String>,
    result: WriteResult,
}

pub(crate) struct Write {
    line: String,
    pub peer: Option<String>,
    result: WriteResult,
    done: mpsc::Sender<Completion>,
}

impl Drop for Write {
    fn drop(&mut self) {
        // Each admitted write owns a completion slot, including on task abort.
        let _ = self.done.try_send(Completion {
            bytes: self.line.len(),
            peer: self.peer.take(),
            result: self.result,
        });
    }
}

pub(crate) struct Writes {
    budget: Budget,
    peers: HashMap<String, Budget>,
    done: mpsc::Sender<Completion>,
    rx: mpsc::Receiver<Completion>,
}

impl Writes {
    pub fn new() -> Self {
        let (done, rx) = mpsc::channel(MAX_WRITES);
        Self {
            budget: Budget::default(),
            peers: HashMap::new(),
            done,
            rx,
        }
    }

    pub fn admit(
        &mut self,
        peer: Option<String>,
        id: Option<f64>,
        line: String,
    ) -> Result<Write, &'static str> {
        if line.contains('\n') || line.len() > MAX_LINE_BYTES {
            return Err("invalid line");
        }
        if let Some(name) = &peer {
            if !super::relay::valid_channel(name.as_bytes()) {
                return Err("invalid relay channel");
            }
            // A stalled peer cannot use the last slot or byte needed by another writer.
            if self.peers.get(name).is_some_and(|b| {
                b.count >= MAX_WRITES / 2 || b.bytes + line.len() > WRITE_BYTES / 2
            }) {
                return Err("relay queue full");
            }
        }
        if !self.budget.reserve(line.len()) {
            return Err("write queue full");
        }
        if let Some(name) = &peer {
            self.peers
                .entry(name.clone())
                .or_default()
                .reserve(line.len());
        }
        Ok(Write {
            peer,
            line,
            result: Err(id),
            done: self.done.clone(),
        })
    }

    pub async fn complete(&mut self) -> WriteResult {
        let Completion {
            bytes,
            peer,
            result,
        } = self.rx.recv().await.expect("Writes holds the sender");
        self.budget.release(bytes);
        if let Some(name) = peer {
            let budget = self.peers.get_mut(&name).unwrap();
            budget.release(bytes);
            if budget.count == 0 {
                self.peers.remove(&name);
            }
        }
        result
    }

    pub fn pending(&self) -> bool {
        self.budget.count > 0
    }
}

pub(crate) type Writer = mpsc::Sender<Write>;

pub(crate) fn queue() -> (Writer, mpsc::Receiver<Write>) {
    mpsc::channel(MAX_WRITES)
}

pub(crate) async fn write_lines(mut pipe: impl AsyncWrite + Unpin, mut rx: mpsc::Receiver<Write>) {
    while let Some(mut write) = rx.recv().await {
        if pipe.write_all(write.line.as_bytes()).await.is_err()
            || pipe.write_all(b"\n").await.is_err()
            || pipe.flush().await.is_err()
        {
            return;
        }
        write.result = Ok(());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn stop_keeps_a_batch_already_read_behind_a_full_queue() {
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            let (tx, mut rx) = mpsc::channel(1);
            assert!(tx.try_send(Vec::new()).is_ok());
            let (control, gate) = watch::channel(Gate::Open);
            let (mut producer, pipe) = tokio::io::duplex(5);
            let task = tokio::spawn(lines(
                pipe,
                None,
                Output { tx, gate },
                std::future::pending(),
            ));
            producer.write_all(b"kept\n").await.unwrap();
            // This fits only after the reader has consumed the first line.
            producer.write_all(b"x").await.unwrap();
            control.send_replace(Gate::Stop);
            assert!(rx.recv().await.unwrap().is_empty());
            assert!(
                matches!(&rx.recv().await.unwrap()[..], [Event::Line { line }] if line == "kept")
            );
            task.await.unwrap();
            assert!(rx.recv().await.is_none());
        })
        .await
        .unwrap();
    }

    #[test]
    fn relay_limit_excludes_split_crlf() {
        let mut line = Line::default();
        line.append(&vec![b'x'; MAX_LINE_BYTES]);
        line.append(b"\r");
        assert!(matches!(line.finish(Some("tool")),
            Event::RelayLine { line, .. } if line.len() == MAX_LINE_BYTES));
        let mut line = Line::default();
        line.append(&vec![b'x'; MAX_LINE_BYTES + 1]);
        line.append(b"\r");
        assert!(line.bytes.is_empty());
        assert!(matches!(line.finish(Some("tool")),
            Event::LineDropped { channel: Some(channel) } if channel == "tool"));
    }

    #[test]
    fn writes_count_in_flight_and_empty_lines() {
        let mut budget = Budget::default();
        assert!(budget.reserve(WRITE_BYTES + 1));
        assert!(!budget.reserve(0));
        budget.release(WRITE_BYTES + 1);
        assert!(budget.reserve(MAX_LINE_BYTES));
        assert!(budget.reserve(MAX_LINE_BYTES));
        assert!(!budget.reserve(1));
        for _ in 2..MAX_WRITES {
            assert!(budget.reserve(0))
        }
        assert!(!budget.reserve(0));
        budget.release(MAX_LINE_BYTES);
        assert!(budget.reserve(1));
    }

    #[test]
    fn stderr_reports_gap_before_utf8_tail() {
        let mut ring = Tail::default();
        ring.push(String::new(), false);
        ring.push("界".repeat(BATCH), true);
        let events = ring.take();
        assert!(matches!(
            events.first(),
            Some(Event::StderrDropped { lines: 1 })
        ));
        assert!(
            matches!(events.last(),Some(Event::Stderr{text}) if text.ends_with('…') && text.len()<BATCH)
        );
        assert!(ring.take().is_empty());
    }
}
