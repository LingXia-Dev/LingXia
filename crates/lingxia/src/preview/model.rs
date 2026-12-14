//! One preview session's rules: which item shows, what an item's end or failure does, and how the
//! session ends. No surface, no clock: the presenter acts on the [`Step`] each event returns.
use lingxia_platform::traits::media_interaction::{
    MediaKind, MediaObjectFit, PreviewMediaAdvance, PreviewMediaItem,
};

/// How a session ended, as the platform protocol names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum End {
    /// The person closed it.
    Manual,
    /// The last item of a `next` run ended.
    Completed,
    /// Something else took its place: `signal`, a newer preview, the window going.
    Interrupted,
    /// Nothing could be shown.
    Error,
}

impl End {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Completed => "completed",
            Self::Interrupted => "interrupted",
            Self::Error => "error",
        }
    }
}

/// What the presenter does after an event.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Nothing,
    /// The page shows a new state: another item, or the same one from its start.
    Show,
    End(End),
}

pub(crate) struct Model {
    items: Vec<PreviewMediaItem>,
    advance: PreviewMediaAdvance,
    show_index: bool,
    index: usize,
    /// Bumped whenever the item in view starts again: a stale timer or report sees it changed.
    epoch: u64,
    /// Items that failed in a row since one showed or the person moved.
    failed: usize,
    shown_any: bool,
}

impl Model {
    /// `items` is not empty: Logic refuses an empty preview.
    pub(crate) fn new(
        items: Vec<PreviewMediaItem>,
        start: i32,
        advance: PreviewMediaAdvance,
        show_index: bool,
    ) -> Self {
        let last = items.len().saturating_sub(1);
        Self {
            index: (start.max(0) as usize).min(last),
            items,
            advance,
            show_index,
            epoch: 0,
            failed: 0,
            shown_any: false,
        }
    }

    pub(crate) fn index(&self) -> usize {
        self.index
    }

    pub(crate) fn epoch(&self) -> u64 {
        self.epoch
    }

    pub(crate) fn item(&self, index: usize) -> Option<&PreviewMediaItem> {
        self.items.get(index)
    }

    /// How long the item in view shows before it ends by itself, once it has loaded.
    pub(crate) fn timer_ms(&self) -> Option<u64> {
        if self.advance == PreviewMediaAdvance::Manual {
            return None;
        }
        self.items[self.index].duration_ms.filter(|ms| *ms > 0)
    }

    /// The person moved to `index`.
    pub(crate) fn go(&mut self, index: usize) -> Step {
        if index >= self.items.len() || index == self.index {
            return Step::Nothing;
        }
        self.failed = 0;
        self.move_to(index);
        Step::Show
    }

    /// The item in view showed.
    pub(crate) fn loaded(&mut self) {
        self.shown_any = true;
        self.failed = 0;
    }

    /// The item in view ended: its video finished, or its duration ran out.
    pub(crate) fn ended(&mut self) -> Step {
        let count = self.items.len();
        match self.advance {
            PreviewMediaAdvance::Manual => Step::Nothing,
            PreviewMediaAdvance::Next if self.index + 1 >= count => Step::End(End::Completed),
            PreviewMediaAdvance::Next => {
                self.move_to(self.index + 1);
                Step::Show
            }
            PreviewMediaAdvance::Loop => {
                self.move_to((self.index + 1) % count);
                Step::Show
            }
        }
    }

    /// The item in view could not load or play: move on, or end when nothing can show.
    pub(crate) fn failed(&mut self) -> Step {
        let count = self.items.len();
        self.failed += 1;
        match self.advance {
            PreviewMediaAdvance::Manual if self.shown_any => Step::Nothing,
            PreviewMediaAdvance::Manual => Step::End(End::Error),
            PreviewMediaAdvance::Loop if self.failed >= count => Step::End(End::Error),
            PreviewMediaAdvance::Next if self.index + 1 >= count => Step::End(if self.shown_any {
                End::Completed
            } else {
                End::Error
            }),
            PreviewMediaAdvance::Next | PreviewMediaAdvance::Loop => {
                self.move_to((self.index + 1) % count);
                Step::Show
            }
        }
    }

    fn move_to(&mut self, index: usize) {
        self.index = index;
        self.epoch += 1;
    }

    /// The page's `data`; `source(index)` names an item as the page loads it.
    pub(crate) fn data(
        &self,
        session: u64,
        labels: &serde_json::Value,
        source: impl Fn(usize) -> String,
    ) -> serde_json::Value {
        let items: Vec<_> = (self.items.iter().enumerate())
            .map(|(index, item)| {
                serde_json::json!({
                    "src": source(index),
                    "kind": if is_video(item) { "video" } else { "image" },
                    "rotation": item.rotate.unwrap_or(0),
                    "fit": match item.object_fit {
                        Some(MediaObjectFit::Cover) => "cover",
                        Some(MediaObjectFit::Fill) => "fill",
                        _ => "contain",
                    },
                })
            })
            .collect();
        // One looping video with no duration loops in its player, without a gap.
        let loop_one = self.advance == PreviewMediaAdvance::Loop
            && self.items.len() == 1
            && self.timer_ms().is_none();
        serde_json::json!({
            "session": session,
            "items": items,
            "index": self.index,
            "epoch": self.epoch,
            "showIndex": self.show_index,
            "loopOne": loop_one,
            "labels": labels,
        })
    }
}

pub(crate) fn is_video(item: &PreviewMediaItem) -> bool {
    match item.media_type {
        MediaKind::Video => true,
        MediaKind::Image => false,
        MediaKind::Unknown => {
            let bare = item.path.split(['?', '#']).next().unwrap_or_default();
            let extension = bare
                .rsplit_once('.')
                .map(|(_, ext)| ext.to_ascii_lowercase());
            matches!(
                extension.as_deref(),
                Some("mp4" | "m4v" | "mov" | "webm" | "mkv" | "avi" | "m3u8" | "3gp")
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: MediaKind, duration_ms: Option<u64>) -> PreviewMediaItem {
        PreviewMediaItem {
            path: "/tmp/a".into(),
            media_type: kind,
            rotate: None,
            object_fit: None,
            duration_ms,
        }
    }

    fn images(count: usize) -> Vec<PreviewMediaItem> {
        (0..count)
            .map(|_| item(MediaKind::Image, Some(1000)))
            .collect()
    }

    #[test]
    fn a_start_past_either_end_shows_the_nearest_item() {
        assert_eq!(
            Model::new(images(3), -4, PreviewMediaAdvance::Manual, true).index(),
            0
        );
        assert_eq!(
            Model::new(images(3), 9, PreviewMediaAdvance::Manual, true).index(),
            2
        );
    }

    #[test]
    fn next_moves_on_and_completes_after_the_last() {
        let mut model = Model::new(images(2), 0, PreviewMediaAdvance::Next, true);
        model.loaded();
        assert_eq!(model.ended(), Step::Show);
        assert_eq!(model.index(), 1);
        assert_eq!(model.ended(), Step::End(End::Completed));
    }

    #[test]
    fn loop_wraps_and_wait_stays() {
        let mut model = Model::new(images(2), 1, PreviewMediaAdvance::Loop, true);
        assert_eq!(model.ended(), Step::Show);
        assert_eq!(model.index(), 0);
        let mut model = Model::new(images(2), 0, PreviewMediaAdvance::Manual, true);
        assert_eq!(model.ended(), Step::Nothing);
        assert_eq!(model.timer_ms(), None);
    }

    #[test]
    fn a_single_looping_item_starts_again() {
        let mut model = Model::new(images(1), 0, PreviewMediaAdvance::Loop, true);
        let epoch = model.epoch();
        assert_eq!(model.ended(), Step::Show);
        assert_eq!((model.index(), model.epoch()), (0, epoch + 1));
    }

    #[test]
    fn a_failure_skips_ahead_and_ends_when_nothing_can_show() {
        let mut model = Model::new(images(2), 0, PreviewMediaAdvance::Loop, true);
        assert_eq!(model.failed(), Step::Show);
        assert_eq!(model.failed(), Step::End(End::Error));

        let mut model = Model::new(images(2), 0, PreviewMediaAdvance::Next, true);
        model.loaded();
        assert_eq!(model.ended(), Step::Show);
        assert_eq!(model.failed(), Step::End(End::Completed));

        let mut model = Model::new(images(1), 0, PreviewMediaAdvance::Manual, true);
        assert_eq!(model.failed(), Step::End(End::Error));
        let mut model = Model::new(images(2), 0, PreviewMediaAdvance::Manual, true);
        model.loaded();
        assert_eq!(model.go(1), Step::Show);
        assert_eq!(model.failed(), Step::Nothing);
    }

    #[test]
    fn one_video_without_a_duration_loops_in_its_player() {
        let model = Model::new(
            vec![item(MediaKind::Video, None)],
            0,
            PreviewMediaAdvance::Loop,
            true,
        );
        let data = model.data(7, &serde_json::Value::Null, |i| format!("s{i}"));
        assert_eq!(data["loopOne"], true);
        assert_eq!(data["items"][0]["kind"], "video");
    }
}
