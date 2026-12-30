//! Image requests: the presented frame's sources start loads, obsolete loads
//! are cancelled, and results bind on the worker before `onLoad`/`onError`.
use super::{Guard, Inner};
use crate::ImageSource;
use crate::platform::PlatformAdapter;
use std::sync::Arc;

/// `source` as the log names it: a `data:` source is the picture itself, up to 8 KiB of it.
fn named(source: &str) -> std::borrow::Cow<'_, str> {
    match source.get(..5) {
        Some(scheme) if scheme.eq_ignore_ascii_case("data:") => {
            crate::protocol::shortened(source).into()
        }
        _ => source.into(),
    }
}

impl<A: PlatformAdapter> Inner<A> {
    pub(super) fn update_images(
        self: &Arc<Self>,
        sources: &[ImageSource],
        buckets: &std::collections::HashMap<String, crate::scene::image::Bucket>,
    ) {
        let result = {
            let mut main = self.main();
            if sources.is_empty() && main.images.is_empty() {
                return;
            }
            let before = main.images.inflight_tokens();
            main.images.update_sized(sources, buckets).map(|()| {
                before
                    .into_iter()
                    .filter(|token| !main.images.current(*token))
                    .collect::<Vec<_>>()
            })
        };
        match result {
            Ok(obsolete) => {
                for token in obsolete {
                    self.main().images.complete(token);
                    self.adapter.cancel(token);
                }
                self.pump_images();
            }
            Err(error) => self.fail(error),
        }
    }

    pub(super) fn pump_images(self: &Arc<Self>) {
        let requests = {
            let mut main = self.main();
            if main.disposed || !main.visible {
                return;
            }
            main.images.start()
        };
        for request in requests {
            self.adapter.fetch(request.token, &request.source);
        }
    }

    pub(super) fn image_loaded(self: &Arc<Self>, token: u64, bytes: Result<Vec<u8>, String>) {
        if token & super::fonts::FONT_TOKEN != 0 {
            return self.font_loaded(token, bytes);
        }
        if token & super::fetch::FETCH_TOKEN != 0 {
            return self.fetch_arrived(token, bytes);
        }
        let request = {
            let mut main = self.main();
            match main.images.request(token) {
                Some(request) if !main.disposed => Some(request.clone()),
                _ => {
                    main.images.complete(token);
                    None
                }
            }
        };
        let Some(request) = request else {
            self.pump_images();
            return;
        };
        match bytes {
            Ok(bytes) => {
                let inner = self.clone();
                let page = self.clone();
                let bucket = request.bucket;
                let key = super::decode::Key::of(&bytes);
                let wanted = move || {
                    let main = page.main();
                    !main.disposed && main.images.request(token).is_some()
                };
                super::decode::decode(bytes, bucket, wanted, move |bitmap| {
                    if bitmap.is_ok()
                        && let Some(scope) = inner.worker.key()
                    {
                        super::decode::remember(scope, &request.source, key);
                    }
                    let host = inner.clone();
                    inner
                        .adapter
                        .post(Box::new(move || host.decoded(token, request, bitmap)));
                });
            }
            Err(error) => self.decoded(
                token,
                request,
                Err(crate::scene::image::ImageError::from_loader(&error)),
            ),
        }
    }

    /// Bind a decoded bitmap on the worker if its request is still current.
    fn decoded(
        self: &Arc<Self>,
        token: u64,
        request: super::super::image_requests::ImageRequest,
        bitmap: Result<crate::scene::image::Bitmap, crate::scene::image::ImageError>,
    ) {
        if self.main().images.request(token).is_none() {
            self.pump_images();
            return;
        }
        self.work(
            Guard::Page(self.lifecycle.page()),
            move |inner, session| {
                use crate::scene::image::ImageErrorCode;
                let fewer = bitmap
                    .as_ref()
                    .ok()
                    .and_then(|bitmap| bitmap.fewer_pixels());
                let fewer = fewer.filter(|_| {
                    let mut main = inner.main();
                    main.images.note_fewer_pixels(&request.source)
                });
                if let Some(fewer) = fewer {
                    inner.adapter.warn(&format!(
                        "VIEW_IMAGE: {} is {fewer}",
                        named(&request.source)
                    ));
                }
                let result = bitmap
                    .and_then(|bitmap| session.bind_loaded_image(&request.source, bitmap));
                // The loader logs its own failures; the bytes' and the budget's are the page's.
                if let Err(error) = &result
                    && matches!(
                        error.code,
                        ImageErrorCode::Format | ImageErrorCode::Decode | ImageErrorCode::TooLarge
                    )
                {
                    inner.adapter.warn(&format!(
                        "VIEW_IMAGE: {} failed: {error}",
                        named(&request.source)
                    ));
                }
                let redraw = matches!(result, Ok(true));
                session.image_completed(
                    ImageSource {
                        source: request.source,
                        retry_key: request.retry_key,
                    },
                    result.map(drop),
                );
                Ok(redraw)
            },
            move |inner, result| {
                let live = inner.main().images.complete(token);
                if live {
                    if matches!(result, Some(Ok(true))) {
                        inner.schedule();
                    }
                    inner.flush_image_events();
                }
                inner.pump_images();
            },
        );
    }

    /// Deliver settled outcomes once the frame that mounted their consumers presented.
    pub(super) fn flush_image_events(self: &Arc<Self>) {
        let Some(generation) = ({
            let main = self.main();
            if main.disposed {
                None
            } else {
                main.snapshot.as_ref().map(|s| s.generation)
            }
        }) else {
            return;
        };
        let page = self.lifecycle.page();
        self.work(
            Guard::Page(page),
            move |inner, session| {
                if !session.dispatch_image_events(generation)? {
                    return Ok(None);
                }
                inner.drained(session).map(Some)
            },
            move |inner, result| match result {
                Some(Ok(Some(update))) => {
                    if let Some((connection, update)) = update {
                        inner.publish(connection, update);
                    }
                    if !inner.main().disposed && inner.lifecycle.is_current_page(page) {
                        inner.main().dirty = true;
                        inner.schedule();
                    }
                }
                Some(Err(error)) if inner.lifecycle.is_current_page(page) => inner.fail(error),
                _ => {}
            },
        );
    }
}
