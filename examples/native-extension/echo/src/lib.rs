//! A native extension: a route crate with `[package.metadata.lingxia.extension]` and `links`.

lingxia::routes!();

#[derive(serde::Deserialize, serde::Serialize)]
pub struct EchoMessage {
    pub text: String,
}

#[lingxia::native("echo.say")]
async fn say(input: EchoMessage) -> EchoMessage {
    input
}
