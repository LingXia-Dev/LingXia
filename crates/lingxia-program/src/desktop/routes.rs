use std::collections::{BTreeMap, HashSet};

use lingxia::host::{ChannelContext, HostInvocationContext};
use lingxia::{Error, Ext};
use serde::{Deserialize, Serialize};

use super::files::SpawnFile;
use super::locate::{ProgramSpec, ProgramStatus};
use super::relay::RelayServer;
use super::state::Processes;

#[derive(Deserialize)]
struct DetectInput {
    programs: Vec<ProgramSpec>,
    #[serde(default)]
    refresh: bool,
}

#[lingxia::native("program.detect")]
async fn detect(
    ctx: HostInvocationContext,
    state: Ext<Processes>,
    input: DetectInput,
) -> lingxia::Result<Vec<ProgramStatus>> {
    if input.programs.len() > 32 {
        return Err(Error::invalid_arg("at most 32 programs"));
    }
    let mut names = HashSet::new();
    for spec in &input.programs {
        spec.check().map_err(Error::invalid_arg)?;
        if !names.insert(&spec.name) {
            return Err(Error::invalid_arg("duplicate program name"));
        }
    }
    Ok(state
        .detector
        .detect(
            ctx.app_scope().identity().app_id(),
            input.programs,
            input.refresh,
        )
        .await)
}

#[derive(Deserialize)]
struct DirectoryInput {
    path: String,
    #[serde(default)]
    create: bool,
}

#[lingxia::native("program.directory")]
fn directory(ctx: HostInvocationContext, input: DirectoryInput) -> lingxia::Result<String> {
    super::directory::resolve(&input.path, input.create, |path| {
        ctx.app_scope().resolve_accessible_path(path)
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RunInput {
    pub program: ProgramSpec,
    pub args: Vec<String>,
    pub cwd: String,
    #[serde(default)]
    pub env: BTreeMap<String, Option<String>>,
    pub program_path: Option<String>,
    #[serde(default)]
    pub files: Vec<SpawnFile>,
    #[serde(default)]
    pub relay: bool,
}

#[derive(Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum Input {
    Write {
        id: Option<f64>,
        line: String,
    },
    WriteRelay {
        id: Option<f64>,
        channel: String,
        line: String,
    },
    Ack {
        seq: usize,
    },
    Kill {
        grace_ms: Option<f64>,
    },
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub(crate) enum Message {
    Started {
        pid: u32,
        path: String,
        relay: Option<RelayServer>,
    },
    StartFailed {
        code: StartCode,
        message: String,
    },
    Output {
        seq: usize,
        events: Vec<Event>,
    },
    WriteError {
        id: Option<f64>,
        message: String,
    },
    Exit {
        code: Option<i32>,
        signal: Option<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub(crate) enum StartCode {
    ProgramNotFound,
    NodeNotFound,
    CwdInvalid,
    TooManyProcesses,
    InvalidInput,
    RelayUnavailable,
    SpawnFailed,
    Killed,
}

#[derive(Debug)]
pub(crate) struct Failure(pub StartCode, pub String);

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum Event {
    Line { line: String },
    LineDropped { channel: Option<String> },
    Stderr { text: String },
    StderrDropped { lines: usize },
    Error { message: String },
    RelayLine { channel: String, line: String },
    RelayConnection { channel: String, connected: bool },
}

#[lingxia::native("program.run", channel)]
async fn run(
    ctx: HostInvocationContext,
    state: Ext<Processes>,
    input: RunInput,
    channel: ChannelContext<Input, Message>,
) -> lingxia::Result<()> {
    input.program.check().map_err(Error::invalid_arg)?;
    super::run::serve(ctx.app_scope().identity().app_id(), state, input, channel).await
}
