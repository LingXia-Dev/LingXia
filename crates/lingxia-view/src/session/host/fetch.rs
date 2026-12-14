//! A page's `fetch`: package files, managed `lx://` URIs and granted http(s) URLs, read through
//! the adapter's image transport under the fetch cap and handed to the page as bytes.
use super::{Guard, Inner};
use crate::platform::PlatformAdapter;
use std::sync::Arc;

/// `fetch` shares the adapter's image transport in its own token space.
pub(super) const FETCH_TOKEN: u64 = 1 << 61;

impl<A: PlatformAdapter> Inner<A> {
    /// Worker, after View code ran: the files the page asked for since the last call.
    pub(super) fn fetches_wanted(self: &Arc<Self>, wanted: Vec<(u32, String, bool)>) {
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
                    .map(|(id, path, head)| {
                        main.next_fetch += 1;
                        let token = FETCH_TOKEN | main.next_fetch;
                        main.fetches.insert(token, (page, id));
                        let prefix = if head {
                            crate::platform::FETCH_HEAD_SOURCE
                        } else {
                            crate::platform::FETCH_SOURCE
                        };
                        (token, format!("{prefix}{path}"))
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
            move |_, session| {
                session.fetch_answered(id, bytes.map(crate::platform::FetchAnswer::from_shell))
            },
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

    /// Worker, after View code ran: encodes a snapshotted 2D OffscreenCanvas off the JS thread;
    /// the resulting bytes reach the page as a task of it.
    pub(super) fn encode_offscreen2d(
        self: &Arc<Self>,
        encode: crate::session::offscreen2d::EncodeJob,
    ) {
        let page = self.lifecycle.page();
        let inner = self.clone();
        let spawned = std::thread::Builder::new()
            .name("lingxia-view-canvas-encode".into())
            .spawn(move || {
                let job = encode.job;
                let encoded = encode.run();
                inner.work(
                    Guard::Page(page),
                    move |_, session| session.offscreen2d_encoded(job, encoded),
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
            log::error!(target: "lingxia_view", "VIEW_CANVAS: no thread to encode a canvas: {error}");
        }
    }

    /// Worker, after View code ran: a thread waits on a device's GPU work, so maps and work-done
    /// callbacks settle when the GPU finishes, hidden or not, with no timer polling. It ends when
    /// the page no longer waits on the device, or the device or page is gone.
    #[cfg(feature = "gpu")]
    pub(super) fn poll_gpu(self: &Arc<Self>, poller: crate::session::webgpu::Poller) {
        let page = self.lifecycle.page();
        let inner = self.clone();
        let spawned = std::thread::Builder::new()
            .name("lingxia-view-gpu-poll".into())
            .spawn(move || {
                let id = poller.id;
                let mut idle = 0u32;
                while poller.wait() {
                    let (tx, rx) = std::sync::mpsc::channel();
                    inner.work(
                        Guard::Page(page),
                        move |_, session| {
                            let woke = session.webgpu_wake(id);
                            let _ = tx.send(matches!(woke, Ok((true, _))));
                            woke
                        },
                        |inner, result| match result {
                            Some(Ok((_, true))) => {
                                inner.main().dirty = true;
                                inner.schedule();
                            }
                            Some(Err(error)) => inner.adapter.warn(&error),
                            _ => {}
                        },
                    );
                    // No answer: the page went before the wake ran.
                    match rx.recv() {
                        Ok(true) => {}
                        _ => return,
                    }
                    // Work done yet a callback still due (it settles at a later poll): back off
                    // rather than spin.
                    idle = (idle + 1).min(4);
                    std::thread::sleep(std::time::Duration::from_millis(u64::from(idle)));
                }
            });
        if let Err(error) = spawned {
            log::error!(target: "lingxia_view", "VIEW_WEBGPU: no thread to poll a device: {error}");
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
