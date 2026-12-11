//! A page's `fetch`: package files, managed `lx://` URIs and granted http(s) URLs, read through
//! the adapter's image transport under the fetch cap and handed to the page as bytes.
use super::{Guard, Inner};
use crate::platform::PlatformAdapter;
use std::sync::Arc;

/// `fetch` shares the adapter's image transport in its own token space.
pub(super) const FETCH_TOKEN: u64 = 1 << 61;

impl<A: PlatformAdapter> Inner<A> {
    /// Worker, after View code ran: the files the page asked for since the last call.
    pub(super) fn fetches_wanted(self: &Arc<Self>, wanted: Vec<(u32, String)>) {
        let page = self.lifecycle.page();
        let inner = self.clone();
        self.adapter.post(Box::new(move || {
            let fetches = {
                let mut main = inner.main();
                if main.disposed {
                    return;
                }
                wanted
                    .into_iter()
                    .map(|(id, path)| {
                        main.next_fetch += 1;
                        let token = FETCH_TOKEN | main.next_fetch;
                        main.fetches.insert(token, (page, id));
                        (token, format!("{}{path}", crate::platform::FETCH_SOURCE))
                    })
                    .collect::<Vec<_>>()
            };
            for (token, source) in fetches {
                inner.adapter.fetch(token, &source);
            }
        }));
    }

    pub(super) fn fetch_arrived(self: &Arc<Self>, token: u64, bytes: Result<Vec<u8>, String>) {
        let Some((page, id)) = self.main().fetches.remove(&token) else {
            return;
        };
        self.work(
            Guard::Page(page),
            move |_, session| session.fetch_loaded(id, bytes),
            |inner, result| match result {
                Some(Ok(())) => {
                    inner.main().dirty = true;
                    inner.schedule();
                }
                Some(Err(error)) => inner.adapter.warn(&error),
                None => {}
            },
        );
    }

    /// Worker, after View code ran: decodes a blob for `createImageBitmap` on a thread of its
    /// own; the bitmap reaches the page as a task of it.
    pub(super) fn decode_bitmap(self: &Arc<Self>, decode: crate::session::bitmaps::Decode) {
        let page = self.lifecycle.page();
        let inner = self.clone();
        let spawned = std::thread::Builder::new()
            .name("lingxia-view-image-decode".into())
            .spawn(move || {
                let job = decode.job;
                let decoded = decode.run();
                inner.work(
                    Guard::Page(page),
                    move |_, session| session.bitmap_decoded(job, decoded),
                    |inner, result| match result {
                        Some(Ok(())) => {
                            inner.main().dirty = true;
                            inner.schedule();
                        }
                        Some(Err(error)) => inner.adapter.warn(&error),
                        None => {}
                    },
                );
            });
        if let Err(error) = spawned {
            log::error!(target: "lingxia_view", "VIEW_IMAGE: no thread to decode an image: {error}");
        }
    }

    /// Fetches still in flight, which disposal cancels. One a hot-swapped-out isolate started
    /// still lands, and finds nothing: ids are unique across isolates.
    pub(super) fn take_fetch_tokens(&self) -> Vec<u64> {
        self.main()
            .fetches
            .drain()
            .map(|(token, _)| token)
            .collect()
    }
}
