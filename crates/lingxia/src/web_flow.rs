//! For sign-in, payment or consent, [`embed`] requires a GPU View page.
//! For a WebView lxapp, open a plugin's GPU View page with `plugin_page::open`
//! and pass its `.page()` to [`embed`].
//!
//! Send only [`WebFlow::source`] to the page for its `<webview>`. Keep the URLs and
//! authorization code in Rust.
//!
//! ```no_run
//! use lingxia::web_flow::{self, WebFlowRequest};
//! # use std::sync::Arc;
//! # struct Account;
//! # impl lingxia::HostAddon for Account {}
//! # struct Flow;
//! # impl Flow { fn authorize_url(&self) -> String { String::new() } }
//! # #[derive(serde::Serialize)]
//! # struct Profile;
//! # impl Account {
//! #     fn new_flow(&self) -> Flow { Flow }
//! #     async fn finish(&self, _: Flow, _: &str) -> lingxia::Result<Profile> { Ok(Profile) }
//! # }
//! # type __LingxiaHostAddon = Account;
//!
//! #[derive(serde::Serialize)]
//! struct SignInPage {
//!     source: String,
//! }
//!
//! #[lingxia::native("account.signIn", stream)]
//! async fn sign_in(
//!     page: lingxia::PageVisit,
//!     account: lingxia::Host<Account>,
//!     progress: lingxia::Progress<SignInPage>,
//! ) -> lingxia::Result<Profile> {
//!     let flow = account.new_flow(); // `state` and PKCE stay here
//!     let request = WebFlowRequest::new(flow.authorize_url(), "my-app://signed-in");
//!     let web = web_flow::embed(&page, request)?;
//!     progress.send(SignInPage {
//!         source: web.source().to_owned(),
//!     })?;
//!     let callback = web.wait().await?;
//!     account.finish(flow, &callback).await // checks `state`, exchanges the code
//! }
//! # fn main() {}
//! ```
//!
//! Forward the action signal so cancellation ends the flow. The event supplies the
//! `<webview>` source and the result supplies the profile.
//!
//! ```ts
//! async *signIn(_: void, { signal }: ActionContext) {
//!   return yield* page.native.account.signIn({ signal });
//! }
//! ```

pub use lxapp::web_flow::{WebFlow, WebFlowEnd, WebFlowRequest, embed};
