//! A page of a plugin over every lxapp, opened by native code: a company sign-in, a payment
//! confirmation.
//!
//! The home lxapp declares the plugin in `lxapp.json`; the page answers with
//! `lx.plugin.close(value)`.
//!
//! ```no_run
//! use lingxia::plugin_page::{self, PluginPagePlacement, PluginPageRequest, PluginPageResult};
//!
//! #[derive(serde::Serialize)]
//! #[serde(rename_all = "camelCase")]
//! struct SignIn {
//!     attempt: u32,
//! }
//!
//! # async fn sign_in() -> lingxia::Result<()> {
//! let request = PluginPageRequest::new("com.example.account")
//!     .page("signin")
//!     .params(&SignIn { attempt: 2 })?;
//! // An error: the page never opened. `open` names the codes worth another try.
//! let mut page = plugin_page::open(request, PluginPagePlacement::Cover).await?;
//! match page.wait().await {
//!     PluginPageResult::Ok(value) => println!("signed in: {value}"),
//!     // It was open, and ended without a value.
//!     PluginPageResult::Canceled => {}
//! }
//! # Ok(())
//! # }
//! ```
//!
//! Dropping the [`PluginPage`] closes the page. The plugin is not told why: native code that closes
//! its own page once it has what it wanted looks like a cancel to the plugin. A page that finishes
//! itself with `lx.plugin.close(value)` knows how it ended.

pub use lxapp::plugin_page::{
    PluginPage, PluginPagePlacement, PluginPageRequest, PluginPageResult, open,
};
