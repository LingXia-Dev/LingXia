use std::sync::atomic::Ordering;
use std::sync::{Arc, Weak};

use super::{PageInstance, PageInstanceInner};

/// One visit of a page, for native code to address it by.
///
/// Only the runtime makes one: for the page that called a route through `page.native`, which takes
/// it as a parameter, and for a page native code opened. The visit lasts for as long as the page is
/// open, over a restart of its lxapp's Logic too; the page opened again later is another. It does
/// not keep the page alive.
#[derive(Debug, Clone)]
pub struct PageVisit {
    page: Weak<PageInstanceInner>,
    entry: u64,
}

impl PageVisit {
    #[doc(hidden)]
    pub fn __acquire(
        invocation: &crate::host::HostInvocationContext,
    ) -> Result<Self, lingxia_error::Error> {
        invocation.page().ok_or_else(|| {
            lingxia_error::Error::invalid_arg(
                "PageVisit requires a page context; call this native route via `page.native` instead of module-level `native`",
            )
        })
    }

    /// The page, and which of its entries this is.
    #[cfg(feature = "webview")]
    pub(super) fn target(&self) -> Option<(PageInstance, u64)> {
        let inner = self.page.upgrade()?;
        Some((PageInstance { inner }, self.entry))
    }
}

impl PageInstance {
    pub fn visit(&self) -> PageVisit {
        PageVisit {
            page: Arc::downgrade(&self.inner),
            entry: self.inner.ended_entries.load(Ordering::SeqCst),
        }
    }

    /// The page left, or its view was taken away: what native code gave it ends with it.
    pub(crate) fn end_entry(&self) {
        #[cfg(feature = "webview")]
        self.end_web_documents(|| self.count_ended_entry());
        #[cfg(not(feature = "webview"))]
        self.count_ended_entry();
    }

    fn count_ended_entry(&self) {
        self.inner.ended_entries.fetch_add(1, Ordering::SeqCst);
    }
}
