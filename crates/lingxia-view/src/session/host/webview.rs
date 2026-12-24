//! `<webview>` host coordination: mount reconciliation, readiness hole-punch triggers,
//! per-frame message coalescing + 64-entry FIFO queue, and web-initiated full-screen sync.
use super::{Guard, Inner, ViewHost};
use crate::platform::PlatformAdapter;
use crate::protocol::limits::{WEB_MESSAGE_BYTES, WEB_MESSAGE_QUEUE};
use crate::scene::webview::{
    WebViewCommand, WebViewFailure, WebViewInbound, WebViewMount, WebViewReport, WebViewStatus,
    is_ready_key, make_key, mount_of,
};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long a capture waits for the web views' pictures before it reports them.
const PICTURE_WAIT: Duration = Duration::from_secs(3);
const SOFTWARE_PICTURE_WAIT: Duration = Duration::from_secs(10);

fn picture_wait() -> Duration {
    if crate::renderer::is_software_gpu() {
        SOFTWARE_PICTURE_WAIT
    } else {
        PICTURE_WAIT
    }
}

#[derive(Default)]
struct Mailbox {
    queued: VecDeque<(String, String)>,
    coalesced: Option<(String, String)>,
    lifecycle: Vec<serde_json::Value>,
}

impl Mailbox {
    /// A coalesced message waiting when a queued one arrives was sent first: it moves into the
    /// queue ahead of it, so a drag's last move cannot land after the end that follows it.
    fn post(&mut self, json: String, origin: String, queued: bool) {
        if !queued {
            self.coalesced = Some((json, origin));
            return;
        }
        let earlier = self.coalesced.take();
        for message in earlier.into_iter().chain([(json, origin)]) {
            if self.queued.len() >= WEB_MESSAGE_QUEUE {
                self.queued.pop_front();
                if self.lifecycle.len() < WEB_MESSAGE_QUEUE {
                    self.lifecycle.push(WebViewFailure::MessageDropped.event(format!(
                        "queued message limit ({WEB_MESSAGE_QUEUE}) exceeded; oldest message dropped"
                    )));
                }
            }
            self.queued.push_back(message);
        }
    }

    fn is_empty(&self) -> bool {
        self.queued.is_empty() && self.coalesced.is_none() && self.lifecycle.is_empty()
    }

    fn drain(&mut self) -> Vec<serde_json::Value> {
        let mut out = Vec::with_capacity(
            self.queued.len() + usize::from(self.coalesced.is_some()) + self.lifecycle.len(),
        );
        for (json, origin) in self.queued.drain(..) {
            out.push(serde_json::json!({
                "type": "message",
                "json": json,
                "origin": origin,
            }));
        }
        if let Some((json, origin)) = self.coalesced.take() {
            out.push(serde_json::json!({
                "type": "message",
                "json": json,
                "origin": origin,
            }));
        }
        out.append(&mut self.lifecycle);
        out
    }
}

#[derive(Default)]
pub(super) struct WebViewState {
    pub(super) scope: Option<u64>,
    pending_ready: BTreeMap<String, bool>,
    mailboxes: BTreeMap<String, Mailbox>,
    /// The number of the newest report taken from each web view.
    reported: HashMap<String, u64>,
    /// Boxes that stay empty: the `src` that failed or ended there.
    left_empty: HashMap<String, String>,
    native_fullscreen: HashSet<String>,
    awaiting_fullscreen: HashSet<String>,
    last_mounts: Vec<WebViewMount>,
    /// The web views the last frame's scene degraded, picture or not.
    degraded: HashSet<String>,
    /// When each web view's latest picture was bound.
    pictured: HashMap<String, Instant>,
    /// The last presented frame.
    presented: Option<Instant>,
    /// A capture's request for pictures: when, and of which web views.
    capture_ask: Option<(Instant, Vec<String>)>,
}

impl WebViewState {
    fn needs_capture(&self, id: &str, degraded: bool) -> bool {
        // During motion the displayed picture is authoritative. The hidden
        // native view may no longer produce a fresh preview.
        !degraded
            || !self
                .pictured
                .get(id)
                .is_some_and(|at| self.presented.is_some_and(|shown| shown > *at))
    }

    pub(super) fn reset(&mut self) {
        if let Some(scope) = self.scope {
            crate::scene::webview::forget_scope(scope);
        }
        self.pending_ready.clear();
        self.mailboxes.clear();
        self.reported.clear();
        self.left_empty.clear();
        self.native_fullscreen.clear();
        self.awaiting_fullscreen.clear();
        self.last_mounts.clear();
        self.degraded.clear();
        self.pictured.clear();
        self.capture_ask = None;
    }

    pub(super) fn set_scope(&mut self, scope: u64) -> bool {
        self.scope = Some(scope);
        let mut changed = false;
        for (web_id, ready) in std::mem::take(&mut self.pending_ready) {
            changed |= crate::scene::webview::set_ready(scope, &web_id, ready);
        }
        changed
    }

    /// Nothing more will be drawn in this box, so a capture waits for nothing.
    fn stays_empty(&self, mount: &WebViewMount) -> bool {
        let address = |src: &str| src.split('#').next().map(str::to_owned);
        self.left_empty
            .get(&mount.web_id)
            .is_some_and(|src| address(src) == address(&mount.src))
    }

    fn has_pending_events(&self) -> bool {
        self.mailboxes
            .values()
            .any(|box_state| !box_state.is_empty())
    }
}

impl<A: PlatformAdapter> ViewHost<A> {
    /// Delivers an inbound event or readiness update from embedded WebView `web_id`.
    /// Safe to call from any thread.
    pub fn webview_event(&self, web_id: String, event: WebViewInbound) {
        let inner = self.inner.clone();
        self.inner
            .adapter
            .post(Box::new(move || inner.on_webview_event(web_id, event)));
    }

    /// Tells the page that nothing can be shown in any of `mounts`. Safe to call from any thread.
    pub fn refuse_webviews(&self, mounts: &[WebViewMount], failure: WebViewFailure, message: &str) {
        for mount in mounts {
            let report = WebViewReport::failed(mount.src.as_str(), failure, message);
            self.webview_event(mount.web_id.clone(), WebViewInbound::State(report));
            let message = message.to_owned();
            self.webview_event(
                mount.web_id.clone(),
                WebViewInbound::Error { failure, message },
            );
        }
    }

    /// A PNG picture of `web_id`, asked for with
    /// [`crate::platform::HostEvents::picture_webviews`]. Safe to call from any thread.
    pub fn webview_picture(&self, web_id: String, png: Vec<u8>) {
        let inner = self.inner.clone();
        super::decode::decode(
            png,
            crate::scene::image::Bucket::FULL,
            || true,
            move |bitmap| {
                let host = inner.clone();
                inner
                    .adapter
                    .post(Box::new(move || host.bind_webview_picture(web_id, bitmap)));
            },
        );
    }

    /// [`Self::webview_picture`] as premultiplied RGBA rows, `width` × `height`, which a
    /// platform holding the bitmap decoded hands over without encoding it. Any thread.
    pub fn webview_picture_rows(&self, web_id: String, width: u16, height: u16, rgba: Vec<u8>) {
        if rgba.len() != usize::from(width) * usize::from(height) * 4 {
            return;
        }
        let bitmap = crate::scene::image::Bitmap::from_premultiplied(width, height, rgba);
        let host = self.inner.clone();
        self.inner.adapter.post(Box::new(move || {
            host.bind_webview_picture(web_id, Ok(bitmap))
        }));
    }

    /// Main thread, before an automation capture: live web views need a fresh presented
    /// picture. A box already drawing a picture uses the one on screen.
    /// A `webview not drawn:` error names the web views that have not drawn yet;
    /// `allow_not_ready` captures those as their box's background.
    pub fn prepare_web_capture(&self, allow_not_ready: bool) -> Result<(), String> {
        self.web_capture(allow_not_ready, true)
    }

    /// Before a capture that shows web views as the screen does (Android's web textures,
    /// Harmony's composited snapshot): `webview not drawn:` while a shown `<webview>` has
    /// not drawn, unless `allow_not_ready` takes its box's background, as the screen shows it.
    pub fn web_capture_ready(&self, allow_not_ready: bool) -> Result<(), String> {
        self.web_capture(allow_not_ready, false)
    }

    fn web_capture(&self, allow_not_ready: bool, pictures: bool) -> Result<(), String> {
        let inner = &self.inner;
        let mut main = inner.main();
        let Some(scope) = main.webviews.scope else {
            return Ok(());
        };
        let shown: Vec<&WebViewMount> = main
            .webviews
            .last_mounts
            .iter()
            .filter(|m| m.visible_bounds[2] > 0.0 && m.visible_bounds[3] > 0.0)
            .filter(|m| !main.webviews.stays_empty(m))
            .collect();
        let (ready, loading): (Vec<&WebViewMount>, Vec<&WebViewMount>) = shown
            .into_iter()
            .partition(|m| is_ready_key(&make_key(scope, &m.web_id)));
        let not_ready = |ids: Vec<&str>| {
            format!(
                "webview not drawn: <webview> {} has not drawn its content yet; wait for it, or capture with allowNotReady",
                ids.join(", ")
            )
        };
        if !allow_not_ready && !loading.is_empty() {
            return Err(not_ready(
                loading.iter().map(|m| m.web_id.as_str()).collect(),
            ));
        }
        if !pictures {
            return Ok(());
        }
        let ids: Vec<String> = ready
            .iter()
            .filter(|m| main.webviews.needs_capture(&m.web_id, m.degraded))
            .map(|m| m.web_id.clone())
            .collect();
        if ids.is_empty() {
            main.webviews.capture_ask = None;
            return Ok(());
        }
        let wait = picture_wait();
        let now = Instant::now();
        let asked = match &main.webviews.capture_ask {
            Some((at, asked)) if *asked == ids && now.duration_since(*at) < wait * 2 => *at,
            _ => {
                main.webviews.capture_ask = Some((now, ids.clone()));
                let scale = main.snapshot.as_ref().map_or(1.0, |s| s.scale);
                drop(main);
                inner.adapter.picture_webviews(&ids, scale);
                return Err(format!(
                    "webview not drawn: picturing <webview> {}",
                    ids.join(", ")
                ));
            }
        };
        let presented = main.webviews.presented;
        let missing: Vec<&str> =
            ids.iter()
                .filter(|id| {
                    !main.webviews.pictured.get(*id).is_some_and(|at| {
                        *at >= asked && presented.is_some_and(|shown| shown > *at)
                    })
                })
                .map(String::as_str)
                .collect();
        if missing.is_empty() {
            main.webviews.capture_ask = None;
            return Ok(());
        }
        if now.duration_since(asked) < wait {
            return Err(format!(
                "webview not drawn: picturing <webview> {}",
                missing.join(", ")
            ));
        }
        if allow_not_ready {
            main.webviews.capture_ask = None;
            return Ok(());
        }
        Err(not_ready(missing))
    }

    /// The live `<webview>` mount owning a pointer down at device-pixel `point_px`, or `None`
    /// when a View control, touch band, dialog, or clip claims or excludes the point.
    pub fn webview_at(&self, point_px: [f32; 2]) -> Option<WebViewMount> {
        let main = self.inner.main();
        if main.disposed || main.interaction.inert() {
            return None;
        }
        let snapshot = main.snapshot.as_ref()?;
        let scale = snapshot.scale.max(f32::MIN_POSITIVE);
        let logical = [point_px[0] / scale, point_px[1] / scale];
        let minimum = main.interaction.touch_target();
        let (_, node) = snapshot.frame.webview_at(logical, minimum)?;
        shown_mount(node)
    }

    /// Same as [`Self::webview_at`], taking logical surface coordinates directly (e.g. UIKit `hitTest`).
    pub fn webview_at_logical(&self, point: [f32; 2]) -> Option<WebViewMount> {
        let main = self.inner.main();
        if main.disposed || main.interaction.inert() {
            return None;
        }
        let snapshot = main.snapshot.as_ref()?;
        let minimum = main.interaction.touch_target();
        let (_, node) = snapshot.frame.webview_at(point, minimum)?;
        shown_mount(node)
    }
}

/// A hidden view under an empty box takes no touch.
fn shown_mount(node: &crate::scene::node::NodeSnapshot) -> Option<WebViewMount> {
    mount_of(node).filter(|mount| is_ready_key(&make_key(mount.scope, &mount.web_id)))
}

impl<A: PlatformAdapter> Inner<A> {
    fn bind_webview_picture(
        self: &Arc<Self>,
        web_id: String,
        bitmap: Result<crate::scene::image::Bitmap, crate::scene::image::ImageError>,
    ) {
        let bitmap = match bitmap {
            Ok(bitmap) => bitmap,
            Err(error) => {
                self.adapter.warn(&format!(
                    "VIEW_WEBVIEW: picture of {web_id} failed: {error}"
                ));
                return;
            }
        };
        let Some(scope) = ({
            let main = self.main();
            if main.disposed {
                None
            } else {
                main.webviews.scope
            }
        }) else {
            return;
        };
        let key = make_key(scope, &web_id);
        // Of a document that left the screen meanwhile.
        if !is_ready_key(&key) {
            return;
        }
        self.work(
            Guard::Page(self.lifecycle.page()),
            move |_, session| Ok(session.bind_web_picture(&key, bitmap)),
            move |inner, result| {
                if !matches!(result, Some(Ok(true))) {
                    return;
                }
                {
                    let mut main = inner.main();
                    if main.disposed {
                        return;
                    }
                    main.webviews.pictured.insert(web_id, Instant::now());
                    main.drop_prepared();
                    main.drop_ahead();
                    main.pending = true;
                }
                inner.schedule();
            },
        );
    }

    /// Asks the platform for pictures of `web_ids` at the presented frame's scale.
    fn picture(self: &Arc<Self>, web_ids: Vec<String>) {
        if web_ids.is_empty() {
            return;
        }
        let scale = self.main().snapshot.as_ref().map_or(1.0, |s| s.scale);
        self.adapter.picture_webviews(&web_ids, scale);
    }

    /// Worker, after a job: what the page asked of its `<webview>`s goes to the platform.
    pub(super) fn webview_commands(self: &Arc<Self>, commands: Vec<(String, WebViewCommand)>) {
        if commands.is_empty() {
            return;
        }
        let inner = self.clone();
        self.adapter.post(Box::new(move || {
            if inner.main().disposed {
                return;
            }
            for (web_id, command) in commands {
                inner.adapter.command_webview(&web_id, command);
            }
        }));
    }

    pub(super) fn on_webview_event(self: &Arc<Self>, web_id: String, event: WebViewInbound) {
        let mut flush_now = false;
        let mut ready_changed = false;
        let mut request_vsync = false;
        // A picture kept from the last paint shows at once when motion starts.
        let mut picture = None;
        let mut emptied = None;
        {
            let mut main = self.main();
            if main.disposed {
                return;
            }
            match event {
                WebViewInbound::State(report) => {
                    if report.sequence != 0 {
                        let newest = main.webviews.reported.entry(web_id.clone()).or_default();
                        if report.sequence < *newest {
                            return;
                        }
                        *newest = report.sequence;
                    }
                    match report.status {
                        WebViewStatus::Failed | WebViewStatus::Closed => {
                            let src = report.src.clone();
                            main.webviews.left_empty.insert(web_id.clone(), src);
                        }
                        WebViewStatus::Pending | WebViewStatus::Done => {
                            main.webviews.left_empty.remove(&web_id);
                        }
                    }
                    let ready = report.status == WebViewStatus::Done;
                    if let Some(scope) = main.webviews.scope {
                        ready_changed = crate::scene::webview::set_ready(scope, &web_id, ready);
                        if ready_changed && !ready {
                            main.webviews.pictured.remove(&web_id);
                            emptied = Some(make_key(scope, &web_id));
                        }
                    } else {
                        main.webviews.pending_ready.insert(web_id.clone(), ready);
                    }
                    if ready_changed {
                        picture = ready.then(|| web_id.clone());
                        main.drop_prepared();
                        main.drop_ahead();
                        main.pending = true;
                    }
                    let mailbox = main.webviews.mailboxes.entry(web_id).or_default();
                    mailbox.lifecycle.push(report.event());
                    flush_now = true;
                }
                WebViewInbound::Load { url, title } => {
                    picture = Some(web_id.clone());
                    main.webviews
                        .mailboxes
                        .entry(web_id)
                        .or_default()
                        .lifecycle
                        .push(serde_json::json!({
                            "type": "load",
                            "url": url,
                            "title": title,
                        }));
                    flush_now = true;
                }
                WebViewInbound::Blocked { url } => {
                    main.webviews
                        .mailboxes
                        .entry(web_id)
                        .or_default()
                        .lifecycle
                        .push(serde_json::json!({
                            "type": "blocked",
                            "url": url,
                        }));
                    flush_now = true;
                }
                WebViewInbound::Error { failure, message } => {
                    let mailbox = main.webviews.mailboxes.entry(web_id).or_default();
                    if mailbox.lifecycle.len() < WEB_MESSAGE_QUEUE * 2 {
                        mailbox.lifecycle.push(failure.event(message));
                    }
                    flush_now = true;
                }
                WebViewInbound::Fullscreen(fullscreen) => {
                    if fullscreen {
                        main.webviews.native_fullscreen.insert(web_id.clone());
                        main.webviews.awaiting_fullscreen.insert(web_id.clone());
                    } else {
                        main.webviews.native_fullscreen.remove(&web_id);
                        main.webviews.awaiting_fullscreen.remove(&web_id);
                    }
                    main.webviews
                        .mailboxes
                        .entry(web_id)
                        .or_default()
                        .lifecycle
                        .push(serde_json::json!({
                            "type": "fullscreenchange",
                            "fullscreen": fullscreen,
                        }));
                    flush_now = true;
                }
                WebViewInbound::Message {
                    json,
                    origin,
                    queued,
                } => {
                    let mailbox = main.webviews.mailboxes.entry(web_id).or_default();
                    if json.len() > WEB_MESSAGE_BYTES {
                        if mailbox.lifecycle.len() < WEB_MESSAGE_QUEUE * 2 {
                            mailbox.lifecycle.push(serde_json::json!({
                                "type": "error",
                                "code": "WEBVIEW_MESSAGE_SIZE",
                                "message": format!("web message exceeds {WEB_MESSAGE_BYTES} bytes"),
                            }));
                        }
                        flush_now = true;
                    } else {
                        mailbox.post(json, origin, queued);
                        request_vsync = true;
                    }
                }
            }
        }
        if let Some(key) = emptied {
            self.work(
                Guard::Page(self.lifecycle.page()),
                move |_, session| {
                    session.forget_web_picture(&key);
                    Ok(())
                },
                |_, _: Option<Result<(), String>>| {},
            );
        }
        if ready_changed {
            self.schedule();
        }
        if let Some(web_id) = picture {
            self.picture(vec![web_id]);
        }
        if flush_now {
            self.flush_webviews();
        } else if request_vsync {
            self.request_frame();
        }
    }

    pub(super) fn flush_webviews(self: &Arc<Self>) {
        let (batches, fullscreen_asked) = {
            let mut main = self.main();
            if main.disposed || !main.webviews.has_pending_events() {
                return;
            }
            let fullscreen_asked: Vec<String> =
                main.webviews.awaiting_fullscreen.iter().cloned().collect();
            let mut batches = Vec::new();
            for (web_id, mut mailbox) in std::mem::take(&mut main.webviews.mailboxes) {
                let events = mailbox.drain();
                if !events.is_empty() {
                    batches.push((web_id, events));
                }
            }
            (batches, fullscreen_asked)
        };
        if batches.is_empty() {
            return;
        }
        let page = self.lifecycle.page();
        self.work(
            Guard::Page(page),
            move |inner, session| {
                let changed = session.dispatch_webview_events(&batches)?;
                let update = if changed {
                    inner.drained(session)?
                } else {
                    None
                };
                Ok((changed, update))
            },
            move |inner, result| match result {
                Some(Ok((changed, update))) => {
                    if let Some((connection, update)) = update {
                        inner.publish(connection, update);
                    }
                    let mut reject_fullscreen = Vec::new();
                    {
                        let mut main = inner.main();
                        if main.disposed || !inner.lifecycle.is_current_page(page) {
                            return;
                        }
                        for web_id in &fullscreen_asked {
                            main.webviews.awaiting_fullscreen.remove(web_id);
                        }
                        if changed {
                            main.dirty = true;
                        } else {
                            for web_id in fullscreen_asked {
                                let mounted_top = main
                                    .webviews
                                    .last_mounts
                                    .iter()
                                    .any(|m| m.web_id == web_id && m.in_top_layer);
                                if !mounted_top && main.webviews.native_fullscreen.remove(&web_id) {
                                    reject_fullscreen.push(web_id);
                                }
                            }
                        }
                    }
                    for web_id in reject_fullscreen {
                        inner.adapter.exit_webview_fullscreen(&web_id);
                    }
                    if changed {
                        inner.schedule();
                    }
                }
                Some(Err(error)) if inner.lifecycle.is_current_page(page) => inner.fail(error),
                _ => {}
            },
        );
    }

    pub(super) fn sync_webviews_on_present(self: &Arc<Self>, snapshot: &super::FrameSnapshot) {
        let mut nodes: Vec<(usize, &crate::scene::node::NodeSnapshot)> = snapshot
            .frame
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| node.webview.is_some())
            .collect();
        nodes.sort_by_key(|(index, node)| (node.order, *index));
        let mut mounts: Vec<WebViewMount> = nodes
            .into_iter()
            .filter_map(|(_, node)| mount_of(node))
            .collect();
        let (changed, exit_fullscreen, degrading) = {
            let mut main = self.main();
            if main.disposed {
                return;
            }
            if let Some(first) = mounts.first()
                && main.webviews.scope.is_none()
            {
                let _ = main.webviews.set_scope(first.scope);
            }
            let live_ids: HashSet<&str> = mounts.iter().map(|m| m.web_id.as_str()).collect();
            main.webviews
                .mailboxes
                .retain(|id, _| live_ids.contains(id.as_str()));
            main.webviews
                .reported
                .retain(|id, _| live_ids.contains(id.as_str()));
            main.webviews
                .left_empty
                .retain(|id, _| live_ids.contains(id.as_str()));
            main.webviews
                .native_fullscreen
                .retain(|id| live_ids.contains(id.as_str()));
            main.webviews
                .awaiting_fullscreen
                .retain(|id| live_ids.contains(id.as_str()));

            let mut exit_fullscreen = Vec::new();
            for mount in &mounts {
                if !mount.in_top_layer
                    && !main.webviews.awaiting_fullscreen.contains(&mount.web_id)
                    && main.webviews.native_fullscreen.remove(&mount.web_id)
                {
                    exit_fullscreen.push(mount.web_id.clone());
                }
            }
            main.webviews.presented = Some(std::time::Instant::now());
            // Starting motion: picture the view as it is now, over the one kept from its load.
            let degrading: Vec<String> = mounts
                .iter()
                .filter(|m| m.degraded && !main.webviews.degraded.contains(&m.web_id))
                .map(|m| m.web_id.clone())
                .collect();
            main.webviews.degraded = mounts
                .iter()
                .filter(|m| m.degraded)
                .map(|m| m.web_id.clone())
                .collect();
            // With no picture yet the live view stays: a box that does not follow the motion
            // for a moment beats an empty one.
            for mount in &mut mounts {
                if mount.degraded && !main.webviews.pictured.contains_key(&mount.web_id) {
                    mount.degraded = false;
                }
            }
            crate::scene::webview::occlude(&mut mounts);
            let same = main.webviews.last_mounts == mounts;
            if !same {
                main.webviews.last_mounts = mounts.clone();
            }
            (!same, exit_fullscreen, degrading)
        };
        if changed {
            self.adapter.sync_webviews(&mounts);
        }
        self.picture(degrading);
        for web_id in exit_fullscreen {
            self.adapter.exit_webview_fullscreen(&web_id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Duration, Instant, Mailbox, WebViewState};

    #[test]
    fn only_a_presented_picture_can_stand_in_for_a_hidden_webview() {
        let mut state = WebViewState::default();
        let now = Instant::now();
        assert!(state.needs_capture("wv", true));
        state.pictured.insert("wv".into(), now);
        assert!(state.needs_capture("wv", true));
        state.presented = Some(now + Duration::from_millis(1));
        assert!(!state.needs_capture("wv", true));
        assert!(state.needs_capture("wv", false));
    }

    fn sent(mailbox: &mut Mailbox) -> Vec<String> {
        mailbox
            .drain()
            .into_iter()
            .map(|event| event["json"].as_str().unwrap().to_owned())
            .collect()
    }

    /// The pin page's moves are coalesced and its end is queued: within one frame the end must
    /// still arrive last, or the page reads a drag that never ended.
    #[test]
    fn a_queued_message_never_overtakes_a_coalesced_one_sent_before_it() {
        let mut mailbox = Mailbox::default();
        let origin = || "https://example.test".to_owned();
        mailbox.post("move1".into(), origin(), false);
        mailbox.post("move2".into(), origin(), false);
        mailbox.post("done".into(), origin(), true);
        assert_eq!(sent(&mut mailbox), ["move2", "done"]);
        mailbox.post("queued".into(), origin(), true);
        mailbox.post("later".into(), origin(), false);
        assert_eq!(sent(&mut mailbox), ["queued", "later"]);
    }
}
