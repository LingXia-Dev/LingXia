//! The focused editor's input connection: the OHOS binding of [`crate::typing`]. It translates
//! the IME C API into [`Typed`] input; the IME queries text around the caret synchronously from
//! its own thread.
use crate::typing::{
    Asks, Fill, Ime, Mirror, Next, Press, Turns, Typed, extended, go, reaches, replace_all_edits,
    replay, select_edits, take, takes,
};
use crate::{dispatch, pages, sys};
use lingxia_view::interaction::held_input::HeldInput;
use lingxia_view::interaction::ime::{Keyboard, ReturnKey};
use lingxia_view::interaction::view::{HeldKey, Key};
use lingxia_view::platform::{EditOutcome, Hold};
use lingxia_view::session::host::{FrameSnapshot, MenuAction};
use lingxia_view::text::caret::CaretKey;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

macro_rules! ime_of {
    ($input:expr) => {
        Ime {
            keyboard: $input.ime.keyboard,
            return_key: $input.ime.return_key,
            secure: $input.ime.secure,
            multiline: $input.ime.multiline,
            fill: Fill::of($input.ime.auto_complete.as_deref()),
        }
    };
}

static MIRROR: Mutex<Option<Mirror>> = Mutex::new(None);
/// The page whose focus request is on its way to the core; edits wait for it.
static FOCUSING: Mutex<Option<i64>> = Mutex::new(None);
/// The edit token this side last blurred on each page: frames drawn before the core saw the blur
/// still show that editor focused, and must not raise the keyboard for it again.
static BLURRED: Mutex<BTreeMap<i64, u64>> = Mutex::new(BTreeMap::new());

fn mirror<T>(work: impl FnOnce(&mut Mirror) -> T) -> Option<T> {
    MIRROR
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .as_mut()
        .map(work)
}

/// The connected editor, if it is one of `page`: edit tokens repeat from page to page.
fn mirror_of<T>(page: i64, work: impl FnOnce(&mut Mirror) -> T) -> Option<T> {
    mirror(|m| (m.page == page).then(|| work(m))).flatten()
}

/// Main thread: sends one `edit` batch for the editor of `page` and reports the caret.
fn send(page: i64, edits: Vec<Value>) {
    let Some((editor, request, caret)) = mirror_of(page, |m| {
        m.in_flight += 1;
        let request = json!({
            "op": "edit", "identity": m.identity, "token": m.token,
            "edits": edits, "submit": false,
        });
        (m.token, request, m.caret())
    }) else {
        return;
    };
    pages::with(page, |host| host.caret(true, Some(caret)));
    ask(page, editor, &request);
}

fn ask(page: i64, editor: u64, request: &Value) {
    pages::with(page, |host| {
        host.input(request.to_string(), move |reply| {
            if reply.is_none() {
                log::debug!(target: "lingxia_view", "VIEW_INPUT: edit batch went stale");
            }
            on_main(move || answered(page, editor, reply));
        });
    });
}

/// Main thread: the core answered an edit batch of the editor of edit token `editor`.
fn answered(page: i64, editor: u64, reply: Option<String>) {
    let reply: Value = reply
        .and_then(|reply| serde_json::from_str(&reply).ok())
        .unwrap_or_default();
    let settled = mirror_of(page, |m| {
        (m.token == editor && m.answered(&reply)).then(|| m.caret())
    });
    if let Some(Some(caret)) = settled {
        pages::with(page, |host| host.caret(true, Some(caret)));
        os::update();
    }
    resume(page);
}

/// How long what is typed waits for the clipboard: another device's may take seconds.
pub(crate) const CLIPBOARD: Duration = Duration::from_secs(2);

/// Main thread: what the clipboard holds is pasted into the connected editor.
fn ask_clipboard(page: i64) {
    let Some(shell) = pages::with(page, |host| host.adapter().shell.clone()) else {
        return;
    };
    let Some((editor, asked)) = mirror_of(page, |m| (m.token, m.ask_clipboard())) else {
        return;
    };
    let late = move || stop_asking(page, editor, Some(asked));
    dispatch::post_after(CLIPBOARD, Box::new(late));
    let done = move |clipboard| {
        on_main(move || {
            let next = mirror_of(page, |m| {
                (m.token == editor).then(|| m.pasted(asked, clipboard))
            });
            match next.flatten() {
                Some(Next::Ask(request)) => return ask(page, editor, &request),
                Some(Next::Bar) => {
                    pages::with(page, |host| host.text_handle_drag(false));
                }
                Some(Next::Nothing) | None => {}
            }
            resume(page);
        });
    };
    shell.paste(page, Box::new(done));
}

fn stop_asking(page: i64, editor: u64, asked: Option<u64>) {
    if mirror_of(page, |m| m.token == editor && m.stop_asking(asked)) == Some(true) {
        resume(page);
    }
}

/// Main thread: the focus is about to leave the connected editor, and what waits for the clipboard
/// was typed into it.
fn leaving(page: i64) {
    if let Some(editor) = mirror_of(page, |m| m.token) {
        stop_asking(page, editor, None);
    }
}

/// Main thread: an action of the bar over the connected editor; false when there is none.
pub(crate) fn menu(page: i64, action: MenuAction) -> bool {
    let editing = editing(page);
    if editing {
        typed(page, |_| Typed::Menu(action));
    }
    editing
}

#[derive(Default)]
struct Held {
    input: HeldInput<Typed>,
    /// The key the page took, for what follows should the page let it pass.
    offered: Option<Press>,
}

/// What was typed on each page while it could not be told into which editor.
static HELD: Mutex<BTreeMap<i64, Held>> = Mutex::new(BTreeMap::new());

fn held<T>(page: i64, work: impl FnOnce(&mut Held) -> T) -> T {
    let mut held = HELD.lock().unwrap_or_else(|p| p.into_inner());
    work(held.entry(page).or_default())
}

fn focusing(page: i64) -> bool {
    *FOCUSING.lock().unwrap_or_else(|p| p.into_inner()) == Some(page)
}

/// `page` waits for no editor any more.
fn forget_focusing(page: i64) {
    let mut focusing = FOCUSING.lock().unwrap_or_else(|p| p.into_inner());
    focusing.take_if(|focusing| *focusing == page);
}

/// Only the core knows the text and the selection what is typed now would meet.
fn moved(page: i64) -> bool {
    mirror_of(page, |m| m.moved) == Some(true)
}

fn unsettled(page: i64) -> bool {
    let field = MIRROR.lock().unwrap_or_else(|p| p.into_inner());
    crate::typing::unsettled(focusing(page), field.as_ref().filter(|m| m.page == page))
}

fn waits(page: i64) -> bool {
    unsettled(page) || held(page, |held| held.input.waits())
}

/// Main thread: input behind a key the page took waits as it came, then goes to the editor
/// focused by then.
pub(crate) fn hold(page: i64, hold: Hold) {
    match hold {
        Hold::Begin => held(page, |held| held.input.hold()),
        Hold::End => {
            held(page, |held| held.input.release());
            resume(page);
        }
        Hold::Drop => {
            HELD.lock().unwrap_or_else(|p| p.into_inner()).remove(&page);
            forget_focusing(page);
        }
    }
}

/// Main thread: the page let the key it took pass: it does what it does unlisted.
pub(crate) fn key_left(page: i64) {
    if let Some(press) = held(page, |held| held.offered.take()) {
        act_key(page, press, true);
    }
}

pub(crate) fn key_up(page: i64, code: i32) {
    if code == crate::typing::SPACE {
        held(page, |held| {
            crate::typing::release_space(&mut held.input, false)
        });
        resume(page);
    } else {
        held(page, |held| held.input.key_up(code as u32, None));
    }
}

pub(crate) fn end_space(page: i64) {
    pages::with(page, |host| host.held_key(HeldKey::End));
    held(page, |held| {
        if held.input.waits() {
            crate::typing::release_space(&mut held.input, true);
        }
    });
}

/// The page of the connected editor.
pub(crate) fn connected() -> Option<i64> {
    mirror(|m| m.page)
}

/// Main thread: ArkUI focuses `page` again. The input method may have gone to another component
/// meanwhile; the on-screen keyboard comes with a touch.
pub(crate) fn returned(page: i64) {
    if mirror_of(page, |m| !m.proxied()) == Some(true) {
        os::rejoin();
    }
}

/// Another component has the keyboard.
pub(crate) fn left(page: i64) {
    end_space(page);
    let gone = !editing(page) && !focusing(page);
    held(page, |held| {
        held.input.keys_up();
        if gone {
            held.input.clear();
        }
    });
}

/// Main thread: a key press; whether the page took it. The input method had it before and did
/// nothing with it, so nobody but the page types its letter.
pub(crate) fn press(page: i64, code: i32, mut press: Press) -> bool {
    // A remote's keys type nothing and follow nothing typed.
    let remote = matches!(
        press.key,
        Some(Key::Device(_) | Key::HeadsetHook | Key::Confirm)
    );
    if remote || !waits(page) {
        return act_key(page, press, false);
    }
    // The composition may already have finished when this press gets its turn.
    if press.space_meta.is_some() && mirror_of(page, |m| m.composition.is_some()) == Some(true) {
        press.space_meta = None;
    }
    held(page, |held| {
        held.input.key(code as u32, press.repeat, Typed::Key(press));
    });
    true
}

/// `ours`: the page had the key already and let it pass.
fn act_key(page: i64, press: Press, ours: bool) -> bool {
    let composing = mirror_of(page, |m| m.composition.is_some());
    if let Some(event) = press.held_space(composing == Some(true))
        && pages::with(page, |host| host.held_key(event)) == Some(true)
    {
        return true;
    }
    if let Some(composing) = composing {
        let took = |key| {
            pages::with(page, |host| {
                host.editor_key_repeating(key, Some(press.repeat))
            }) == Some(true)
        };
        if !composing && press.offered.is_some_and(took) {
            let passed = Press {
                offered: None,
                space_meta: None,
                ..press
            };
            held(page, |held| held.offered = Some(passed));
            return true;
        }
        if let Some(key) = press.caret
            && !composing
        {
            if let Some(edits) = mirror_of(page, |m| go(m, key, press.shift, press.ctrl)) {
                send(page, edits);
            }
            return true;
        }
        if press.key != Some(Key::Tab) {
            let multiline = mirror_of(page, |m| m.multiline) == Some(true);
            let typed = press.typed(multiline);
            // A remote's OK is no Enter: the system brings the keyboard with it.
            let Some(typed) = typed.filter(|_| ours || press.key != Some(Key::Confirm)) else {
                return false;
            };
            act(page, typed);
            return true;
        }
    }
    press.key.is_some_and(|key| {
        pages::with(page, |host| host.key(key, press.shift, press.repeat)) == Some(true)
    })
}

/// Main thread: what the input method did for an editor of `page`.
fn typed(page: i64, input: impl FnOnce(u64) -> Typed) {
    let focusing = *FOCUSING.lock().unwrap_or_else(|p| p.into_inner());
    if !reaches(page, mirror(|m| m.page), focusing) {
        return;
    }
    let input = input(mirror_of(page, |m| m.token).unwrap_or_default());
    if moved(page) && matches!(input, Typed::Select { .. }) {
        // Its offsets are in a text the core is about to change.
        return;
    }
    if waits(page) {
        held(page, |held| held.input.other(input));
    } else {
        act(page, input);
    }
}

/// What waited goes on, until a key among it holds the rest again.
fn resume(page: i64) {
    replay(
        || {
            if unsettled(page) {
                return None;
            }
            let connected = editing(page);
            let input = held(page, |held| held.input.next(connected))?;
            Some((input, mirror_of(page, |m| m.token)))
        },
        |input| act(page, input),
    );
}

fn act(page: i64, input: Typed) {
    if let Typed::Held(event) = input {
        pages::with(page, |host| host.held_key(event));
        return;
    }
    if let Typed::Key(press) = input {
        act_key(page, press, true);
        return;
    }
    match mirror_of(page, |m| take(m, input)) {
        Some(Asks::Edits(edits)) => send(page, edits),
        Some(Asks::Paste) => ask_clipboard(page),
        Some(Asks::Nothing) | None => {}
    }
}

/// Any thread: run `work` on the main thread.
fn on_main(work: impl FnOnce() + Send + 'static) {
    dispatch::post_main(Box::new(work));
}

/// A caret rect in surface dp on screen, device pixels, for the IME's candidate window.
fn cursor_on_screen(caret: Option<[f32; 4]>, scale: f32, origin: [f32; 2]) -> Option<[f64; 4]> {
    let [x, y, w, h] = caret?;
    let px = |v: f32, o: f32| f64::from(v * scale + o);
    Some([
        px(x, origin[0]),
        px(y, origin[1]),
        f64::from((w * scale).max(1.0)),
        f64::from(h * scale),
    ])
}

/// A presented frame: follow the core's focused editor, connecting, refreshing or dropping.
pub(crate) fn reconcile(page: i64, frame: &FrameSnapshot, origin: [f32; 2]) {
    if FOCUSING.lock().unwrap_or_else(|p| p.into_inner()).is_some() {
        return;
    }
    let focused = frame.frame.nodes.iter().find_map(|node| {
        let input = node.input.as_ref()?;
        let token = input.edit_token.filter(|t| *t > 0)?;
        (input.enabled && input.ime.picker.is_none()).then(|| {
            let state = input
                .edit
                .as_ref()
                .map(|e| serde_json::to_value(e).unwrap_or_default());
            (
                node.identity.clone(),
                token,
                ime_of!(input),
                state,
                input.value.clone(),
                input.raise_keyboard,
                cursor_on_screen(
                    input.geometry.as_ref().map(|g| g.caret),
                    frame.scale,
                    origin,
                ),
            )
        })
    });
    let current = MIRROR.lock().unwrap_or_else(|p| p.into_inner()).clone();
    match (focused, current) {
        (None, Some(m)) if m.page == page => {
            drop_connection(page);
        }
        (Some((identity, token, ime, state, .., cursor)), Some(m))
            if m.page == page && m.identity == identity && m.token == token =>
        {
            mirror(|m| {
                m.configure(ime);
                m.cursor = cursor;
                if m.in_flight == 0
                    && let Some(state) = &state
                {
                    m.take_state(state);
                }
            });
            os::update();
        }
        (Some((identity, token, ime, state, value, raise, cursor)), current)
            if takes(
                page,
                current.as_ref().map(|m| m.page),
                raise,
                blurred(page, token),
            ) =>
        {
            let state = state.unwrap_or_else(|| json!({"text": value}));
            let mut mirror = Mirror::from_state(page, &identity, token, &state, Some(ime));
            mirror.cursor = cursor;
            others_let_go(page);
            connect(mirror);
        }
        _ => {}
    }
}

fn blurred(page: i64, token: u64) -> bool {
    let blurred = BLURRED.lock().unwrap_or_else(|p| p.into_inner());
    blurred.get(&page) == Some(&token)
}

/// `page` is about to take the input method: an editor of another page loses it and its focus. The
/// keyboard stays up for the next one.
fn others_let_go(page: i64) {
    let Some(other) = mirror(|m| m.page).filter(|other| *other != page) else {
        return;
    };
    leaving(other);
    let was = MIRROR.lock().unwrap_or_else(|p| p.into_inner()).take();
    if let Some(was) = was {
        pages::with(other, |host| host.caret(false, None));
        blur(other, was.identity, was.token);
    }
}

/// Main thread: the core ends the focus of an editor this side has let go.
fn blur(page: i64, identity: String, token: u64) {
    BLURRED
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .insert(page, token);
    let request = json!({"op": "blur", "identity": identity, "token": token});
    pages::with(page, move |host| {
        host.input(request.to_string(), move |_| {
            on_main(move || {
                pages::with(page, |host| host.redraw());
            });
        });
    });
}

fn connect(mirror: Mirror) {
    let (page, caret, proxied) = (mirror.page, mirror.caret(), mirror.proxied());
    *MIRROR.lock().unwrap_or_else(|p| p.into_inner()) = Some(mirror);
    pages::with(page, |host| host.caret(true, Some(caret)));
    let kept = if proxied {
        os::release()
    } else {
        os::attach(true)
    };
    if kept {
        *CHANGED.lock().unwrap_or_else(|p| p.into_inner()) = Some(Instant::now());
    }
}

/// When the keyboard last went from one editor straight to another.
static CHANGED: Mutex<Option<Instant>> = Mutex::new(None);

/// Whether a keyboard that hides now does so only to come back as another kind, for the next
/// editor: the session with the input method goes on.
pub(crate) fn keyboard_returns(page: i64) -> bool {
    let changed = *CHANGED.lock().unwrap_or_else(|p| p.into_inner());
    editing(page) && changed.is_some_and(|changed| changed.elapsed() < Duration::from_secs(1))
}

/// The autofill proxy of editor `identity` holds `text`: what was typed into it, or what Password
/// Vault filled. A field other than the focused one takes its text with no focus move.
pub(crate) fn proxy_text(page: i64, identity: &str, text: &str) {
    if FOCUSING.lock().unwrap_or_else(|p| p.into_inner()).is_some() {
        let (identity, text) = (identity.to_owned(), text.to_owned());
        return on_main(move || proxy_text(page, &identity, &text));
    }
    let current = mirror_of(page, |m| m.identity == identity).unwrap_or(false);
    if current {
        let edits = mirror_of(page, |m| {
            (String::from_utf16_lossy(&m.text) != text).then(|| replace_all_edits(m, text))
        })
        .flatten();
        if let Some(edits) = edits {
            send(page, edits);
        }
        return;
    }
    let Some(frame) = pages::with(page, |host| host.snapshot()).flatten() else {
        return;
    };
    // An echo of the field's own value (the SDK setting its input) changes nothing.
    let holds = frame.frame.nodes.iter().any(|node| {
        node.identity == identity
            && node.input.as_ref().is_some_and(|input| {
                input
                    .edit
                    .as_ref()
                    .map_or(input.value.as_str(), |e| &e.text)
                    == text
            })
    });
    if holds {
        return;
    }
    let request = json!({"op": "fill", "fields": [{"identity": identity, "text": text}]});
    pages::with(page, |host| {
        host.input(request.to_string(), move |_| {
            on_main(move || {
                pages::with(page, |host| host.redraw());
            });
        });
    });
}

/// The return key in editor `identity`'s autofill proxy.
pub(crate) fn proxy_submit(page: i64, identity: &str) {
    if mirror_of(page, |m| m.identity == identity).unwrap_or(false) {
        typed(page, |_| Typed::Enter);
    }
}

/// Editor `identity`'s autofill proxy lost the keyboard (the back key, another app): the editor
/// blurs as when the IME goes.
pub(crate) fn proxy_blurred(page: i64, identity: &str) {
    if mirror_of(page, |m| m.identity == identity).unwrap_or(false) {
        disconnect(page);
    }
}

type AfterFocus = Box<dyn FnOnce(&mut Mirror) -> Vec<Value> + Send>;

/// Focus editor `identity` of frame `generation` for the keyboard (a tap or focus dispatch). A
/// tap at `point` (surface dp) puts the caret where it landed, or selects the word there.
pub(crate) fn focus_editor(
    page: i64,
    identity: &str,
    generation: u64,
    point: Option<[f32; 2]>,
    word: bool,
) {
    let Some(point) = point else {
        return focus(page, identity, generation, None);
    };
    let request = json!({
        "op": "hitTest", "identity": identity, "generation": generation,
        "point": point, "word": word,
    });
    let identity = identity.to_owned();
    pages::with(page, move |host| {
        host.input(request.to_string(), move |reply| {
            let selection = reply
                .and_then(|r| serde_json::from_str::<Value>(&r).ok())
                .and_then(|r| {
                    let s = &r["selection"];
                    Some((s[0].as_u64()? as u32, s[1].as_u64()? as u32))
                });
            on_main(move || {
                // Without a hit (a superseded frame) the field still focuses, caret at its end.
                let then = selection.map(|(start, end)| -> AfterFocus {
                    Box::new(move |m: &mut Mirror| select_edits(m, start, end))
                });
                focus(page, &identity, generation, then);
            });
        });
    });
}

/// Ask the core to focus editor `identity` of frame `generation`, then run `then` on the mirror.
fn focus(page: i64, identity: &str, generation: u64, then: Option<AfterFocus>) {
    leaving(page);
    others_let_go(page);
    *FOCUSING.lock().unwrap_or_else(|p| p.into_inner()) = Some(page);
    let request = json!({"op": "focus", "identity": identity, "generation": generation});
    let identity = identity.to_owned();
    let asked = pages::with(page, move |host| {
        host.input(request.to_string(), move |reply| {
            on_main(move || {
                forget_focusing(page);
                let reply: Value = reply
                    .and_then(|r| serde_json::from_str(&r).ok())
                    .unwrap_or_default();
                let (Some(token), Some(state)) = (reply["token"].as_u64(), reply.get("state"))
                else {
                    unused();
                    return resume(page);
                };
                let focusing = *FOCUSING.lock().unwrap_or_else(|p| p.into_inner());
                if !reaches(page, mirror(|m| m.page), focusing) {
                    // Another page took the input method while the core answered.
                    held(page, |held| held.input.clear());
                    return blur(page, identity, token);
                }
                let snapshot = pages::with(page, |host| host.snapshot()).flatten();
                let ime = snapshot.as_deref().and_then(|frame| {
                    let input = frame
                        .frame
                        .nodes
                        .iter()
                        .find(|n| n.identity == identity)?
                        .input
                        .as_ref()?;
                    Some(ime_of!(input))
                });
                connect(Mirror::from_state(page, &identity, token, state, ime));
                if let Some(then) = then
                    && let Some(edits) = mirror_of(page, then)
                    && !edits.is_empty()
                {
                    send(page, edits);
                }
                resume(page);
                pages::with(page, |host| host.redraw());
            });
        });
    });
    // Gone, the page never answers: a pending focus would hold every frame and edit back.
    if asked.is_none() {
        forget_focusing(page);
        unused();
    }
}

/// Ends the attachment when no editor has it and none is about to.
fn unused() {
    if mirror(|_| ()).is_none() && FOCUSING.lock().unwrap_or_else(|p| p.into_inner()).is_none() {
        os::detach();
    }
}

/// An accessibility or automation edit of the editor at frame `node`: replace its text, or with
/// `text` absent select `start..end` (-1, -1: the end).
pub(crate) fn edit_text(
    page: i64,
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
    if FOCUSING.lock().unwrap_or_else(|p| p.into_inner()).is_some() {
        return EditOutcome::NotReady;
    }
    let current = mirror_of(page, |m| m.identity == target.identity).unwrap_or(false);
    if current {
        let edits = mirror_of(page, |m| match text {
            Some(text) => Some(replace_all_edits(m, text)),
            None => {
                let (start, end) = if start == -1 && end == -1 {
                    (m.focus as i32, m.focus as i32)
                } else {
                    (start, end)
                };
                (m.boundary(start) && m.boundary(end))
                    .then(|| select_edits(m, start as u32, end as u32))
            }
        })
        .flatten();
        return match edits {
            Some(edits) => {
                send(page, edits);
                os::update();
                EditOutcome::Applied
            }
            None => EditOutcome::Failed,
        };
    }
    let length = input.value.encode_utf16().count() as i32;
    if text.is_none() {
        let (s, e) = if start == -1 && end == -1 {
            (length, length)
        } else {
            (start, end)
        };
        if s < 0 || e < 0 || s > length || e > length {
            return EditOutcome::Failed;
        }
    }
    let text = text.map(str::to_owned);
    focus(
        page,
        &target.identity,
        frame.generation.get(),
        Some(Box::new(move |m: &mut Mirror| match &text {
            Some(text) => replace_all_edits(m, text),
            None => {
                let at = m.text.len() as u32;
                let (s, e) = if start == -1 && end == -1 {
                    (at, at)
                } else {
                    (start as u32, end as u32)
                };
                select_edits(m, s, e)
            }
        })),
    );
    EditOutcome::Applied
}

/// An activation ends text input on page `page`: detach the keyboard and blur the editor in the
/// core, so a frame drawn before it saw the blur does not raise the keyboard again.
pub(crate) fn disconnect(page: i64) {
    leaving(page);
    let Some(was) = drop_connection(page) else {
        return;
    };
    blur(page, was.identity, was.token);
}

/// Page `page` holds the input method's connection.
pub(crate) fn editing(page: i64) -> bool {
    MIRROR
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .as_ref()
        .is_some_and(|m| m.page == page)
}

/// The focused editor went away: detach the keyboard; the core already knows.
fn drop_connection(page: i64) -> Option<Mirror> {
    let was = MIRROR
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .take_if(|m| m.page == page);
    if was.is_some() {
        os::detach();
        pages::with(page, |host| host.caret(false, None));
    }
    was
}

/// The page ended: drop the connection without telling the core.
pub(crate) fn reset(page: i64) {
    hold(page, Hold::Drop);
    BLURRED
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .remove(&page);
    MIRROR
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .take_if(|m| m.page == page);
    unused();
}

/// The OHOS input method controller over the mirror.
mod os {
    use super::*;

    struct Connection {
        proxy: *mut sys::InputMethod_InputMethodProxy,
        /// The caret rect the IME last got.
        cursor: Option<[f64; 4]>,
        /// The enter key and text type the IME last got.
        config: (i32, i32),
    }
    // SAFETY: an IPC proxy the IME service allows from any thread.
    unsafe impl Send for Connection {}

    static CONNECTION: Mutex<Option<Connection>> = Mutex::new(None);

    /// The page each editor proxy was made for, by the proxy's address. Apart from `CONNECTION`,
    /// which stays locked while the input method calls back during an attach.
    static EDITORS: Mutex<BTreeMap<usize, i64>> = Mutex::new(BTreeMap::new());

    fn editors<T>(work: impl FnOnce(&mut BTreeMap<usize, i64>) -> T) -> T {
        work(&mut EDITORS.lock().unwrap_or_else(|p| p.into_inner()))
    }

    fn page_of(editor: *mut sys::InputMethod_TextEditorProxy) -> Option<i64> {
        editors(|editors| editors.get(&(editor as usize)).copied())
    }

    /// The connected editor, as far as `editor` was made for its page.
    fn seen<T>(
        editor: *mut sys::InputMethod_TextEditorProxy,
        work: impl FnOnce(&mut Mirror) -> T,
    ) -> Option<T> {
        mirror_of(page_of(editor)?, work)
    }

    /// Any thread: hands `input` to the page `editor` was made for, whatever is connected by then.
    fn report(
        editor: *mut sys::InputMethod_TextEditorProxy,
        input: impl FnOnce(u64) -> Typed + Send + 'static,
    ) {
        if let Some(page) = page_of(editor) {
            on_main(move || typed(page, input));
        }
    }

    static PROXIES: Mutex<Turns<usize>> = Mutex::new(Turns::new());

    /// The editor proxy for the next attachment, with every callback. None is ever destroyed: an
    /// input method that ends by itself (a system window opened) answers as detached and still
    /// calls the last one later.
    fn next_editor() -> Option<*mut sys::InputMethod_TextEditorProxy> {
        let mut proxies = PROXIES.lock().unwrap_or_else(|p| p.into_inner());
        proxies.take(create_editor).map(|editor| editor as _)
    }

    fn create_editor() -> Option<usize> {
        // SAFETY: a new proxy of ours; the callbacks are for its type.
        unsafe {
            let editor = sys::OH_TextEditorProxy_Create();
            if editor.is_null() {
                return None;
            }
            sys::OH_TextEditorProxy_SetGetTextConfigFunc(editor, get_text_config);
            sys::OH_TextEditorProxy_SetInsertTextFunc(editor, insert_text);
            sys::OH_TextEditorProxy_SetDeleteForwardFunc(editor, delete_forward);
            sys::OH_TextEditorProxy_SetDeleteBackwardFunc(editor, delete_backward);
            sys::OH_TextEditorProxy_SetSendKeyboardStatusFunc(editor, keyboard_status);
            sys::OH_TextEditorProxy_SetSendEnterKeyFunc(editor, enter);
            sys::OH_TextEditorProxy_SetMoveCursorFunc(editor, move_cursor);
            sys::OH_TextEditorProxy_SetHandleSetSelectionFunc(editor, set_selection);
            sys::OH_TextEditorProxy_SetHandleExtendActionFunc(editor, extend_action);
            sys::OH_TextEditorProxy_SetGetLeftTextOfCursorFunc(editor, left_of_cursor);
            sys::OH_TextEditorProxy_SetGetRightTextOfCursorFunc(editor, right_of_cursor);
            sys::OH_TextEditorProxy_SetGetTextIndexAtCursorFunc(editor, index_at_cursor);
            sys::OH_TextEditorProxy_SetReceivePrivateCommandFunc(editor, private_command);
            sys::OH_TextEditorProxy_SetSetPreviewTextFunc(editor, set_preview);
            sys::OH_TextEditorProxy_SetFinishTextPreviewFunc(editor, finish_preview);
            Some(editor as usize)
        }
    }

    fn text_type(m: &Mirror) -> i32 {
        match m.fill {
            Fill::Username => return 10,
            Fill::NewPassword => return 11,
            Fill::OneTimeCode => return 13,
            Fill::CurrentPassword | Fill::None => {}
        }
        if m.secure {
            return if matches!(m.keyboard, Keyboard::Number | Keyboard::Decimal) {
                8
            } else {
                7
            };
        }
        match m.keyboard {
            _ if m.multiline => 1,
            Keyboard::Number => 2,
            Keyboard::Decimal => 12,
            Keyboard::Phone => 3,
            Keyboard::Email => 5,
            Keyboard::Text | Keyboard::Search => 0,
        }
    }

    fn enter_key(m: &Mirror) -> i32 {
        match m.return_key {
            ReturnKey::Newline => 8,
            ReturnKey::Done => 6,
            ReturnKey::Go => 2,
            ReturnKey::Next => 5,
            ReturnKey::Previous => 7,
            ReturnKey::Search => 3,
            ReturnKey::Send => 4,
        }
    }

    unsafe extern "C" fn get_text_config(
        editor: *mut sys::InputMethod_TextEditorProxy,
        config: *mut sys::InputMethod_TextConfig,
    ) {
        let Some((kind, enter, start, end)) = seen(editor, |m| {
            (
                text_type(m),
                enter_key(m),
                m.anchor.min(m.focus),
                m.anchor.max(m.focus),
            )
        }) else {
            return;
        };
        // SAFETY: ArkUI's live config for this call.
        unsafe {
            sys::OH_TextConfig_SetInputType(config, kind);
            sys::OH_TextConfig_SetEnterKeyType(config, enter);
            sys::OH_TextConfig_SetPreviewTextSupport(config, true);
            sys::OH_TextConfig_SetSelection(config, start as i32, end as i32);
        }
    }

    unsafe extern "C" fn insert_text(
        editor: *mut sys::InputMethod_TextEditorProxy,
        text: *const u16,
        length: usize,
    ) {
        // SAFETY: `length` UTF-16 units at `text` for this call.
        let units = unsafe { std::slice::from_raw_parts(text, length) };
        if let Ok(text) = String::from_utf16(units) {
            report(editor, |_| Typed::Insert(text));
        }
    }

    unsafe extern "C" fn delete_backward(
        editor: *mut sys::InputMethod_TextEditorProxy,
        length: i32,
    ) {
        report(editor, move |_| Typed::Delete {
            before: length,
            after: 0,
        });
    }

    unsafe extern "C" fn delete_forward(
        editor: *mut sys::InputMethod_TextEditorProxy,
        length: i32,
    ) {
        report(editor, move |_| Typed::Delete {
            before: 0,
            after: length,
        });
    }

    unsafe extern "C" fn keyboard_status(_: *mut sys::InputMethod_TextEditorProxy, _: i32) {}

    unsafe extern "C" fn enter(editor: *mut sys::InputMethod_TextEditorProxy, _: i32) {
        report(editor, |_| Typed::Enter);
    }

    unsafe extern "C" fn move_cursor(
        editor: *mut sys::InputMethod_TextEditorProxy,
        direction: i32,
    ) {
        let key = match direction {
            1 => CaretKey::Up,
            2 => CaretKey::Down,
            3 => CaretKey::Left,
            4 => CaretKey::Right,
            _ => return,
        };
        report(editor, move |_| Typed::Caret(key));
    }

    unsafe extern "C" fn set_selection(
        editor: *mut sys::InputMethod_TextEditorProxy,
        start: i32,
        end: i32,
    ) {
        report(editor, move |editor| Typed::Select { editor, start, end });
    }

    unsafe extern "C" fn extend_action(editor: *mut sys::InputMethod_TextEditorProxy, action: i32) {
        if let Some(action) = extended(action) {
            report(editor, move |_| Typed::Menu(action));
        }
    }

    fn around(
        editor: *mut sys::InputMethod_TextEditorProxy,
        count: i32,
        left: bool,
        out: *mut u16,
        length: *mut usize,
    ) {
        let units = seen(editor, |m| {
            let caret = m.caret_at();
            let count = count.max(0) as usize;
            if left {
                m.text[caret.saturating_sub(count)..caret].to_vec()
            } else {
                let end = (m.anchor.max(m.focus) as usize).min(m.text.len());
                m.text[end..(end + count).min(m.text.len())].to_vec()
            }
        })
        .unwrap_or_default();
        // SAFETY: the IME's buffer holds `*length` units on entry.
        unsafe {
            let n = units.len().min(*length);
            std::ptr::copy_nonoverlapping(units.as_ptr(), out, n);
            *length = n;
        }
    }

    unsafe extern "C" fn left_of_cursor(
        editor: *mut sys::InputMethod_TextEditorProxy,
        count: i32,
        out: *mut u16,
        length: *mut usize,
    ) {
        around(editor, count, true, out, length);
    }

    unsafe extern "C" fn right_of_cursor(
        editor: *mut sys::InputMethod_TextEditorProxy,
        count: i32,
        out: *mut u16,
        length: *mut usize,
    ) {
        around(editor, count, false, out, length);
    }

    unsafe extern "C" fn index_at_cursor(editor: *mut sys::InputMethod_TextEditorProxy) -> i32 {
        seen(editor, |m| m.caret_at() as i32).unwrap_or(0)
    }

    unsafe extern "C" fn private_command(
        _: *mut sys::InputMethod_TextEditorProxy,
        _: *mut *mut sys::InputMethod_PrivateCommand,
        _: usize,
    ) -> i32 {
        0
    }

    unsafe extern "C" fn set_preview(
        editor: *mut sys::InputMethod_TextEditorProxy,
        text: *const u16,
        length: usize,
        start: i32,
        end: i32,
    ) -> i32 {
        // SAFETY: `length` UTF-16 units at `text` for this call.
        let units = unsafe { std::slice::from_raw_parts(text, length) };
        if let Ok(text) = String::from_utf16(units) {
            report(editor, move |editor| Typed::Preview {
                editor,
                text,
                start,
                end,
            });
        }
        0
    }

    unsafe extern "C" fn finish_preview(editor: *mut sys::InputMethod_TextEditorProxy) {
        report(editor, |editor| Typed::FinishPreview { editor });
    }

    /// Main thread: attach the IME to the mirrored editor, with its keyboard if `show`; whether it
    /// goes on from another editor. Each editor attaches, as ArkUI's own fields do: the IME reads its text
    /// config only then. The attachment before is replaced, not detached, which would hide the
    /// keyboard: a finger on its keys then meets the page.
    pub(super) fn attach(show: bool) -> bool {
        let mut connection = CONNECTION.lock().unwrap_or_else(|p| p.into_inner());
        let Some(editor) = next_editor() else {
            drop(connection);
            log::warn!(target: "lingxia_view", "VIEW_INPUT: no text editor proxy");
            return release();
        };
        // SAFETY: the proxy has every callback and is never destroyed.
        unsafe {
            if let Some(page) = mirror(|m| m.page) {
                editors(|editors| editors.insert(editor as usize, page));
            }
            let options = sys::OH_AttachOptions_Create(show);
            let mut proxy = std::ptr::null_mut();
            let code = sys::OH_InputMethodController_Attach(editor, options, &mut proxy);
            sys::OH_AttachOptions_Destroy(options);
            if code != 0 || proxy.is_null() {
                drop(connection);
                log::warn!(target: "lingxia_view", "VIEW_INPUT: input method attach failed ({code})");
                return release();
            }
            let before = connection.replace(Connection {
                proxy,
                cursor: None,
                config: mirror(|m| (enter_key(m), text_type(m))).unwrap_or_default(),
            });
            drop(connection);
            editors(|editors| editors.retain(|known, _| *known == editor as usize));
            update();
            before.is_some()
        }
    }

    pub(super) fn rejoin() {
        update();
        let gone = CONNECTION
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .is_none();
        if gone {
            attach(false);
        }
    }

    /// The mirror changed outside the IME (a frame, an automation edit): tell the IME.
    pub(super) fn update() {
        let mut guard = CONNECTION.lock().unwrap_or_else(|p| p.into_inner());
        let Some(connection) = guard.as_mut() else {
            return;
        };
        let Some((mut text, start, end, cursor, config)) = mirror(|m| {
            (
                m.text.clone(),
                m.anchor.min(m.focus) as i32,
                m.anchor.max(m.focus) as i32,
                m.cursor,
                (enter_key(m), text_type(m)),
            )
        }) else {
            return;
        };
        if config != connection.config {
            connection.config = config;
            // SAFETY: a live controller proxy.
            let code = unsafe {
                sys::OH_InputMethodProxy_NotifyConfigurationChange(
                    connection.proxy,
                    config.0,
                    config.1,
                )
            };
            if code != 0 {
                log::warn!(target: "lingxia_view", "VIEW_INPUT: input method configuration refused ({code})");
            }
        }
        // SAFETY: a live controller proxy; the text outlives the call.
        let code = unsafe {
            sys::OH_InputMethodProxy_NotifySelectionChange(
                connection.proxy,
                text.as_mut_ptr(),
                text.len(),
                start,
                end,
            )
        };
        if code == DETACHED {
            // The IME went to another input; the next focus attaches again.
            log::warn!(target: "lingxia_view", "VIEW_INPUT: input method detached from the editor");
            *guard = None;
            return;
        }
        if cursor.is_some() && cursor != connection.cursor {
            connection.cursor = cursor;
            let [left, top, width, height] = cursor.unwrap_or_default();
            // SAFETY: a live controller proxy; the cursor info is ours until destroyed.
            unsafe {
                let info = sys::OH_CursorInfo_Create(left, top, width, height);
                if !info.is_null() {
                    let code = sys::OH_InputMethodProxy_NotifyCursorUpdate(connection.proxy, info);
                    log::debug!(target: "lingxia_view", "ime cursor {left:.0},{top:.0} {width:.0}x{height:.0} ({code})");
                    sys::OH_CursorInfo_Destroy(info);
                }
            }
        }
    }

    /// `IME_ERR_DETACHED`: the proxy no longer holds the input method.
    const DETACHED: i32 = 12800009;

    /// Leave the IME to an ArkUI input, which attaches by itself; false when nothing was attached.
    pub(super) fn release() -> bool {
        let Some(connection) = CONNECTION.lock().unwrap_or_else(|p| p.into_inner()).take() else {
            return false;
        };
        // SAFETY: the controller proxy `attach` got; the system checks that it is still its own.
        unsafe { sys::OH_InputMethodController_Detach(connection.proxy) };
        editors(BTreeMap::clear);
        true
    }

    pub(super) fn detach() {
        let Some(connection) = CONNECTION.lock().unwrap_or_else(|p| p.into_inner()).take() else {
            return;
        };
        // SAFETY: as in `release`.
        unsafe {
            sys::OH_InputMethodProxy_HideKeyboard(connection.proxy);
            sys::OH_InputMethodController_Detach(connection.proxy);
        }
        editors(BTreeMap::clear);
    }
}
