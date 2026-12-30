use std::collections::VecDeque;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use lingxia::host::{ChannelContext, ChannelMessage};
use lingxia::{Ext, Result};
use tokio::sync::mpsc;
use tokio::task::JoinSet;
use tokio::time::{self, Instant};

use super::files::RunFiles;
use super::io::{self, Gate, Stderr, Writer, Writes};
use super::locate::Resolved;
use super::process::{self, Slot, Spawned};
use super::relay::{Relay, RelayServer};
use super::routes::{Event, Failure, Input, Message, RunInput, StartCode};
use super::state::Processes;

type Channel = ChannelContext<Input, Message>;
const WINDOW: usize = 4 * 1024 * 1024;
const DEFAULT_GRACE: Duration = Duration::from_secs(2);
const FORCE_WAIT: Duration = Duration::from_secs(5);
const DRAIN: Duration = Duration::from_millis(500);

#[derive(Default)]
struct Window {
    seq: usize,
    bytes: usize,
    pending: VecDeque<(usize, usize)>,
}

impl Window {
    fn open(&self) -> bool {
        self.bytes < WINDOW
    }

    fn ack(&mut self, seq: usize) {
        if seq > self.seq {
            return;
        }
        while self.pending.front().is_some_and(|(n, _)| *n <= seq) {
            self.bytes -= self.pending.pop_front().unwrap().1;
        }
    }

    fn output(&mut self, events: Vec<Event>, draining: bool) -> Message {
        self.seq += 1;
        if !draining {
            let bytes = events.iter().map(Event::cost).sum();
            self.pending.push_back((self.seq, bytes));
            self.bytes += bytes;
        }
        Message::Output {
            seq: self.seq,
            events,
        }
    }
}

fn rejected(id: Option<f64>, message: &str) -> Message {
    Message::WriteError {
        id,
        message: message.into(),
    }
}

struct Prepared {
    resolved: Resolved,
    files: Option<RunFiles>,
    slot: Slot,
}

async fn prepare(
    owner: &str,
    state: Ext<Processes>,
    input: &RunInput,
) -> std::result::Result<Prepared, Failure> {
    let cwd = Path::new(&input.cwd);
    if !cwd.is_absolute() || !cwd.is_dir() {
        return Err(Failure(
            StartCode::CwdInvalid,
            "expected an existing absolute directory".into(),
        ));
    }
    if input.args.iter().any(|s| s.contains('\0'))
        || input
            .program_path
            .as_ref()
            .is_some_and(|s| s.contains('\0'))
        || input.env.iter().any(|(k, v)| {
            k.is_empty() || k.contains(['=', '\0']) || v.as_ref().is_some_and(|v| v.contains('\0'))
        })
    {
        return Err(Failure(
            StartCode::InvalidInput,
            "invalid argument or environment".into(),
        ));
    }
    let permit = state
        .permits
        .clone()
        .try_acquire_owned()
        .map_err(|_| Failure(StartCode::TooManyProcesses, "process limit reached".into()))?;
    let resolved = state
        .detector
        .resolve(owner, &input.program, input.program_path.as_deref())
        .await?;
    let files = RunFiles::write(&state.files, &input.files)?;
    // Recheck close and kill after synchronous filesystem work, before spawn.
    tokio::task::yield_now().await;
    Ok(Prepared {
        resolved,
        files,
        slot: (permit, state),
    })
}

struct Running {
    process: Spawned,
    files: Option<RunFiles>,
    relay: Option<Relay>,
    server: Option<RelayServer>,
    path: String,
}

fn launch(
    prepared: Prepared,
    input: RunInput,
    output: io::Output,
) -> std::result::Result<Running, Failure> {
    let Prepared {
        resolved,
        files,
        slot,
    } = prepared;
    let (relay, server) = if input.relay {
        let (relay, server) = Relay::open(&slot.1.files, output)
            .map_err(|_| Failure(StartCode::RelayUnavailable, "relay unavailable".into()))?;
        (Some(relay), Some(server))
    } else {
        (None, None)
    };
    let args = match &files {
        Some(files) => files.fill(&input.args),
        None => input.args,
    };
    let process = process::spawn(&resolved, &args, Path::new(&input.cwd), slot, &input.env)?;
    Ok(Running {
        process,
        files,
        relay,
        server,
        path: super::locate::display(&resolved.exe),
    })
}

fn dispatch(write: io::Write, stdin: &Writer, relay: Option<&Relay>) {
    let writer = match &write.peer {
        Some(name) => relay.and_then(|r| r.writer(name)),
        None => Some(stdin.clone()),
    };
    if let Some(writer) = writer {
        let _ = writer.try_send(write);
    }
    // A missing or closed writer drops the write and reports its id.
}

async fn finish_writes(channel: &Channel, writes: &mut Writes) -> Result<()> {
    while writes.pending() {
        if let Err(id) = writes.complete().await {
            channel.send(rejected(id, "write failed"))?;
        }
    }
    Ok(())
}

enum Wake {
    Input(Result<Option<ChannelMessage<Input>>>),
    Exited(std::io::Result<()>),
    Output(Option<Vec<Event>>),
    Stderr,
    Written(io::WriteResult),
}

pub(crate) async fn serve(
    owner: &str,
    state: Ext<Processes>,
    input: RunInput,
    mut channel: Channel,
) -> Result<()> {
    let mut writes = Writes::new();
    let mut queued = Vec::new();
    let prepared = {
        let prepare = prepare(owner, state, &input);
        tokio::pin!(prepare);
        loop {
            let message = tokio::select! {
                biased;
                message = channel.recv() => message?,
                result = &mut prepare => break result,
            };
            let Some(ChannelMessage::Data(data)) = message else {
                return Ok(());
            };
            let (target, id, line) = match data {
                Input::Kill { .. } => {
                    break Err(Failure(StartCode::Killed, "killed before start".into()));
                }
                Input::Write { id, line } => (None, id, line),
                Input::WriteRelay { id, channel, line } => (Some(channel), id, line),
                Input::Ack { .. } => continue,
            };
            match writes.admit(target, id, line) {
                Ok(write) => queued.push(write),
                Err(reason) => channel.send(rejected(id, reason))?,
            }
        }
    };
    // Spawn synchronously after the cancellable phase. No detached start can
    // create a child after the channel has gone away.
    let (tx, mut batches) = mpsc::channel(1);
    let (gate, state) = tokio::sync::watch::channel(Gate::Open);
    let output = io::Output { tx, gate: state };
    let Running {
        process,
        files,
        mut relay,
        server,
        path,
    } = match prepared.and_then(|p| launch(p, input, output.clone())) {
        Ok(run) => run,
        Err(Failure(code, message)) => {
            drop(queued);
            finish_writes(&channel, &mut writes).await?;
            return channel.send(Message::StartFailed { code, message });
        }
    };
    let Spawned {
        mut leader,
        stdin,
        stdout,
        stderr,
        pid,
    } = process;
    let tail = Arc::new(Stderr::default());
    let mut readers = JoinSet::new();
    readers.spawn(io::lines(
        stdout,
        None,
        output.clone(),
        std::future::pending(),
    ));
    readers.spawn(io::stderr(stderr, tail.clone(), output));
    let (writer, rx) = io::queue();
    let mut writer_task = JoinSet::new();
    writer_task.spawn(io::write_lines(stdin, rx));
    let started = channel.send(Message::Started {
        pid,
        path,
        relay: server,
    });
    let mut window = Window::default();
    let mut closed = None;
    let mut eof = false;
    let mut force_at = None;
    if let Err(error) = started {
        drop(queued);
        closed = Some(Err(error));
        writer_task.abort_all();
        leader.tree.terminate();
        force_at = Some(Instant::now() + DEFAULT_GRACE);
    } else {
        for write in queued {
            dispatch(write, &writer, relay.as_ref())
        }
    }
    let mut give_up = None;
    let mut drain_until = None;
    loop {
        let now = Instant::now();
        let draining = drain_until.is_some();
        if draining && closed.is_some() {
            break;
        }
        if give_up.is_some_and(|t| now >= t) {
            break;
        }
        if !draining && give_up.is_none() && force_at.is_some_and(|t| now >= t) {
            leader.tree.force_kill();
            give_up = Some(now + FORCE_WAIT);
        }
        let open = closed.is_some() || draining || window.open();
        let stopping_reads = drain_until.is_some_and(|t| now >= t);
        let next = if stopping_reads {
            Gate::Stop
        } else if open {
            Gate::Open
        } else {
            Gate::Paused
        };
        if *gate.borrow() != next {
            gate.send_replace(next);
        }
        let deadline = if stopping_reads {
            None
        } else {
            drain_until.or(give_up).or(force_at)
        };
        let wake = if draining && eof {
            // A close, kill or failed write can race the final pipe EOF.
            tokio::select! {
                biased;
                inbound = channel.recv(), if !stopping_reads => Wake::Input(inbound),
                _ = std::future::ready(()) => break,
            }
        } else {
            tokio::select! {
                inbound = channel.recv(), if closed.is_none() => Wake::Input(inbound),
                result = leader.wait(), if !draining => Wake::Exited(result),
                _ = async { time::sleep_until(deadline.unwrap()).await }, if deadline.is_some() => continue,
                batch = batches.recv(), if !eof && open => Wake::Output(batch),
                _ = tail.ready.notified(), if open => Wake::Stderr,
                done = writes.complete(), if closed.is_none() && writes.pending() => Wake::Written(done),
            }
        };
        let mut stop = None;
        let reply = match wake {
            Wake::Input(Ok(Some(ChannelMessage::Data(data)))) => match data {
                Input::Ack { seq } => {
                    window.ack(seq);
                    None
                }
                Input::Kill { grace_ms } => {
                    stop = Some(
                        grace_ms
                            .map(|ms| Duration::from_millis(ms.clamp(0., 60000.) as u64))
                            .unwrap_or(DEFAULT_GRACE),
                    );
                    None
                }
                write => {
                    let (target, id, line) = match write {
                        Input::Write { id, line } => (None, id, line),
                        Input::WriteRelay { id, channel, line } => (Some(channel), id, line),
                        _ => unreachable!(),
                    };
                    if draining || force_at.is_some() {
                        Some(rejected(id, "not running"))
                    } else {
                        match writes.admit(target, id, line) {
                            Ok(write) => {
                                dispatch(write, &writer, relay.as_ref());
                                None
                            }
                            Err(reason) => Some(rejected(id, reason)),
                        }
                    }
                }
            },
            Wake::Input(result) => {
                closed = Some(result.map(drop));
                stop = Some(DEFAULT_GRACE);
                None
            }
            Wake::Exited(Err(_)) => {
                if closed.is_none() {
                    channel.send(window.output(
                        vec![Event::Error {
                            message: "wait failed".into(),
                        }],
                        true,
                    ))?;
                }
                break;
            }
            Wake::Exited(Ok(())) => {
                if force_at.is_some() {
                    leader.tree.force_kill()
                }
                writer_task.abort_all();
                if let Some(r) = &mut relay {
                    r.stop_accepting()
                }
                drain_until = Some(Instant::now() + DRAIN);
                give_up = None;
                None
            }
            Wake::Output(Some(events)) => closed.is_none().then(|| window.output(events, draining)),
            Wake::Output(None) => {
                eof = true;
                None
            }
            Wake::Stderr => {
                let events = tail.take();
                (closed.is_none() && !events.is_empty()).then(|| window.output(events, draining))
            }
            Wake::Written(result) => result.err().map(|id| rejected(id, "write failed")),
        };
        if let Some(message) = reply
            && let Err(error) = channel.send(message)
        {
            closed = Some(Err(error));
            stop = Some(DEFAULT_GRACE);
        }
        if let Some(grace) = stop {
            if draining {
                leader.tree.force_kill();
                continue;
            }
            if force_at.is_none() {
                writer_task.abort_all();
                leader.tree.terminate();
            }
            let deadline = Instant::now() + grace;
            force_at = Some(force_at.map_or(deadline, |t: Instant| t.min(deadline)));
        }
    }
    writer_task.shutdown().await;
    readers.shutdown().await;
    if let Some(mut relay) = relay.take() {
        relay.shutdown().await
    }
    let cleanup_failed = files.is_some_and(|files| files.remove().is_err());
    if closed.is_none() {
        while let Ok(events) = batches.try_recv() {
            channel.send(window.output(events, true))?;
        }
        let mut events = tail.take();
        if cleanup_failed {
            events.push(Event::Error {
                message: "cannot remove run files".into(),
            });
        }
        if !events.is_empty() {
            channel.send(window.output(events, true))?
        }
        finish_writes(&channel, &mut writes).await?;
    }
    let status = if drain_until.is_some() {
        leader.finish().ok()
    } else {
        // The guard transfers its permit to the reaper on timeout.
        drop(leader);
        None
    };
    if let Some(result) = closed {
        return result;
    }
    let (code, signal) = status.as_ref().map(process::exit_parts).unwrap_or_default();
    channel.send(Message::Exit { code, signal })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(all(unix, feature = "testing"))]
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn dropping_the_route_kills_the_group_and_reaps_before_releasing() {
        use lingxia::host::LogicChannelOutbound;
        use serde_json::{Value, json};
        time::timeout(Duration::from_secs(10), async {
            let host = lingxia::test_host!().named_for(lingxia::extension_id!());
            let state = Ext::<Processes>::acquire(lingxia::extension_id!())
                .await
                .unwrap();
            let input = serde_json::from_value(json!({
                "program":{"name":"tool"}, "programPath":"/bin/sh", "cwd":"/",
                "args":["-c","trap '' TERM; sleep 30 & echo $!; wait"]
            }))
            .unwrap();
            let (ctx, _caller, mut outbound) = ChannelContext::<Value>::for_logic("test".into());
            let app = host.lxapp();
            let mut route = Box::pin(serve(&app.appid, state.clone(), input, ctx.with_types()));
            let mut pids = Vec::new();
            while pids.len() < 2 {
                let message = tokio::select! {
                    _ = &mut route => panic!("route ended before cancellation"),
                    message = outbound.recv() => message,
                };
                let Some(LogicChannelOutbound::Data(data)) = message else {
                    panic!("closed")
                };
                let msg: Value = serde_json::from_str(&data).unwrap();
                match msg["type"].as_str().unwrap() {
                    "started" => pids.push(msg["pid"].as_i64().unwrap() as i32),
                    "output" => {
                        pids.push(msg["events"][0]["line"].as_str().unwrap().parse().unwrap())
                    }
                    _ => panic!("unexpected message"),
                }
            }
            assert_eq!(state.permits.available_permits(), crate::MAX_PROCESSES - 1);
            drop(route);
            let _all = state
                .permits
                .acquire_many(crate::MAX_PROCESSES as u32)
                .await
                .unwrap();
            assert_eq!(unsafe { libc::kill(pids[0], 0) }, -1);
            let pid = pids[1];
            while unsafe { libc::kill(pid, 0) } == 0 {
                if cfg!(target_os = "linux")
                    && std::fs::read_to_string(format!("/proc/{pid}/stat"))
                        .is_ok_and(|s| s.contains(") Z "))
                {
                    break;
                }
                time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
    }

    #[test]
    fn cumulative_ack_reopens_after_one_large_line() {
        let mut w = Window::default();
        w.output(
            vec![Event::Line {
                line: String::new(),
            }],
            false,
        );
        assert!(w.bytes > 0 && w.open());
        w.output(
            vec![Event::Line {
                line: "x".repeat(WINDOW),
            }],
            false,
        );
        w.ack(1);
        assert!(!w.open());
        w.ack(3);
        assert!(!w.open());
        w.ack(2);
        w.ack(1);
        assert_eq!(w.bytes, 0);
        assert!(w.open());
    }
}
