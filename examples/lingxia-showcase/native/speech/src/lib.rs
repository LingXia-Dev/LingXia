//! On-device speech for the showcase. Logic downloads the models; nothing here uses the network.
use lingxia::{Error, Ext, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tokio::sync::Mutex;

mod models;
mod recognition;

lingxia::routes!();

pub struct Speech {
    dir: PathBuf,
    operation: Mutex<()>,
}

impl lingxia::Extension for Speech {
    async fn activate(ctx: &lingxia::ExtensionContext) -> Result<Self> {
        Ok(Self {
            dir: ctx.data_dir().to_owned(),
            operation: Mutex::new(()),
        })
    }
}

#[derive(Deserialize, Serialize)]
pub struct SpeechLanguage {
    pub language: String,
}

#[derive(Deserialize, Serialize)]
pub struct SpeechFile {
    pub url: String,
    pub bytes: u32,
}

#[derive(Deserialize, Serialize)]
pub struct SpeechPack {
    pub installed: bool,
    /// What to download, for `speech.install`.
    pub missing: Vec<SpeechFile>,
}

#[derive(Deserialize, Serialize)]
pub struct SpeechDownload {
    pub language: String,
    /// The downloaded files, one per `missing` entry and in its order.
    pub files: Vec<String>,
}

#[lingxia::native("speech.status")]
async fn status(engine: Ext<Speech>, input: SpeechLanguage) -> Result<SpeechPack> {
    models::status(&engine.dir, &input.language).await
}

#[lingxia::native("speech.install")]
async fn install(
    engine: Ext<Speech>,
    invocation: lingxia::host::HostInvocationContext,
    input: SpeechDownload,
) -> Result<SpeechPack> {
    let files = input
        .files
        .iter()
        .map(|file| invocation.app_scope().resolve_accessible_path(file))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let _lock = engine
        .operation
        .try_lock()
        .map_err(|_| Error::invalid_state("speech engine busy"))?;
    models::install(&engine.dir, &input.language, files).await
}

#[lingxia::native("speech.remove")]
async fn remove(engine: Ext<Speech>, input: SpeechLanguage) -> Result<SpeechPack> {
    let _lock = engine
        .operation
        .try_lock()
        .map_err(|_| Error::invalid_state("speech engine busy"))?;
    models::remove(&engine.dir, &input.language).await
}

#[derive(Deserialize, Serialize)]
pub struct SpeechPacket {
    pub samples: Vec<i16>,
}

#[derive(Deserialize, Serialize, Default)]
pub struct SpeechText {
    pub text: String,
    pub partial: String,
    pub done: bool,
}

#[lingxia::native("speech.listen", channel)]
async fn listen(
    engine: Ext<Speech>,
    input: SpeechLanguage,
    mut channel: lingxia::host::ChannelContext<SpeechPacket, SpeechText>,
) -> Result<()> {
    use lingxia::host::ChannelMessage;
    let _lock = engine
        .operation
        .try_lock()
        .map_err(|_| Error::invalid_state("speech engine busy"))?;
    let pack = models::pack(&input.language)?;
    let dir = engine.dir.clone();
    let (tx, rx) = tokio::sync::mpsc::channel(1);
    // Session borrows Models and must stay on one blocking worker across all packets.
    let worker = tokio::task::spawn_blocking(move || recognition::run(&dir, pack, rx));
    while let Some(ChannelMessage::Data(packet)) = channel.recv().await? {
        if packet.samples.len() > 1600 {
            return Err(Error::invalid_arg("expected at most 100 ms of PCM"));
        }
        let (reply, ack) = tokio::sync::oneshot::channel();
        if tx.send((packet.samples, reply)).await.is_err() {
            break;
        }
        let Ok(value) = ack.await else { break };
        let done = value.done;
        channel.send(value)?;
        if done {
            break;
        }
    }
    drop(tx);
    worker
        .await
        .map_err(|_| Error::internal("speech worker failed"))?
}
