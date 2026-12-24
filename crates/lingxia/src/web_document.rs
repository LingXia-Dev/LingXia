//! Sign-in, payment or consent at an outside site, ended by a callback URL. In a page of yours:
//! [`grant`], and the page places the `<webview>`. No page of yours: [`open`], and the framework
//! draws the window.
//!
//! The URLs and the code stay here: neither the page nor a log ever holds one.
//!
//! ```no_run
//! use lingxia::web_document::{self, WebDocumentRequest};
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
//!     page: lingxia::PageHandle,
//!     account: lingxia::Host<Account>,
//!     progress: lingxia::Progress<SignInPage>,
//! ) -> lingxia::Result<Profile> {
//!     let flow = account.new_flow(); // `state` and PKCE stay here
//!     let request = WebDocumentRequest::new(flow.authorize_url(), "my-app://signed-in");
//!     let (source, web) = web_document::grant(&page, request)?;
//!     progress.send(SignInPage { source })?;
//!     let callback = web.wait().await?;
//!     account.finish(flow, &callback).await // checks `state`, exchanges the code
//! }
//! # fn main() {}
//! ```
//!
//! The page's action hands its signal on, so that a cancel ends the document too. The event carries
//! the `src` of its `<webview>`, the result the profile:
//!
//! ```ts
//! async *signIn(_: void, { signal }: ActionContext) {
//!   return yield* page.native.account.signIn({ signal });
//! }
//! ```

pub use lxapp::web_document::{
    WebDocument, WebDocumentEnd, WebDocumentPlacement, WebDocumentRequest, grant, open,
};
