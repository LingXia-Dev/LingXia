use super::ViewSession;
use crate::ImageSource;
use crate::protocol::{field, tag};
use crate::scene::webview::is_picture_src;
use std::collections::HashSet;

impl ViewSession {
    pub fn image_requests(&self) -> Vec<ImageSource> {
        let mut seen = HashSet::new();
        self.input_records
            .as_deref()
            .unwrap_or_default()
            .iter()
            .filter(|record| matches!(record.tag, tag::IMAGE | tag::VIDEO))
            .flat_map(|record| {
                let image = record.string(field::IMAGE_SRC).map(|source| ImageSource {
                    source: source.into(),
                    retry_key: record.string(field::IMAGE_RETRY_KEY).unwrap_or("").into(),
                });
                // The placeholder loads alongside; it never reports load events of its own.
                let placeholder = record
                    .string(field::IMAGE_PLACEHOLDER)
                    .or_else(|| record.string(field::VIDEO_POSTER))
                    .map(|source| ImageSource {
                        source: source.into(),
                        retry_key: String::new(),
                    });
                [placeholder, image].into_iter().flatten()
            })
            .chain(self.canvas_image_requests())
            .filter(|resource| {
                self.image_sources.contains(&resource.source) && seen.insert(resource.clone())
            })
            .collect()
    }

    /// The sources the shown canvases' drawings name in `drawImage`.
    fn canvas_image_requests(&self) -> impl Iterator<Item = ImageSource> + '_ {
        self.input_records
            .as_deref()
            .unwrap_or_default()
            .iter()
            .filter_map(crate::scene::canvas::id_of)
            .filter_map(|id| self.renderer.canvases.get(id))
            .flat_map(|drawing| drawing.image_sources())
            .map(|source| ImageSource {
                source: source.clone(),
                retry_key: String::new(),
            })
    }

    pub(super) fn retain_image_lifecycle(&mut self) {
        if self.image_status.is_empty() && self.image_notified.is_empty() {
            return;
        }
        if !self.image_status.is_empty() {
            let wanted: HashSet<_> = self.image_requests().into_iter().collect();
            self.image_status.retain(|key, _| wanted.contains(key));
        }
        if self.image_notified.is_empty() {
            return;
        }
        let records = self.input_records.as_deref().unwrap_or_default();
        let identities = crate::protocol::identities(records);
        let alive: HashSet<_> = records
            .iter()
            .zip(identities)
            .filter(|(r, _)| r.tag == tag::IMAGE)
            .map(|(record, identity)| {
                (
                    identity.to_string(),
                    ImageSource {
                        source: record.string(field::IMAGE_SRC).unwrap_or_default().into(),
                        retry_key: record.string(field::IMAGE_RETRY_KEY).unwrap_or("").into(),
                    },
                )
            })
            .collect();
        self.image_notified.retain(|key| alive.contains(key));
    }

    /// Record only the result of a still-wanted source/retry pair.
    pub fn image_completed(
        &mut self,
        resource: ImageSource,
        result: Result<(), crate::scene::image::ImageError>,
    ) {
        if self.image_requests().contains(&resource) {
            if result.is_err() {
                self.note_natural(&resource.source, [0.0; 2]);
            }
            self.image_status.insert(resource, result);
        }
    }

    /// Records a picture's own size; an unsized `<image>` showing it lays out again, with no
    /// View render. Returns whether one does.
    fn note_natural(&mut self, src: &str, size: [f32; 2]) -> bool {
        if self.renderer.natural.get(src) == Some(&size) {
            return false;
        }
        self.renderer.natural.insert(src.to_owned(), size);
        let shown = self
            .input_records
            .as_deref()
            .unwrap_or_default()
            .iter()
            .any(|record| {
                record.tag == tag::IMAGE
                    && [field::IMAGE_SRC, field::IMAGE_PLACEHOLDER]
                        .into_iter()
                        .any(|id| record.string(id) == Some(src))
            });
        self.input_dirty |= shown;
        shown
    }

    /// Called after `presented` reached the screen; newly mounted consumers also receive cached
    /// outcomes. They go to the latest commit's handlers: a page that commits every frame (a
    /// spinner) is always a commit past its last present.
    pub fn dispatch_image_events(
        &mut self,
        presented: crate::session::lifecycle::CommitTicket,
    ) -> Result<bool, String> {
        if presented.get() > self.generation.get() || self.image_status.is_empty() {
            return Ok(false);
        }
        let generation = self.generation;
        let records = self.input_records.as_deref().unwrap_or_default();
        let identities = crate::protocol::identities(records);
        let mut calls = Vec::new();
        for (record, identity) in records
            .iter()
            .zip(identities)
            .filter(|(r, _)| r.tag == tag::IMAGE)
        {
            let resource = ImageSource {
                source: record.string(field::IMAGE_SRC).unwrap_or_default().into(),
                retry_key: record.string(field::IMAGE_RETRY_KEY).unwrap_or("").into(),
            };
            let Some(result) = self.image_status.get(&resource) else {
                continue;
            };
            if self
                .image_notified
                .contains(&(identity.to_string(), resource.clone()))
            {
                continue;
            }
            if let Some(handle) = record
                .fields
                .iter()
                .find(|(id, _)| {
                    *id == if result.is_ok() {
                        field::ON_IMAGE_LOAD
                    } else {
                        field::ON_IMAGE_ERROR
                    }
                })
                .and_then(|(_, value)| value.as_u64())
            {
                let payload = result.as_ref().err().map(|error| error.payload());
                calls.push((identity.to_string(), resource, handle, payload));
            }
        }
        let mut changed = false;
        for (identity, resource, handle, payload) in calls {
            self.image_notified.insert((identity, resource));
            changed |= match payload {
                Some(payload) => self.text_event(generation, handle, &payload)?,
                None => self.event(generation, handle)?,
            };
        }
        Ok(changed)
    }

    pub fn image_sources(&self) -> Vec<String> {
        self.image_sources.iter().cloned().collect()
    }
    pub fn load_image(&mut self, src: &str, bytes: &[u8]) -> Result<bool, String> {
        self.load_image_to(src, bytes, crate::scene::image::Bucket::FULL)
    }
    /// [`Self::load_image`] decoded no larger than `bucket`, as a host decodes for the boxes
    /// the source is drawn in.
    pub fn load_image_to(
        &mut self,
        src: &str,
        bytes: &[u8],
        bucket: crate::scene::image::Bucket,
    ) -> Result<bool, String> {
        if !self.image_sources.contains(src) {
            return Ok(false);
        }
        let bitmap = crate::scene::image::Bitmap::decode_to(bytes, bucket)?;
        Ok(self.bind_image(src, bitmap)?)
    }
    /// The loader still completes and dispatches its events when the display
    /// already used these pixels. Only the redundant redraw can be skipped.
    pub(crate) fn bind_loaded_image(
        &mut self,
        src: &str,
        bitmap: crate::scene::image::Bitmap,
    ) -> Result<bool, crate::scene::image::ImageError> {
        let unchanged = self.images.get(src).is_some_and(|current| {
            current.same_pixels(&bitmap) && current.source_size() == bitmap.source_size()
        });
        let bound = self.bind_image(src, bitmap)?;
        if !bound || !unchanged || self.input_dirty {
            return Ok(bound);
        }
        // A cached picture can have been bound after layout. A consumer without
        // both dimensions still needs another layout at its natural size.
        let needs_layout = self
            .input_records
            .as_deref()
            .unwrap_or_default()
            .iter()
            .any(|r| {
                r.tag == tag::IMAGE
                    && (r.string(field::IMAGE_SRC) == Some(src)
                        || r.string(field::IMAGE_PLACEHOLDER) == Some(src))
                    && (r.number(field::WIDTH).is_none() || r.number(field::HEIGHT).is_none())
            });
        Ok(needs_layout)
    }

    pub(crate) fn bind_image(
        &mut self,
        src: &str,
        bitmap: crate::scene::image::Bitmap,
    ) -> Result<bool, crate::scene::image::ImageError> {
        if !self.image_sources.contains(src) {
            return Ok(false);
        }
        let [width, height] = bitmap.source_size();
        self.note_natural(src, [width as f32, height as f32]);
        // Only painted sources are bound, each decoded to its box. Past the visible budget
        // the source fails (`onError`, placeholder); the process cache only evicts.
        let retained: usize = self
            .images
            .iter()
            .filter(|(key, _)| key.as_str() != src && !is_picture_src(key))
            .map(|(_, image)| image.byte_len())
            .sum();
        if retained + bitmap.byte_len() > crate::protocol::limits::VISIBLE_IMAGE_BYTES {
            return Err(crate::scene::image::ImageError::new(
                crate::scene::image::ImageErrorCode::TooLarge,
                format!(
                    "the page's visible images would pass {} bytes",
                    crate::protocol::limits::VISIBLE_IMAGE_BYTES
                ),
            ));
        }
        self.images.insert(src.to_owned(), bitmap);
        Ok(true)
    }
    /// Binds a `<webview>`'s picture, replacing its last one. A picture is outside the visible
    /// image budget: there is one per web view on the page.
    pub fn bind_web_picture(&mut self, key: &str, bitmap: crate::scene::image::Bitmap) -> bool {
        let src = crate::scene::webview::picture_src(key);
        if !self.image_sources.contains(&src) {
            return false;
        }
        self.images.insert(src, bitmap);
        true
    }
    pub(crate) fn has_image_cache(&self) -> bool {
        self.image_cache.is_some()
    }

    pub(crate) fn set_image_cache(&mut self, cache: ImageCache) {
        self.image_cache = Some(cache);
    }

    /// Binds the shown sources the cache already holds decoded for their boxes, so a page's
    /// first frame draws them; their loads still run and report `onLoad` as usual.
    pub(super) fn bind_cached(
        &mut self,
        wanted: &std::collections::HashSet<String>,
        display: &crate::DisplayList,
    ) {
        let Some(cache) = self.image_cache.clone() else {
            return;
        };
        let missing: Vec<&String> = wanted
            .iter()
            .filter(|src| !self.images.contains_key(*src) && !is_picture_src(src))
            .collect();
        if missing.is_empty() {
            return;
        }
        let buckets = display.image_buckets();
        let mut retained: usize = self
            .images
            .iter()
            .filter(|(key, _)| !is_picture_src(key))
            .map(|(_, image)| image.byte_len())
            .sum();
        for src in missing {
            let bucket = buckets
                .get(src)
                .copied()
                .unwrap_or(crate::scene::image::Bucket::FULL);
            let Some(bitmap) = cache(src, bucket) else {
                continue;
            };
            if retained + bitmap.byte_len() > crate::protocol::limits::VISIBLE_IMAGE_BYTES {
                continue;
            }
            retained += bitmap.byte_len();
            let [width, height] = bitmap.source_size();
            self.note_natural(src, [width as f32, height as f32]);
            self.images.insert(src.clone(), bitmap);
        }
    }

    pub(super) fn commit_images(&mut self, wanted: std::collections::HashSet<String>) {
        self.images.retain(|src, _| wanted.contains(src));
        self.renderer.natural.retain(|src, _| wanted.contains(src));
        self.image_sources = wanted;
        self.retain_image_lifecycle();
    }
}

/// Decoded pixels by source and box, shared by the pages of one app session.
pub(crate) type ImageCache = std::sync::Arc<
    dyn Fn(&str, crate::scene::image::Bucket) -> Option<crate::scene::image::Bitmap> + Send + Sync,
>;
