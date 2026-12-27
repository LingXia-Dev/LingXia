//! `<video>` events and commands: player states become the page's typed events, and its
//! handles' commands reach the players.
use super::ViewSession;
use crate::engine::{JSContext, JSFunc};
use crate::protocol::{field, tag};
use crate::scene::video::{Status, VideoOp};

/// `__lingxiaVideoCommand(player, op, value)`: `""` once applied, else the error message.
/// `__lingxiaVideoMediaKey(player, name, repeat)`: a media key on the full-screen player.
/// `__lingxiaVideoOrientation(orientation)`: what the full-screen layer asks of the window:
/// `""` for nothing, `"free"` for full screen without a lock.
pub(super) fn install(
    context: &JSContext,
    scope: u64,
    presentation: impl Fn(crate::scene::video::Presentation) + 'static,
) -> Result<(), String> {
    let request =
        JSFunc::new(
            context,
            move |text: String| match crate::scene::video::Presentation::parse(&text) {
                Some(value) => {
                    presentation(value);
                    String::new()
                }
                None => format!("VIEW_VIDEO: unknown orientation {text}"),
            },
        )
        .map_err(|e| e.to_string())?;
    context
        .global()
        .set("__lingxiaVideoOrientation", request)
        .map_err(|e| e.to_string())?;
    let command = JSFunc::new(
        context,
        move |player: String, op: String, value: f64, text: String| {
            let Some(op) = VideoOp::parse(&op, value, &text) else {
                return format!("VIDEO_SOURCE: unknown command {op}");
            };
            let key = crate::scene::video::key(scope, &player);
            match crate::renderer::video_command(&key, op) {
                Ok(()) => String::new(),
                Err(error) => {
                    log::warn!(target: "lingxia_view", "video {key}: command refused: {}", error.message);
                    error.message
                }
            }
        },
    )
    .map_err(|e| e.to_string())?;
    context
        .global()
        .set("__lingxiaVideoCommand", command)
        .map_err(|e| e.to_string())?;
    let media_key = JSFunc::new(
        context,
        move |player: String, name: String, repeat: bool| {
            crate::renderer::video::media_key(
                &crate::scene::video::key(scope, &player),
                &name,
                repeat,
            ) == crate::renderer::video::MediaKeyOutcome::Taken
        },
    )
    .map_err(|e| e.to_string())?;
    context
        .global()
        .set("__lingxiaVideoMediaKey", media_key)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// The events between two states of one player, in the order a viewer sees them.
fn events(before: &Status, now: &Status, metadata: bool) -> Vec<serde_json::Value> {
    use serde_json::json;
    let mut out = Vec::new();
    if metadata && let Some(duration) = now.duration {
        out.push(
            json!({"type": "loadedmetadata", "duration": duration, "videoWidth": now.video_width,
            "videoHeight": now.video_height, "live": now.live}),
        );
    }
    if before.error.is_none() && now.error.is_some() {
        out.push(json!({"type": "error"}));
    }
    if !now.paused && (before.paused || now.seeks.replays > before.seeks.replays) {
        out.push(json!({"type": "play"}));
    }
    // Fires when the frames on screen change rendition, not when a switch is asked for.
    let mode = before.quality != now.quality && (now.quality == "auto" || now.quality == now.shown);
    if before.load_state == "ready" && !now.shown.is_empty() && (before.shown != now.shown || mode)
    {
        out.push(
            json!({"type": "qualitychange", "quality": now.shown, "auto": now.quality == "auto"}),
        );
    }
    let moving = |s: &Status| !s.paused && !s.buffering && s.load_state == "ready";
    if !now.buffering && moving(now) && !moving(before) {
        out.push(json!({"type": "playing"}));
    }
    if !before.buffering && now.buffering && !now.paused {
        out.push(json!({"type": "waiting"}));
    }
    // Each at the place it landed: the clock may be past the last, or on the way to another.
    let places = now.seeks.since(&before.seeks);
    for place in places {
        out.push(json!({"type": "timeupdate", "currentTime": place}));
        out.push(json!({"type": "seeked", "currentTime": place}));
    }
    let told = places.last().copied();
    let moved = (now.current_time - told.unwrap_or(before.current_time)).abs() >= 0.25
        || (now.ended && !before.ended && told != Some(now.current_time));
    // On the way the clock already reads as the target, where nothing has been shown.
    if moved && !now.seeking {
        out.push(json!({"type": "timeupdate", "currentTime": now.current_time}));
    }
    if !before.paused && now.paused {
        let reason = if now.parked { "parked" } else { "api" };
        out.push(json!({"type": "pause", "reason": reason}));
    }
    // A seek from its end to its end ends it anew.
    if now.ended && (!before.ended || told.is_some()) {
        out.push(json!({"type": "ended"}));
    }
    if before.playback_rate != now.playback_rate {
        out.push(json!({"type": "ratechange", "playbackRate": now.playback_rate}));
    }
    if before.volume != now.volume || before.muted != now.muted {
        out.push(json!({"type": "volumechange", "volume": now.volume, "muted": now.muted}));
    }
    out
}

impl ViewSession {
    /// Players whose state moved since it was last reported get their views' events; true when
    /// a handler ran or a poster must give way to the first frame. They go to the latest commit's
    /// handlers: a page that commits every frame (a spinner) is always a commit past its last
    /// present.
    pub fn dispatch_video_events(&mut self, hold_time: bool) -> Result<bool, String> {
        let generation = self.generation;
        let records = self.input_records.clone().unwrap_or_default();
        let mut statuses = std::collections::HashMap::new();
        let mut views = Vec::new();
        let mut repaint = false;
        for record in records.iter().filter(|r| r.tag == tag::VIDEO) {
            let key = self
                .renderer
                .videos
                .key(record.string(field::VIDEO_PLAYER).unwrap_or_default());
            let Some((load, now)) = crate::renderer::video_status(&key) else {
                continue;
            };
            let (reported, before) = self.video_reported.get(&key).cloned().unwrap_or_default();
            let metadata = load != reported && now.duration.is_some();
            if !metadata && (before == now || (hold_time && time_only(&before, &now))) {
                continue;
            }
            // A poster, or a layer's cleared box, gives way to the first frame in a new scene.
            repaint |= (record.string(field::VIDEO_POSTER).is_some()
                || crate::renderer::video_on_layer(&key))
                && (before.load_state == "ready") != (now.load_state == "ready");
            if let Some(handle) = record
                .fields
                .iter()
                .find(|(id, _)| *id == field::ON_VIDEO_EVENT)
                .and_then(|(_, value)| value.as_u64())
            {
                views.push((key.clone(), handle));
            }
            let reported = if metadata { load } else { reported };
            statuses.insert(key, (before, now, metadata, reported));
        }
        let mut changed = repaint;
        for (key, handle) in views {
            let (before, now, metadata, _) = &statuses[&key];
            let payload = serde_json::json!({"status": now, "events": events(before, now, *metadata), "timeStamp": self.event_time()});
            changed |= self.text_event(generation, handle, &payload.to_string())?;
        }
        for (key, (_, now, _, reported)) in statuses {
            self.video_reported.insert(key, (reported, now));
        }
        Ok(changed)
    }
}

impl ViewSession {
    pub(crate) fn video_scope(&self) -> u64 {
        self.renderer.videos.scope()
    }
}

/// Only playback time moved: nothing a reader acts on besides a time label.
fn time_only(before: &Status, now: &Status) -> bool {
    let mut held = now.clone();
    held.current_time = before.current_time;
    held.buffered_ahead = before.buffered_ahead;
    held == *before
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_metadata_can_arrive_before_the_first_picture() {
        let live = Status {
            duration: Some(f64::INFINITY),
            live: true,
            ..Status::default()
        };
        let heard = events(&Status::default(), &live, true);
        assert_eq!(
            heard,
            [serde_json::json!({
                "type": "loadedmetadata", "duration": null, "live": true,
                "videoWidth": 0, "videoHeight": 0
            })]
        );
    }

    #[test]
    fn a_player_reports_metadata_then_play_then_ended() {
        let empty = Status::default();
        let ready = Status {
            load_state: "ready",
            duration: Some(6.0),
            paused: false,
            ..Status::default()
        };
        let kinds = |events: Vec<serde_json::Value>| {
            events
                .into_iter()
                .map(|e| e["type"].as_str().unwrap().to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            kinds(events(&empty, &ready, true)),
            ["loadedmetadata", "play", "playing"]
        );
        let ended = Status {
            current_time: 6.0,
            paused: true,
            ended: true,
            ..ready.clone()
        };
        assert_eq!(
            kinds(events(&ready, &ended, false)),
            ["timeupdate", "pause", "ended"]
        );
        let mut replay = ready.clone();
        replay.seeks.replays += 1;
        assert_eq!(
            kinds(events(&ended, &replay, false)),
            ["play", "playing", "timeupdate"]
        );
        assert_eq!(kinds(events(&ready, &replay, false)), ["play"]);
        assert!(events(&replay, &replay, false).is_empty());
        let failed = Status {
            error: Some(crate::scene::video::VideoError::new(
                "VIDEO_NOT_FOUND",
                "clip.mp4",
            )),
            ..empty.clone()
        };
        assert_eq!(kinds(events(&empty, &failed, false)), ["error"]);
    }

    #[test]
    fn a_finished_seek_tells_its_time_and_then_that_it_is_over() {
        use crate::scene::video::Seeks;
        let kinds = |before: &Status, now: &Status| {
            events(before, now, false)
                .iter()
                .map(|e| {
                    (
                        e["type"].as_str().unwrap().to_owned(),
                        e["currentTime"].as_f64(),
                    )
                })
                .collect::<Vec<_>>()
        };
        let told = |kind: &str, at: f64| (kind.to_owned(), Some(at));
        let seeks = |places: &[f64]| {
            let mut seeks = Seeks::default();
            places.iter().for_each(|at| seeks.finish(*at));
            seeks
        };
        let paused = Status {
            load_state: "ready",
            duration: Some(6.0),
            current_time: 2.0,
            ..Status::default()
        };
        // Too short for a report in between, and by less than a time step.
        let landed = Status {
            current_time: 2.1,
            seeks: seeks(&[2.1]),
            ..paused.clone()
        };
        assert_eq!(
            kinds(&paused, &landed),
            [told("timeupdate", 2.1), told("seeked", 2.1)]
        );
        assert!(
            !time_only(&paused, &landed),
            "a scroll does not hold it back"
        );
        // Two landed, and the clock is on the way to a third.
        let scrubbed = Status {
            current_time: 5.0,
            seeking: true,
            seeks: seeks(&[3.0, 4.0]),
            ..paused.clone()
        };
        assert_eq!(
            kinds(&paused, &scrubbed),
            [
                told("timeupdate", 3.0),
                told("seeked", 3.0),
                told("timeupdate", 4.0),
                told("seeked", 4.0)
            ],
            "no time from a place not reached"
        );
        let playing = Status {
            paused: false,
            ..paused
        };
        let at_end = Status {
            current_time: 6.0,
            paused: true,
            ended: true,
            seeks: seeks(&[6.0]),
            ..playing.clone()
        };
        let order: Vec<_> = kinds(&playing, &at_end).into_iter().map(|e| e.0).collect();
        assert_eq!(order, ["timeupdate", "seeked", "pause", "ended"]);
        let again = Status {
            seeks: seeks(&[6.0, 6.0]),
            ..at_end.clone()
        };
        let order: Vec<_> = kinds(&at_end, &again).into_iter().map(|e| e.0).collect();
        assert_eq!(order, ["timeupdate", "seeked", "ended"]);
        assert!(kinds(&again, &again).is_empty());
    }

    #[test]
    fn a_quality_change_reports_the_label_that_shows() {
        let ready = Status {
            load_state: "ready",
            shown: "720p".into(),
            ..Status::default()
        };
        let pinned = Status {
            quality: "360p".into(),
            ..ready.clone()
        };
        assert!(events(&ready, &pinned, false).is_empty());
        let shows = Status {
            shown: "360p".into(),
            ..pinned.clone()
        };
        let change = &events(&pinned, &shows, false)[0];
        assert_eq!(
            (&change["quality"], &change["auto"]),
            (&"360p".into(), &false.into())
        );
        let loading = Status {
            load_state: "loading",
            ..Status::default()
        };
        assert!(
            events(&loading, &ready, false)
                .iter()
                .all(|e| e["type"] != "qualitychange")
        );
    }

    #[test]
    fn sources_need_unique_labels_other_than_auto() {
        use crate::scene::video::variants;
        let two = r#"[{"src":"a.mp4","label":"360p"},{"src":"b.mp4","label":"720p"}]"#;
        assert_eq!(variants(&crate::test_value(two)).unwrap().len(), 2);
        assert!(
            variants(&crate::test_value(
                r#"[{"src":"a.mp4","label":"x"},{"src":"b.mp4","label":"x"}]"#
            ))
            .is_none()
        );
        assert!(variants(&crate::test_value(r#"[{"src":"a.mp4","label":"auto"}]"#)).is_none());
        assert!(variants(&crate::test_value("[]")).is_none());
    }

    #[test]
    fn a_park_pauses_with_its_reason_and_its_return_plays() {
        let playing = Status {
            load_state: "ready",
            paused: false,
            ..Status::default()
        };
        let parked = Status {
            paused: true,
            parked: true,
            ..playing.clone()
        };
        let pause = events(&playing, &parked, false);
        assert_eq!(pause.len(), 1);
        assert_eq!(pause[0]["reason"], "parked");
        assert_eq!(events(&parked, &playing, false)[0]["type"], "play");
        let paused = Status {
            paused: true,
            ..playing.clone()
        };
        assert_eq!(events(&playing, &paused, false)[0]["reason"], "api");
    }

    #[test]
    fn a_scroll_holds_back_time_but_not_a_pause() {
        let playing = Status {
            load_state: "ready",
            paused: false,
            current_time: 1.0,
            ..Status::default()
        };
        let later = Status {
            current_time: 1.5,
            buffered_ahead: 3.0,
            ..playing.clone()
        };
        assert!(time_only(&playing, &later));
        let paused = Status {
            paused: true,
            ..later
        };
        assert!(!time_only(&playing, &paused));
    }
}
