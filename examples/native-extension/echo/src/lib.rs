//! A native extension: a route crate with `[package.metadata.lingxia.extension]` and `links`.

use std::sync::atomic::{AtomicU32, Ordering};

lingxia::routes!();

/// Host-wide state every lxapp calling the extension shares.
pub struct Echo {
    said: AtomicU32,
}

impl lingxia::Extension for Echo {
    async fn activate(ctx: &lingxia::ExtensionContext) -> lingxia::Result<Self> {
        Ok(Echo {
            said: AtomicU32::new(0),
        })
    }
}

#[derive(serde::Deserialize, serde::Serialize)]
pub struct EchoMessage {
    pub text: String,
}

#[lingxia::native("echo.say")]
async fn say(echo: lingxia::Ext<Echo>, input: EchoMessage) -> EchoMessage {
    echo.said.fetch_add(1, Ordering::Relaxed);
    input
}

/// How many messages every lxapp said since the extension last activated.
#[lingxia::native("echo.said")]
async fn said(echo: lingxia::Ext<Echo>) -> u32 {
    echo.said.load(Ordering::Relaxed)
}
