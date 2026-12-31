//! The focused editor's input connection. `Mirror` holds what an input method sees of the
//! editor (UTF-16 text, selection, composition) and turns keys, characters and IMM32
//! composition into the session's input protocol. The core may call in from any thread;
//! window and IMM work runs on the page's thread.
use crate::WindowsAdapter;
use crate::keys::Held;
use crate::view::Typed;
use lingxia_view::interaction::held_input::HeldInput;
use lingxia_view::interaction::view::HeldKey;
use lingxia_view::platform::{EditOutcome, Hold};
use lingxia_view::session::host::{
    CaretState, FrameSnapshot, MenuAction, ViewHost, WeakViewHost, paste_request,
};
use lingxia_view::text::caret::{Act, CaretKey, Motion, Toward, Unit, motions};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use windows::Win32::UI::Input::KeyboardAndMouse::VK_SPACE;

type Host = ViewHost<WindowsAdapter>;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Mirror {
    identity: String,
    token: u64,
    text: Vec<u16>,
    anchor: u32,
    focus: u32,
    composition: Option<(u32, u32)>,
    /// Edit batches the core has not answered; frames do not overwrite the mirror meanwhile.
    in_flight: u32,
    /// The core answers where one of them put the selection; until then it is not known here.
    moved: bool,
    multiline: bool,
    /// Return inserts a line break instead of submitting.
    newline: bool,
    /// A password: no input method composes into it.
    secure: bool,
    /// `onPaste` handler attached: send the `paste` op with text + HTML flavors.
    on_paste: bool,
}

impl Mirror {
    fn new(identity: &str, token: u64, state: &Value) -> Self {
        let mut mirror = Self {
            identity: identity.to_owned(),
            token,
            ..Default::default()
        };
        mirror.take_state(state);
        mirror
    }

    /// The core's editor state (`EditorState` of the input protocol).
    fn take_state(&mut self, state: &Value) {
        self.text = state["text"]
            .as_str()
            .unwrap_or_default()
            .encode_utf16()
            .collect();
        let pair = |v: &Value| Some((v[0].as_u64()? as u32, v[1].as_u64()? as u32));
        let end = self.text.len() as u32;
        let (anchor, focus) = pair(&state["selection"]).unwrap_or((end, end));
        self.anchor = anchor.min(end);
        self.focus = focus.min(end);
        self.composition = pair(&state["composition"]);
        self.moved = false;
    }

    fn configure(&mut self, frame: &FrameSnapshot) {
        let Some(input) = frame
            .frame
            .nodes
            .iter()
            .find(|node| *node.identity == *self.identity)
            .and_then(|node| node.input.as_ref())
        else {
            return;
        };
        self.multiline = input.ime.multiline;
        self.newline = input.ime.return_inserts_newline;
        self.secure = input.ime.secure;
        self.on_paste = input.on_paste.is_some();
    }

    fn caret(&self) -> CaretState {
        let (start, end) = self
            .composition
            .map_or((-1, -1), |(s, e)| (s as i32, e as i32));
        CaretState {
            text: String::from_utf16_lossy(&self.text),
            anchor: self.anchor as i32,
            focus: self.focus as i32,
            composition: (start, end),
        }
    }

    fn selection(&self) -> (usize, usize) {
        let len = self.text.len();
        (
            (self.anchor.min(self.focus) as usize).min(len),
            (self.anchor.max(self.focus) as usize).min(len),
        )
    }

    fn boundary(&self, offset: i32) -> bool {
        offset >= 0 && (offset as usize) <= self.text.len()
    }

    fn collapse(&mut self, at: usize) {
        self.anchor = at as u32;
        self.focus = at as u32;
    }

    fn replace_all(&mut self, text: &str) -> Vec<Value> {
        self.text = text.encode_utf16().collect();
        self.collapse(self.text.len());
        self.composition = None;
        vec![
            json!({"op": "finishComposition"}),
            json!({"op": "selectAll"}),
            json!({"op": "replace", "text": text, "cursor": 1, "composing": false}),
        ]
    }

    fn select(&mut self, anchor: u32, focus: u32) -> Vec<Value> {
        let mut edits = Vec::new();
        if self.composition.take().is_some() {
            edits.push(json!({"op": "finishComposition"}));
        }
        self.anchor = anchor;
        self.focus = focus;
        edits.push(json!({"op": "selection", "anchor": anchor, "focus": focus}));
        edits
    }

    fn select_all(&mut self) -> Vec<Value> {
        let end = self.text.len() as u32;
        let mut edits = self.select(0, end);
        // The core knows how long the text is behind a deletion it has not answered.
        edits.pop();
        edits.push(json!({"op": "selectAll"}));
        // The page may take it, so the selection is the core's to tell.
        self.moved = true;
        edits
    }

    fn return_key(&mut self, shift: bool) -> Vec<Value> {
        let composed = self.composition.take().is_some();
        if shift {
            let mut edits = Vec::new();
            if composed {
                edits.push(json!({"op":"finishComposition"}));
            }
            if self.multiline {
                edits.extend(self.insert("\n"));
            }
            return edits;
        }
        if self.newline {
            self.replace("\n");
        }
        vec![json!({"op":"returnKey"})]
    }

    /// Committed text replaces the composition, else the selection.
    fn insert(&mut self, text: &str) -> Vec<Value> {
        self.replace(text);
        vec![json!({"op": "replace", "text": text, "cursor": 1, "composing": false})]
    }

    fn replace(&mut self, text: &str) {
        let units: Vec<u16> = text.encode_utf16().collect();
        let (start, end) = self
            .composition
            .take()
            .map(|(s, e)| (s as usize, (e as usize).min(self.text.len())))
            .unwrap_or_else(|| self.selection());
        self.text.splice(start..end, units.iter().copied());
        self.collapse(start + units.len());
    }

    /// The input method's in-progress text replaces the composition, else the selection.
    fn compose(&mut self, text: &str) -> Vec<Value> {
        let units: Vec<u16> = text.encode_utf16().collect();
        let (start, end) = self
            .composition
            .map(|(s, e)| (s as usize, (e as usize).min(self.text.len())))
            .unwrap_or_else(|| self.selection());
        self.text.splice(start..end, units.iter().copied());
        self.composition = Some((start as u32, (start + units.len()) as u32));
        self.collapse(start + units.len());
        vec![json!({"op": "replace", "text": text, "cursor": 1, "composing": true})]
    }

    /// The input method dropped its text: remove what it had composed.
    fn cancel_composition(&mut self) -> Option<Vec<Value>> {
        self.composition?;
        let mut edits = self.compose("");
        self.composition = None;
        edits.push(json!({"op": "finishComposition"}));
        Some(edits)
    }

    /// Caret keys: the core moves, extends or deletes on the lines it drew.
    fn go(&mut self, motions: &[Motion]) -> Vec<Value> {
        let mut edits = Vec::new();
        if self.composition.take().is_some() {
            edits.push(json!({"op": "finishComposition"}));
        }
        self.moved = true;
        edits.extend(motions.iter().map(|motion| motion.edit()));
        edits
    }

    /// Undo, redo or cut: only the core knows what it leaves.
    fn command(&mut self, op: &str) -> Vec<Value> {
        self.moved = true;
        vec![json!({ "op": op })]
    }

    fn delete_back(&mut self) -> Vec<Value> {
        self.go(&[Motion::new(Unit::Character, Toward::Back, Act::Delete)])
    }
}

#[derive(Default)]
pub(crate) struct Ime {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    mirror: Option<Mirror>,
    /// A focus request is on its way to the core; edits wait for it.
    focusing: Option<Arc<str>>,
    /// The edit token this side last blurred: frames drawn before the core saw the blur
    /// still show that editor focused, and must not connect it again.
    blurred: Option<u64>,
    /// The high half of a character arriving as two `WM_CHAR`s.
    high: Option<u16>,
    /// What was typed while it could not be told into which editor.
    held: HeldInput<Typed>,
    /// A key the page let pass waits for its turn.
    settling: bool,
    /// The key the page took, for what the window does with it should the page let it pass.
    offered: Option<Typed>,
}

impl State {
    fn waits(&self) -> bool {
        self.focusing.is_some() || self.settling || self.held.waits()
    }
}

/// What a key press does while an editor is connected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeyUse {
    /// The editor took it.
    Taken,
    /// Its character edits: leave the key to `WM_CHAR`.
    Character,
    /// Not the editor's: the page's key handling gets it.
    Page,
}

impl Ime {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn mirror<T>(&self, work: impl FnOnce(&mut Mirror) -> T) -> Option<T> {
        self.state().mirror.as_mut().map(work)
    }

    pub(crate) fn connected(&self) -> bool {
        self.state().mirror.is_some()
    }

    /// Whether what is typed now waits: behind a key the page took, or for an editor still
    /// connecting.
    pub(crate) fn waits(&self) -> bool {
        self.state().waits()
    }

    pub(crate) fn hold_key(&self, vk: u16, repeat: bool, key: Typed) {
        self.state().held.key(u32::from(vk), repeat, key);
    }

    pub(crate) fn hold_text(&self, text: Typed) {
        self.state().held.text(text);
    }

    pub(crate) fn hold_composition(&self, composition: Typed) {
        self.state().held.other(composition);
    }

    /// Whether the last key pressed waits, and so the character it types.
    pub(crate) fn holds_key(&self) -> bool {
        self.state().held.has_key()
    }

    pub(crate) fn composing(&self) -> bool {
        self.mirror(|m| m.composition.is_some()) == Some(true)
    }

    /// True if SpaceUp should run now.
    pub(crate) fn key_up(&self, vk: u16) -> bool {
        let space = vk == VK_SPACE.0;
        let mut state = self.state();
        let queue = space && state.waits();
        state.held.key_up(
            u32::from(vk),
            queue.then_some(Typed::Held(HeldKey::SpaceUp)),
        );
        space && !queue
    }

    pub(crate) fn keys_up(&self) {
        let mut state = self.state();
        state.held.keys_up();
        if state.waits() {
            state.held.other(Typed::Held(HeldKey::End));
        }
    }

    /// A menu will eat the release: a Space still waiting ends in its turn too.
    pub(crate) fn end_space(&self) {
        let mut state = self.state();
        if state.waits() {
            state.held.other(Typed::Held(HeldKey::End));
        }
    }

    pub(crate) fn offered(&self, key: Typed) {
        self.state().offered = Some(key);
    }

    /// The key the page let pass; what waits may follow it.
    pub(crate) fn take_offered(&self) -> Option<Typed> {
        let mut state = self.state();
        state.settling = false;
        state.offered.take()
    }

    /// The next of what waits, once it may go on.
    pub(crate) fn next(&self) -> Option<Typed> {
        let mut state = self.state();
        if state.focusing.is_some() || state.settling {
            return None;
        }
        let editor = state.mirror.is_some();
        state.held.next(editor)
    }
}

fn host_of(adapter: &WindowsAdapter) -> Option<(Host, WeakViewHost<WindowsAdapter>)> {
    let weak = adapter.host.get()?.clone();
    Some((weak.upgrade()?, weak))
}

/// Input behind a key the page took waits as it came, then goes to the editor focused by then.
pub(crate) fn hold(adapter: &WindowsAdapter, hold: Hold) {
    {
        let mut state = adapter.ime.state();
        match hold {
            Hold::Begin => state.held.hold(),
            Hold::End => state.held.release(),
            Hold::Drop => state.held.clear(),
        }
    }
    if hold == Hold::End {
        resume(adapter);
    }
}

/// The page let the key it took pass: the window acts on it ahead of what waits.
pub(crate) fn key_left(adapter: &WindowsAdapter) {
    {
        let mut state = adapter.ime.state();
        if state.offered.is_none() {
            return;
        }
        state.settling = true;
    }
    let hwnd = adapter.hwnd.load(std::sync::atomic::Ordering::Acquire);
    adapter
        .dispatcher
        .post(Box::new(move || crate::view::key_left(hwnd)));
}

fn resume(adapter: &WindowsAdapter) {
    let hwnd = adapter.hwnd.load(std::sync::atomic::Ordering::Acquire);
    adapter
        .dispatcher
        .post(Box::new(move || crate::view::resume(hwnd)));
}

/// Send one `edit` batch for the connected editor and show its caret.
fn send(host: &Host, edits: Vec<Value>) {
    let adapter = host.adapter();
    let Some((request, caret)) = adapter.ime.mirror(|m| {
        m.in_flight += 1;
        let request = json!({
            "op": "edit", "identity": m.identity, "token": m.token,
            "edits": edits, "submit": false,
        });
        (request, m.caret())
    }) else {
        return;
    };
    host.caret(true, Some(caret));
    let Some((_, weak)) = host_of(adapter) else {
        return;
    };
    let dispatcher = adapter.dispatcher;
    host.input(request.to_string(), move |reply| {
        dispatcher.post(Box::new(move || {
            if let Some(host) = weak.upgrade() {
                answered(&host, reply);
            }
        }));
    });
    sync_os(host);
}

/// The core answered an edit batch: once all are answered its state is the editor's.
fn answered(host: &Host, reply: Option<String>) {
    let reply: Value = reply
        .and_then(|r| serde_json::from_str(&r).ok())
        .unwrap_or_default();
    let ime = &host.adapter().ime;
    if let (Some(moved), Some(token)) = (reply["movedTo"].as_str(), reply["token"].as_u64()) {
        // Next/previous moved focus: the reply is the new editor's.
        let mut mirror = Mirror::new(moved, token, &reply["state"]);
        if let Some(frame) = host.snapshot() {
            mirror.configure(&frame);
        }
        connect(host, mirror);
        host.redraw();
        return;
    }
    let settled = ime.mirror(|m| {
        m.in_flight = m.in_flight.saturating_sub(1);
        if m.in_flight == 0
            && reply["token"].as_u64() == Some(m.token)
            && reply["state"].is_object()
        {
            m.take_state(&reply["state"]);
            return Some(m.caret());
        }
        None
    });
    if let Some(Some(caret)) = settled {
        host.caret(true, Some(caret));
    }
    let settled = ime.mirror(|m| m.in_flight == 0).unwrap_or(true);
    if settled && std::mem::take(&mut ime.state().settling) {
        resume(host.adapter());
    }
    if reply["needsViewRender"].as_bool() == Some(true) {
        host.redraw();
    }
}

fn connect(host: &Host, mirror: Mirror) {
    let caret = mirror.caret();
    host.adapter().ime.state().mirror = Some(mirror);
    host.caret(true, Some(caret));
    sync_os(host);
}

/// A presented frame: follow the core's focused editor, connecting, refreshing or dropping.
pub(crate) fn reconcile(adapter: &WindowsAdapter, frame: &FrameSnapshot) {
    let Some((host, _)) = host_of(adapter) else {
        return;
    };
    let ime = &adapter.ime;
    if ime.state().focusing.is_some() {
        return;
    }
    let focused = frame.frame.nodes.iter().find_map(|node| {
        let input = node.input.as_ref()?;
        let token = input.edit_token.filter(|t| *t > 0)?;
        (input.enabled && input.ime.picker.is_none()).then(|| {
            let state = input
                .edit
                .as_ref()
                .map(|e| serde_json::to_value(e).unwrap_or_default())
                .unwrap_or_else(|| json!({"text": input.value}));
            (node.identity.to_string(), token, state)
        })
    });
    let composing = ime.mirror(|m| m.composition.is_some()) == Some(true);
    let current = ime
        .state()
        .mirror
        .as_ref()
        .map(|m| (m.identity.clone(), m.token));
    match (focused, current) {
        (None, Some(_)) => {
            drop_connection(&host);
        }
        (Some((identity, token, state)), Some(current)) if current == (identity.clone(), token) => {
            ime.mirror(|m| {
                m.configure(frame);
                if m.in_flight == 0 {
                    m.take_state(&state);
                }
            });
            sync_os(&host);
        }
        (Some((identity, token, state)), _) => {
            if ime.state().blurred == Some(token) {
                return;
            }
            let mut mirror = Mirror::new(&identity, token, &state);
            mirror.configure(frame);
            connect(&host, mirror);
        }
        (None, None) => {}
    }
    if composing && ime.mirror(|m| m.composition.is_none()) == Some(true) {
        end_preedit(adapter);
    }
}

type AfterFocus = Box<dyn FnOnce(&mut Mirror) -> Vec<Value> + Send>;

fn focus_request(identity: &str, generation: u64, hit: Option<([f32; 2], bool)>) -> Value {
    match hit {
        Some((point, word)) => json!({
            "op": "hitTest", "identity": identity, "generation": generation, "point": point, "word": word
        }),
        None => json!({"op": "focus", "identity": identity, "generation": generation}),
    }
}

fn select_hit(reply: &Value) -> Option<AfterFocus> {
    let [anchor, focus] = serde_json::from_value::<[u32; 2]>(reply["selection"].clone()).ok()?;
    Some(Box::new(move |m| m.select(anchor, focus)))
}

/// Ask the core to focus editor `identity` of frame `generation`, then run `then` on the mirror.
pub(crate) fn focus(
    adapter: &WindowsAdapter,
    identity: &str,
    generation: u64,
    hit: Option<([f32; 2], bool)>,
    then: Option<AfterFocus>,
) {
    let Some((host, weak)) = host_of(adapter) else {
        return;
    };
    let request = focus_request(identity, generation, hit);
    let identity = Arc::<str>::from(identity);
    {
        let mut state = adapter.ime.state();
        state.focusing = Some(identity.clone());
        state.blurred = None;
    }
    let dispatcher = adapter.dispatcher;
    host.input(request.to_string(), move |reply| {
        dispatcher.post(Box::new(move || {
            let Some(host) = weak.upgrade() else { return };
            let adapter = host.adapter();
            // A second press can supersede the first even in the same field.
            if !adapter
                .ime
                .state()
                .focusing
                .as_ref()
                .is_some_and(|current| Arc::ptr_eq(current, &identity))
            {
                return;
            }
            let reply: Value = reply
                .and_then(|r| serde_json::from_str(&r).ok())
                .unwrap_or_default();
            if hit.is_some()
                && let Some(select) = select_hit(&reply)
            {
                return focus(adapter, &identity, generation, None, Some(select));
            }
            if let (Some(token), Some(state)) = (reply["token"].as_u64(), reply.get("state")) {
                let mut mirror = Mirror::new(&identity, token, state);
                if let Some(frame) = host.snapshot() {
                    mirror.configure(&frame);
                }
                let edits = then.map(|then| then(&mut mirror)).unwrap_or_default();
                if mirror.composition.is_none()
                    && adapter.ime.mirror(|m| m.composition.is_some()) == Some(true)
                {
                    end_preedit(adapter);
                }
                connect(&host, mirror);
                if !edits.is_empty() {
                    send(&host, edits);
                }
                host.redraw();
            }
            adapter.ime.state().focusing = None;
            resume(adapter);
        }));
    });
}

/// An accessibility or automation edit of the editor at frame `node`: replace its text, or with
/// `text` absent select `start..end` (-1, -1: the end).
pub(crate) fn edit_text(
    adapter: &WindowsAdapter,
    frame: &FrameSnapshot,
    node: usize,
    text: Option<&str>,
    start: i32,
    end: i32,
) -> EditOutcome {
    let Some(target) = frame.frame.nodes.get(node) else {
        return EditOutcome::Failed;
    };
    let Some(input) = target
        .input
        .as_ref()
        .filter(|i| i.enabled && i.ime.picker.is_none())
    else {
        return EditOutcome::Failed;
    };
    if adapter.ime.state().focusing.is_some() {
        return EditOutcome::NotReady;
    }
    let range = |length: i32| {
        let (s, e) = if start == -1 && end == -1 {
            (length, length)
        } else {
            (start, end)
        };
        (s >= 0 && e >= 0 && s <= length && e <= length).then_some((s as u32, e as u32))
    };
    let current = adapter
        .ime
        .mirror(|m| *m.identity == *target.identity)
        .unwrap_or(false);
    if current {
        let edits = adapter
            .ime
            .mirror(|m| match text {
                Some(text) => Some(m.replace_all(text)),
                None => {
                    let length = m.text.len() as i32;
                    let (s, e) = if start == -1 && end == -1 {
                        (m.focus as i32, m.focus as i32)
                    } else {
                        (start, end)
                    };
                    (m.boundary(s) && m.boundary(e) && s <= length && e <= length)
                        .then(|| m.select(s as u32, e as u32))
                }
            })
            .flatten();
        let Some(edits) = edits else {
            return EditOutcome::Failed;
        };
        let Some((_, weak)) = host_of(adapter) else {
            return EditOutcome::Failed;
        };
        adapter.dispatcher.post(Box::new(move || {
            if let Some(host) = weak.upgrade() {
                send(&host, edits);
            }
        }));
        return EditOutcome::Applied;
    }
    let length = input.value.encode_utf16().count() as i32;
    if text.is_none() && range(length).is_none() {
        return EditOutcome::Failed;
    }
    let text = text.map(str::to_owned);
    focus(
        adapter,
        &target.identity,
        frame.generation.get(),
        None,
        Some(Box::new(move |m: &mut Mirror| match &text {
            Some(text) => m.replace_all(text),
            None => {
                let at = m.text.len() as u32;
                let (s, e) = if start == -1 && end == -1 {
                    (at, at)
                } else {
                    (start as u32, end as u32)
                };
                m.select(s, e)
            }
        })),
    );
    EditOutcome::Applied
}

/// An activation ends text input: blur the editor in the core, so a frame drawn before it saw
/// the blur does not connect it again.
pub(crate) fn disconnect(adapter: &WindowsAdapter) {
    if adapter.ime.state().focusing.take().is_some() {
        resume(adapter);
    }
    let Some((host, _)) = host_of(adapter) else {
        return;
    };
    let Some(was) = drop_connection(&host) else {
        return;
    };
    adapter.ime.state().blurred = Some(was.token);
    let request = json!({"op": "blur", "identity": was.identity, "token": was.token});
    let weak = adapter.host.get().cloned();
    let dispatcher = adapter.dispatcher;
    host.input(request.to_string(), move |_| {
        dispatcher.post(Box::new(move || {
            if let Some(host) = weak.and_then(|w| w.upgrade()) {
                host.redraw();
            }
        }));
    });
}

fn drop_connection(host: &Host) -> Option<Mirror> {
    let was = host.adapter().ime.state().mirror.take();
    if was.is_some() {
        host.caret(false, None);
        sync_os(host);
    }
    was
}

/// The page ended: drop the connection without telling the core.
pub(crate) fn reset(adapter: &WindowsAdapter) {
    let mut state = adapter.ime.state();
    state.mirror = None;
    state.blurred = None;
    state.focusing = None;
    state.settling = false;
    state.offered = None;
    state.held.clear();
    drop(state);
    if let Some((host, _)) = host_of(adapter) {
        sync_os(&host);
    }
}

/// Run `work` on the connected mirror and send what it returns.
fn edit(host: &Host, work: impl FnOnce(&mut Mirror) -> Option<Vec<Value>>) -> bool {
    match host.adapter().ime.mirror(work) {
        Some(Some(edits)) => {
            send(host, edits);
            true
        }
        Some(None) => true,
        None => false,
    }
}

/// Page thread: a `WM_CHAR` unit; false when no editor takes it.
pub(crate) fn character(host: &Host, unit: u16) -> bool {
    let ime = &host.adapter().ime;
    if !ime.connected() {
        return false;
    }
    match unit {
        // Tab and Escape stay the page's: focus moves, overlays close.
        0x09 | 0x1B => false,
        0x08 => edit(host, |m| Some(m.delete_back())),
        0x0D => edit(host, |m| Some(m.return_key(false))),
        // Control characters of Ctrl chords: the key handler already ran them.
        unit if unit < 0x20 || unit == 0x7F => true,
        0xD800..=0xDBFF => {
            ime.state().high = Some(unit);
            true
        }
        0xDC00..=0xDFFF => {
            let Some(high) = ime.state().high.take() else {
                return true;
            };
            let text = String::from_utf16_lossy(&[high, unit]);
            edit(host, |m| Some(m.insert(&text)))
        }
        unit => {
            let text = String::from_utf16_lossy(&[unit]);
            edit(host, |m| Some(m.insert(&text)))
        }
    }
}

/// What an editor makes of a key press.
#[derive(Clone, Debug, PartialEq)]
enum Pressed {
    Caret(Vec<Motion>),
    Menu(MenuAction),
    ShiftEnter,
    /// Leave it to `WM_CHAR`.
    Character,
    Page,
}

fn pressed(vk: u16, held: Held) -> Pressed {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        VIRTUAL_KEY, VK_BACK, VK_DELETE, VK_DOWN, VK_END, VK_HOME, VK_LEFT, VK_RETURN, VK_RIGHT,
        VK_SPACE, VK_UP,
    };
    let ctrl = held.command();
    let caret = match VIRTUAL_KEY(vk) {
        VK_LEFT => Some(CaretKey::Left),
        VK_RIGHT => Some(CaretKey::Right),
        VK_UP => Some(CaretKey::Up),
        VK_DOWN => Some(CaretKey::Down),
        VK_HOME => Some(CaretKey::Home),
        VK_END => Some(CaretKey::End),
        VK_DELETE => Some(CaretKey::Delete),
        VK_BACK if ctrl => Some(CaretKey::Backspace),
        _ => None,
    };
    if let Some(key) = caret {
        return Pressed::Caret(motions(key, held.shift, ctrl));
    }
    if ctrl {
        return Pressed::Menu(match vk {
            0x41 => MenuAction::SelectAll,
            0x43 => MenuAction::Copy,
            0x58 => MenuAction::Cut,
            0x56 => MenuAction::Paste,
            0x5A if held.shift => MenuAction::Redo,
            0x5A => MenuAction::Undo,
            0x59 => MenuAction::Redo,
            _ => return Pressed::Page,
        });
    }
    match VIRTUAL_KEY(vk) {
        VK_RETURN if held.shift => Pressed::ShiftEnter,
        VK_BACK | VK_RETURN | VK_SPACE => Pressed::Character,
        _ => Pressed::Page,
    }
}

/// Page thread: a key press, by virtual key.
pub(crate) fn key(host: &Host, vk: u16, held: Held) -> KeyUse {
    if !host.adapter().ime.connected() {
        return KeyUse::Page;
    }
    let done = match pressed(vk, held) {
        Pressed::Caret(motions) => edit(host, |m| Some(m.go(&motions))),
        Pressed::Menu(action) => menu_action(host, action),
        Pressed::ShiftEnter => edit(host, |m| m.multiline.then(|| m.return_key(true))),
        Pressed::Character => return KeyUse::Character,
        Pressed::Page => false,
    };
    if done { KeyUse::Taken } else { KeyUse::Page }
}

/// An editor menu or shortcut action; false when no editor is connected.
pub(crate) fn menu_action(host: &Host, action: MenuAction) -> bool {
    let ime = &host.adapter().ime;
    let Some(secure) = ime.mirror(|m| m.secure) else {
        return false;
    };
    match action {
        MenuAction::Copy | MenuAction::Cut if secure => true,
        // The core hands the clipboard what the page leaves to it, with nothing selected too.
        MenuAction::Copy => edit(host, |_| Some(vec![json!({"op": "copy"})])),
        MenuAction::Cut => edit(host, |m| Some(m.command("cut"))),
        MenuAction::Paste => {
            let has_on_paste = host
                .adapter()
                .ime
                .state()
                .mirror
                .as_ref()
                .is_some_and(|m| m.on_paste);
            if has_on_paste {
                let text = crate::clipboard::text().unwrap_or_default();
                let html = crate::clipboard::html();
                // A secure editor takes text alone.
                let sources = if secure {
                    Vec::new()
                } else {
                    crate::clipboard::files(!text.is_empty())
                };
                if sources.is_empty() {
                    if !text.is_empty() || html.is_some() {
                        paste(host, &text, html.as_deref(), Vec::new(), false);
                    }
                    return true;
                }
                let editor = ime.mirror(|m| (m.identity.clone(), m.token));
                let flavours = (text.clone(), html.clone());
                // The copies are made off the page thread; the page hears the paste once they
                // exist, if the same editor still has focus.
                let started =
                    crate::transfer::copy(host.adapter(), sources, move |host, files, omitted| {
                        if host.adapter().ime.mirror(|m| (m.identity.clone(), m.token)) == editor {
                            paste(host, &text, html.as_deref(), files, omitted);
                        }
                    });
                if !started {
                    paste(host, &flavours.0, flavours.1.as_deref(), Vec::new(), true);
                }
                return true;
            }
            let Some(text) = crate::clipboard::text().filter(|t| !t.is_empty()) else {
                return true;
            };
            edit(host, |m| {
                let text = if m.multiline {
                    text.replace("\r\n", "\n")
                } else {
                    text.replace("\r\n", " ").replace(['\n', '\r'], " ")
                };
                Some(m.insert(&text))
            })
        }
        MenuAction::SelectAll => edit(host, |m| Some(m.select_all())),
        MenuAction::Undo => edit(host, |m| Some(m.command("undo"))),
        MenuAction::Redo => edit(host, |m| Some(m.command("redo"))),
    }
}

/// Sends a paste to the connected editor; the core inserts its text unless the page cancels.
fn paste(host: &Host, text: &str, html: Option<&str>, files: Vec<Value>, files_omitted: bool) {
    let adapter = host.adapter();
    let Some(request) = adapter.ime.mirror(|m| {
        m.in_flight += 1;
        paste_request(&m.identity, m.token, text, html, files, files_omitted)
    }) else {
        return;
    };
    let Some((_, weak)) = host_of(adapter) else {
        return;
    };
    let dispatcher = adapter.dispatcher;
    host.input(request.to_string(), move |reply| {
        dispatcher.post(Box::new(move || {
            if let Some(host) = weak.upgrade() {
                answered(&host, reply);
            }
        }));
    });
}

/// Page thread: the input method's composition changed (`result` committed text, `composing`
/// its in-progress text; empty composing text with no result cancels it).
pub(crate) fn composition(host: &Host, result: Option<String>, composing: Option<String>) -> bool {
    if !host.adapter().ime.connected() {
        return false;
    }
    if let Some(result) = result {
        edit(host, |m| Some(m.insert(&result)));
    }
    match composing {
        Some(text) if !text.is_empty() => {
            edit(host, |m| Some(m.compose(&text)));
        }
        Some(_) => {
            edit(host, Mirror::cancel_composition);
        }
        None => {}
    }
    true
}

/// Page thread: the input method closed its composition without committing what remains.
pub(crate) fn end_composition(host: &Host) {
    edit(host, Mirror::cancel_composition);
}

/// Bind the window's input method context to the connection: on for an editor (at its caret),
/// off otherwise, so keys typed on the page do not start a composition.
fn sync_os(host: &Host) {
    let adapter = host.adapter();
    let Some(weak) = adapter.host.get().cloned() else {
        return;
    };
    adapter.dispatcher.post(Box::new(move || {
        let Some(host) = weak.upgrade() else { return };
        let adapter = host.adapter();
        let hwnd = adapter.hwnd.load(std::sync::atomic::Ordering::Acquire);
        if hwnd == 0 {
            return;
        }
        let editor = adapter
            .ime
            .mirror(|m| (!m.secure).then(|| m.identity.clone()))
            .flatten();
        let caret = editor.and_then(|identity| {
            let frame = host.snapshot()?;
            let node = frame
                .frame
                .nodes
                .iter()
                .find(|node| *node.identity == *identity)?;
            let geometry = node.input.as_ref()?.geometry.as_ref()?;
            Some((geometry.caret, adapter.shown_scale()))
        });
        os::bind(hwnd, adapter.ime.connected(), caret);
    }));
}

fn end_preedit(adapter: &WindowsAdapter) {
    let Some(weak) = adapter.host.get().cloned() else {
        return;
    };
    adapter.dispatcher.post(Box::new(move || {
        let Some(host) = weak.upgrade() else { return };
        let hwnd = host
            .adapter()
            .hwnd
            .load(std::sync::atomic::Ordering::Acquire);
        if hwnd != 0 {
            os::end_preedit(hwnd);
        }
    }));
}

mod os {
    use windows::Win32::Foundation::{HWND, POINT, RECT};
    use windows::Win32::UI::Input::Ime::HIMC;
    use windows::Win32::UI::Input::Ime::{
        CANDIDATEFORM, CFS_EXCLUDE, CFS_POINT, COMPOSITIONFORM, CPS_CANCEL, IACE_DEFAULT,
        ImmAssociateContextEx, ImmGetContext, ImmNotifyIME, ImmReleaseContext,
        ImmSetCandidateWindow, ImmSetCompositionWindow, NI_COMPOSITIONSTR,
    };

    pub(super) fn end_preedit(hwnd: isize) {
        let hwnd = HWND(hwnd as *mut _);
        // SAFETY: the page thread owns this context. The editor already kept the word.
        unsafe {
            let context = ImmGetContext(hwnd);
            if !context.is_invalid() {
                let _ = ImmNotifyIME(context, NI_COMPOSITIONSTR, CPS_CANCEL, 0);
                let _ = ImmReleaseContext(hwnd, context);
            }
        }
    }

    pub(super) fn bind(hwnd: isize, enabled: bool, caret: Option<([f32; 4], f32)>) {
        let hwnd = HWND(hwnd as *mut _);
        // SAFETY: this thread's window and its own input context.
        unsafe {
            if !enabled {
                let _ = ImmAssociateContextEx(hwnd, HIMC::default(), 0);
                return;
            }
            let _ = ImmAssociateContextEx(hwnd, HIMC::default(), IACE_DEFAULT);
            let Some(([x, y, w, h], scale)) = caret else {
                return;
            };
            let scale = if scale > 0.0 { scale } else { 1.0 };
            let (left, top) = ((x * scale) as i32, (y * scale) as i32);
            let (right, bottom) = (((x + w.max(1.0)) * scale) as i32, ((y + h) * scale) as i32);
            let himc = ImmGetContext(hwnd);
            if himc.is_invalid() {
                return;
            }
            let _ = ImmSetCompositionWindow(
                himc,
                &COMPOSITIONFORM {
                    dwStyle: CFS_POINT,
                    ptCurrentPos: POINT { x: left, y: top },
                    rcArea: RECT::default(),
                },
            );
            let _ = ImmSetCandidateWindow(
                himc,
                &CANDIDATEFORM {
                    dwIndex: 0,
                    dwStyle: CFS_EXCLUDE,
                    ptCurrentPos: POINT { x: left, y: bottom },
                    rcArea: RECT {
                        left,
                        top,
                        right,
                        bottom,
                    },
                },
            );
            let _ = ImmReleaseContext(hwnd, himc);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CaretKey, Held, MenuAction, Mirror, Pressed, Typed, motions, pressed};
    use serde_json::json;

    fn mirror(text: &str, at: u32) -> Mirror {
        Mirror::new("field", 1, &json!({"text": text, "selection": [at, at]}))
    }

    fn typed(state: &mut super::State) -> Vec<char> {
        std::iter::from_fn(|| state.held.next(true))
            .map(|typed| match typed {
                Typed::Char { unit, .. } => char::from_u32(u32::from(unit)).unwrap(),
                _ => '-',
            })
            .collect()
    }

    #[test]
    fn caret_keys_are_sent_as_the_core_s_moves() {
        let sent = |key, shift, ctrl| {
            let mut m = mirror("one two", 7);
            let edits = m.go(&motions(key, shift, ctrl));
            assert!(m.moved, "the selection is the core's to tell");
            let word = |edit: &serde_json::Value, key: &str| edit[key].as_str().unwrap().to_owned();
            edits
                .iter()
                .map(|edit| {
                    ["unit", "toward", "act"]
                        .map(|key| word(edit, key))
                        .join(" ")
                })
                .collect::<Vec<_>>()
                .join(", ")
        };
        assert_eq!(sent(CaretKey::Up, false, false), "line back move");
        assert_eq!(sent(CaretKey::Down, true, false), "line forward extend");
        assert_eq!(sent(CaretKey::Left, false, true), "word left move");
        assert_eq!(sent(CaretKey::Home, false, false), "lineEdge back move");
        assert_eq!(sent(CaretKey::End, false, true), "text forward move");
        assert_eq!(sent(CaretKey::Backspace, false, true), "word back delete");
        assert_eq!(
            sent(CaretKey::Delete, false, false),
            "character forward delete"
        );
        assert_eq!(
            sent(CaretKey::Down, false, true),
            "paragraph forward move, character forward move"
        );
    }

    #[test]
    fn a_letter_typed_right_after_a_caret_key_is_sent_after_it() {
        let mut m = mirror("one two", 7);
        let mut edits = m.go(&motions(CaretKey::Up, false, false));
        edits.extend(m.insert("x"));
        let ops: Vec<_> = edits
            .iter()
            .map(|edit| edit["op"].as_str().unwrap())
            .collect();
        assert_eq!(ops, ["move", "replace"]);
    }

    #[test]
    fn select_all_behind_an_unanswered_deletion_leaves_the_length_to_the_core() {
        let mut m = mirror("abc", 3);
        m.delete_back();
        assert_eq!(m.select_all(), [json!({"op": "selectAll"})]);
        let ops = |edits: Vec<serde_json::Value>| {
            let ops = edits
                .iter()
                .map(|edit| edit["op"].as_str().unwrap().to_owned());
            ops.collect::<Vec<_>>()
        };
        m.delete_back();
        assert_eq!(
            ops(m.replace_all("x")),
            ["finishComposition", "selectAll", "replace"]
        );
    }

    #[test]
    fn altgr_types_its_letter_and_ctrl_commands() {
        let ctrl = Held {
            ctrl: true,
            ..Held::default()
        };
        let altgr = Held { alt: true, ..ctrl };
        for (key, action) in [
            (0x41, MenuAction::SelectAll),
            (0x43, MenuAction::Copy),
            (0x58, MenuAction::Cut),
            (0x56, MenuAction::Paste),
            (0x5A, MenuAction::Undo),
            (0x59, MenuAction::Redo),
        ] {
            assert_eq!(pressed(key, ctrl), Pressed::Menu(action));
            assert_eq!(pressed(key, altgr), Pressed::Page, "its character follows");
        }
        let shifted = Held {
            shift: true,
            ..ctrl
        };
        assert_eq!(pressed(0x5A, shifted), Pressed::Menu(MenuAction::Redo));
    }

    #[test]
    fn a_pointer_focus_tests_the_logical_point_and_a_keyboard_focus_does_not() {
        let hit = super::focus_request("field", 7, Some(([4.5, 9.0], true)));
        assert_eq!(
            hit,
            json!({"op":"hitTest", "identity":"field", "generation":7, "point":[4.5,9.0], "word":true})
        );
        assert_eq!(
            super::focus_request("field", 7, None),
            json!({"op":"focus", "identity":"field", "generation":7})
        );
        assert!(super::select_hit(&json!(null)).is_none());
        assert!(super::select_hit(&json!({"selection":[1]})).is_none());
    }

    #[test]
    fn a_hit_keeps_the_composed_word_before_selecting() {
        let mut m = mirror("one ", 4);
        m.compose("two");
        let select = super::select_hit(&json!({"selection":[0,3]})).unwrap();
        assert_eq!(
            select(&mut m),
            [
                json!({"op":"finishComposition"}),
                json!({"op":"selection","anchor":0,"focus":3}),
            ]
        );
        assert!(m.cancel_composition().is_none());
        m.insert("first");
        assert_eq!(m.caret().text, "first two");
    }

    #[test]
    fn typing_behind_a_hit_uses_the_new_utf16_caret_in_order() {
        let ime = super::Ime::default();
        ime.state().mirror = Some(mirror("😀Z", 3));
        ime.state().focusing = Some("field".into());
        for unit in "ab".encode_utf16() {
            ime.hold_text(Typed::Char { unit, lparam: 0 });
        }
        assert!(ime.next().is_none());
        let select = super::select_hit(&json!({"selection":[2,2]})).unwrap();
        ime.mirror(select).unwrap();
        ime.state().focusing = None;
        while let Some(Typed::Char { unit, .. }) = ime.next() {
            ime.mirror(|m| m.insert(&String::from_utf16(&[unit]).unwrap()))
                .unwrap();
        }
        assert_eq!(ime.mirror(|m| m.caret().text).unwrap(), "😀abZ");
    }

    #[test]
    fn space_up_waits_behind_the_press_but_not_its_repeated_characters() {
        use super::{HeldKey, VK_SPACE};
        let ime = super::Ime::default();
        let code = VK_SPACE.0;
        ime.state().held.hold();
        for repeat in [false, true, true] {
            ime.hold_key(
                code,
                repeat,
                Typed::Key {
                    vk: code,
                    system: false,
                    held: Held::default(),
                    meta: false,
                    lparam: if repeat { 1 << 30 } else { 0 },
                },
            );
            ime.hold_text(Typed::Char {
                unit: code,
                lparam: 0,
            });
        }
        assert!(!ime.key_up(code));
        assert!(ime.next().is_none());
        ime.state().held.release();
        assert!(matches!(ime.next(), Some(Typed::Key { lparam: 0, .. })));
        assert!(matches!(ime.next(), Some(Typed::Char { unit, .. }) if unit == code));
        assert!(matches!(ime.next(), Some(Typed::Held(HeldKey::SpaceUp))));
        assert!(ime.next().is_none());
        assert!(ime.key_up(code));
    }

    #[test]
    fn focus_loss_ends_a_down_that_has_not_reached_the_page_yet() {
        use super::{HeldKey, VK_SPACE};
        let ime = super::Ime::default();
        ime.state().held.hold();
        ime.hold_key(
            VK_SPACE.0,
            false,
            Typed::Key {
                vk: VK_SPACE.0,
                held: Held::default(),
                system: false,
                meta: false,
                lparam: 1,
            },
        );
        ime.keys_up();
        ime.state().held.release();
        assert!(matches!(ime.next(), Some(Typed::Key { .. })));
        assert!(matches!(ime.next(), Some(Typed::Held(HeldKey::End))));
    }

    #[test]
    fn a_menu_ends_a_waiting_space_and_takes_no_typing_with_it() {
        use super::{HeldKey, VK_SPACE};
        let ime = super::Ime::default();
        ime.end_space();
        assert!(ime.next().is_none(), "nothing waits");
        ime.state().held.hold();
        for repeat in [false, true] {
            ime.hold_key(
                VK_SPACE.0,
                repeat,
                Typed::Key {
                    vk: VK_SPACE.0,
                    held: Held::default(),
                    system: false,
                    meta: false,
                    lparam: 1,
                },
            );
        }
        ime.end_space();
        ime.state().held.release();
        assert!(matches!(ime.next(), Some(Typed::Key { .. })));
        assert!(matches!(ime.next(), Some(Typed::Held(HeldKey::End))));
        assert!(ime.next().is_none());
    }

    #[test]
    fn typing_waits_for_the_editor_that_connects() {
        let ime = super::Ime::default();
        assert!(!ime.waits(), "typing alone never waits");
        ime.state().focusing = Some("next".into());
        ime.state().held.hold();
        assert!(ime.waits());
        for unit in ['a', 'b'] {
            ime.hold_text(Typed::Char {
                unit: unit as u16,
                lparam: 0,
            });
        }
        ime.state().held.release();
        assert!(ime.next().is_none(), "the editor is still connecting");
        ime.state().focusing = None;
        ime.state().mirror = Some(mirror("", 0));
        assert_eq!(typed(&mut ime.state()), ['a', 'b']);
        assert!(!ime.waits());
    }

    #[test]
    fn a_committed_result_replaces_the_composition_not_the_selection() {
        let mut m = mirror("ab", 2);
        m.compose("ni");
        m.compose("你");
        assert_eq!(m.composition, Some((2, 3)));
        m.insert("你好");
        assert_eq!(String::from_utf16_lossy(&m.text), "ab你好");
        assert_eq!(m.composition, None);
        assert_eq!((m.anchor, m.focus), (4, 4));
    }

    #[test]
    fn return_keeps_the_word_and_only_shift_sends_a_line_break() {
        let mut m = mirror("", 0);
        m.multiline = true;
        m.compose("hi");
        assert_eq!(m.return_key(false), [json!({"op":"returnKey"})]);
        assert!(m.cancel_composition().is_none());
        assert_eq!(String::from_utf16_lossy(&m.text), "hi");
        assert!(matches!(
            pressed(
                0x0D,
                Held {
                    shift: true,
                    ..Held::default()
                }
            ),
            Pressed::ShiftEnter
        ));
        assert_eq!(m.return_key(true)[0]["op"], "replace");
        assert_eq!(String::from_utf16_lossy(&m.text), "hi\n");
    }

    #[test]
    fn a_cancelled_composition_leaves_the_text_it_found() {
        let mut m = mirror("ab", 1);
        m.compose("xyz");
        assert_eq!(String::from_utf16_lossy(&m.text), "axyzb");
        let edits = m.cancel_composition().unwrap();
        assert_eq!(String::from_utf16_lossy(&m.text), "ab");
        assert_eq!(edits.last().unwrap()["op"], json!("finishComposition"));
    }
}
