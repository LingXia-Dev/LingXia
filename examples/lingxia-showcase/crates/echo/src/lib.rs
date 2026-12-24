//! A native extension: a route crate with `[package.metadata.lingxia.extension]` and `links`.

use std::sync::atomic::{AtomicU32, Ordering};

lingxia::routes!();

/// Host-wide state every lxapp calling the extension shares.
pub struct Echo {
    said: AtomicU32,
    chats: AtomicU32,
    platform: lingxia::PlatformChannel,
}

impl lingxia::Extension for Echo {
    async fn activate(ctx: &lingxia::ExtensionContext) -> lingxia::Result<Self> {
        Ok(Echo {
            said: AtomicU32::new(0),
            chats: AtomicU32::new(0),
            platform: ctx.platform(),
        })
    }
}

impl Echo {
    /// How many messages every lxapp said since the extension last activated.
    pub fn said(&self) -> u32 {
        self.said.load(Ordering::Relaxed)
    }

    /// How many `echo.chat` channels are open.
    pub fn chats(&self) -> u32 {
        self.chats.load(Ordering::Relaxed)
    }
}

/// The extension's state for host code, such as an agent: the one its routes use.
pub async fn open() -> lingxia::Result<lingxia::Ext<Echo>> {
    lingxia::Ext::acquire(lingxia::extension_id!()).await
}

#[derive(Debug, serde::Deserialize, serde::Serialize)]
pub struct EchoMessage {
    pub text: String,
}

#[lingxia::native("echo.say")]
async fn say(echo: lingxia::Ext<Echo>, input: EchoMessage) -> EchoMessage {
    echo.said.fetch_add(1, Ordering::Relaxed);
    input
}

/// Says each message back until either side closes the channel.
#[lingxia::native("echo.chat", channel)]
async fn chat(
    echo: lingxia::Ext<Echo>,
    mut channel: lingxia::host::ChannelContext<EchoMessage, EchoMessage>,
) -> lingxia::Result<()> {
    echo.chats.fetch_add(1, Ordering::Relaxed);
    let ended = say_back(&mut channel).await;
    echo.chats.fetch_sub(1, Ordering::Relaxed);
    ended
}

async fn say_back(
    channel: &mut lingxia::host::ChannelContext<EchoMessage, EchoMessage>,
) -> lingxia::Result<()> {
    use lingxia::host::ChannelMessage;
    while let Some(ChannelMessage::Data(message)) = channel.recv().await? {
        channel.send(message)?;
    }
    Ok(())
}

/// How many messages every lxapp said since the extension last activated.
#[lingxia::native("echo.said")]
async fn said(echo: lingxia::Ext<Echo>) -> u32 {
    echo.said()
}

/// The message as the platform side spells it.
#[lingxia::native("echo.shout")]
async fn shout(echo: lingxia::Ext<Echo>, input: EchoMessage) -> lingxia::Result<EchoMessage> {
    echo.platform.call("shout", &input).await
}

/// The same, failing `E_TIMEOUT` when the platform side has not answered within a second.
#[lingxia::native("echo.hurry")]
async fn hurry(echo: lingxia::Ext<Echo>, input: EchoMessage) -> lingxia::Result<EchoMessage> {
    echo.platform
        .within(std::time::Duration::from_secs(1))
        .call("shout", &input)
        .await
}
