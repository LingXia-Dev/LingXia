//! Interaction effects and the worker dispatch they queue.
use super::{Guard, Inner};
use crate::interaction::view::{Dispatch, EditorTouch, Effect};
use crate::platform::{ClipboardDone, PlatformAdapter};
use crate::session::ViewSession;
use crate::session::lifecycle::{CommitTicket, PageTicket};
use std::sync::Arc;
use std::sync::atomic::Ordering;

pub(super) type Activation = Box<dyn FnOnce(&mut ViewSession) -> Result<bool, String> + Send>;

/// An `onPointer`, `onPinch` or `onWheel` call for the View.
pub(super) struct InputReport {
    commit: CommitTicket,
    handle: u64,
    identity: String,
    event: InputEvent,
}

pub(super) enum InputEvent {
    Pointer(crate::interaction::view::PointerReport),
    Pinch(crate::interaction::view::PinchReport),
    Wheel(crate::interaction::view::WheelReport),
}

impl InputReport {
    /// Which stream a waiting `move` belongs to: one per element and pointer, pinch or wheel.
    fn same_stream(&self, other: &Self) -> bool {
        self.identity == other.identity
            && match (&self.event, &other.event) {
                (InputEvent::Pointer(a), InputEvent::Pointer(b)) => a.pointer_id == b.pointer_id,
                (InputEvent::Pinch(_), InputEvent::Pinch(_))
                | (InputEvent::Wheel(_), InputEvent::Wheel(_)) => true,
                _ => false,
            }
    }

    /// Folds `next`, a newer `move` of the same stream, into this waiting one.
    fn merge(&mut self, next: Self) {
        match (&mut self.event, &next.event) {
            (InputEvent::Pointer(a), InputEvent::Pointer(b)) => a.merge(b),
            (InputEvent::Pinch(a), InputEvent::Pinch(b)) => a.merge(b),
            (InputEvent::Wheel(a), InputEvent::Wheel(b)) => a.merge(b),
            _ => return,
        }
        self.commit = next.commit;
        self.handle = next.handle;
    }

    fn kind(&self) -> crate::session::InputKind {
        match self.event {
            InputEvent::Pointer(_) => crate::session::InputKind::Pointer,
            InputEvent::Pinch(_) => crate::session::InputKind::Pinch,
            InputEvent::Wheel(_) => crate::session::InputKind::Wheel,
        }
    }

    fn payload(&self) -> String {
        match &self.event {
            InputEvent::Pointer(event) => serde_json::to_string(event),
            InputEvent::Pinch(event) => serde_json::to_string(event),
            InputEvent::Wheel(event) => serde_json::to_string(event),
        }
        .unwrap_or_default()
    }
}

/// What one queued input did: the clicks it ran and whether the View changed.
type Ran = Option<Result<(Vec<crate::session::ClickRecord>, bool), String>>;

/// Main-thread follow-up of one queued input; `rendered` when the frame that ran it
/// already shows its change.
type Done<A> = Box<dyn FnOnce(&Arc<Inner<A>>, Ran, Shows) + Send>;

/// Where what an input changed shows.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Shows {
    /// In the frame that ran the input.
    Here,
    /// In a frame still to come.
    Next,
    /// It changed nothing that is drawn.
    Nowhere,
}

/// Input waiting for the worker.
pub(super) struct Queued<A: PlatformAdapter> {
    page: PageTicket,
    /// The input-method requests sent before it, which run first: a handler reads what was typed.
    after: u64,
    /// `run` calls the page's handler: `Ok(true)` says it ran, not that it changed anything.
    event: bool,
    run: Activation,
    done: Done<A>,
}

/// Queued input a worker job ran, for the main thread.
pub(super) struct InputRun<A: PlatformAdapter> {
    ran: Vec<(Done<A>, Ran)>,
    /// The page whose View some input changed.
    pub(super) changed: Option<PageTicket>,
    /// Some input drew on a canvas: a frame repaints it without rendering the View.
    pub(super) canvas: bool,
    /// A handler that changed nothing asked for `haptics()`: no frame carries it, so it plays now.
    haptic: Option<crate::interaction::view::HapticKind>,
    pub(super) update: Result<super::bridge::Drained, String>,
}

impl<A: PlatformAdapter> Inner<A> {
    /// Run host-owned effects and hand the rest to the adapter, in order.
    pub(super) fn deliver(self: &Arc<Self>, mut effects: Vec<Effect>) {
        // Pointer, keys, assistive input and frames all hand drag releases over here.
        self.drag_later();
        self.reorder_later();
        self.select_scroll_later();
        self.snap_later();
        self.queue_edits(&mut effects);
        // Every input and presented frame passes here, so a held popover pauses at once.
        self.sync_autoclose();
        self.sync_timers();
        self.time_frame();
        if effects.is_empty() {
            return;
        }
        let mut platform = Vec::new();
        let mut events = Vec::new();
        let (mut redraw, mut dispatch, mut number) = (false, false, false);
        let mut press = None;
        let mut focus = None;
        let mut interest = None;
        for effect in effects {
            match effect {
                // A styled `<select>` repaints its `focus:` delta in the session; the ring still
                // draws. An indicator control rings itself in the scene instead.
                Effect::FocusRing { node, visible } => {
                    let (styled, own, trigger) = {
                        let main = self.main();
                        let trigger = main
                            .interaction
                            .frame()
                            .and_then(|frame| frame.nodes.get(node))
                            .filter(|node| node.interest_for.is_some())
                            .map(|node| node.identity.to_string());
                        (
                            main.interaction.styled_focus(node),
                            main.interaction.rings_itself(node),
                            trigger,
                        )
                    };
                    focus = Some((styled, visible));
                    // Only focus a key moved shows a hint: a dialog that takes focus
                    // for a tap that opened it is no request for one.
                    interest = Some(trigger.filter(|_| visible));
                    platform.push(if own || !visible {
                        Effect::ClearFocusRing
                    } else {
                        effect
                    });
                }
                Effect::ClearFocusRing => {
                    focus = Some((None, false));
                    interest = Some(None);
                    platform.push(effect);
                }
                Effect::Redraw => redraw = true,
                Effect::Dispatch => dispatch = true,
                Effect::Number => number = true,
                Effect::Accessibility(event) => events.push(event),
                // `active:` styles repaint in the session; only the transition is sent.
                Effect::Press {
                    styled: true,
                    identity,
                    ..
                } => press = Some(Some(identity)),
                Effect::ClearPress => {
                    press = Some(None);
                    platform.push(Effect::ClearPress);
                }
                other => platform.push(other),
            }
        }
        if !platform.is_empty() {
            self.adapter.apply(&platform);
        }
        if !events.is_empty() {
            self.adapter.announce(&events);
        }
        if let Some(identity) = press {
            self.set_pressed(identity);
        }
        if let Some((identity, visible)) = focus {
            self.set_control_focus(identity, visible);
        }
        if let Some(trigger) = interest {
            self.interest_focused(trigger);
        }
        if dispatch {
            self.drain_dispatch();
        }
        if number {
            self.drain_number();
        }
        if redraw {
            self.schedule();
        }
    }

    fn set_pressed(self: &Arc<Self>, identity: Option<String>) {
        let hovered = {
            let mut main = self.main();
            if main.styled_press == identity {
                return;
            }
            main.styled_press = identity.clone();
            main.styled_hover.clone()
        };
        self.apply_pointer_state(identity, hovered);
    }

    /// A fine pointer at a logical point, or gone: elements it crossed hear enter or leave.
    /// `moved` is false when content moved under a still pointer: crossings, but no move event.
    pub(super) fn pointer_crossing(self: &Arc<Self>, point: Option<[f32; 2]>, moved: bool) {
        let (effects, glass_repaint) = {
            let mut main = self.main();
            let mut effects = main.interaction.pointer_crossing(point);
            let mut glass_repaint = false;
            if moved {
                effects.extend(main.interaction.pointer_hover(point));
                if main.has_liquid_glass && main.glass_pointer != point {
                    glass_repaint = main.glass_lights.local(main.glass_pointer)
                        != main.glass_lights.local(point);
                    main.glass_pointer = point;
                }
            }
            (effects, glass_repaint)
        };
        self.deliver(effects);
        if glass_repaint {
            self.schedule();
        }
    }

    pub(super) fn set_hovered(self: &Arc<Self>, identity: Option<String>) {
        let pressed = {
            let mut main = self.main();
            if main.styled_hover == identity {
                return;
            }
            main.styled_hover = identity.clone();
            main.styled_press.clone()
        };
        self.apply_pointer_state(pressed, identity);
    }

    fn apply_pointer_state(self: &Arc<Self>, pressed: Option<String>, hovered: Option<String>) {
        self.work(
            Guard::Page(self.lifecycle.page()),
            move |_, session| Ok(session.set_pointer_state(pressed.as_deref(), hovered.as_deref())),
            |inner, result| match result {
                Some(Ok(true)) => inner.schedule(),
                Some(Err(error)) => inner.fail(error),
                _ => {}
            },
        );
    }

    fn set_control_focus(self: &Arc<Self>, identity: Option<String>, visible: bool) {
        {
            let mut main = self.main();
            let state = (identity.clone(), visible);
            if main.styled_focus == state {
                return;
            }
            main.styled_focus = state;
        }
        self.work(
            Guard::Page(self.lifecycle.page()),
            move |_, session| session.set_control_focus_visible(identity.as_deref(), visible),
            |inner, result| match result {
                Some(Ok(true)) => inner.schedule(),
                Some(Err(error)) => inner.fail(error),
                _ => {}
            },
        );
    }

    /// Resolve activations against the presented frame and queue them for the worker at
    /// once, also while a frame is in flight: input never waits for an idle moment.
    pub(super) fn drain_dispatch(self: &Arc<Self>) {
        let (dispatches, dropped, snapshot, paragraph, pointers_down) = {
            let mut main = self.main();
            if main.disposed {
                return;
            }
            let dispatches = main.interaction.take_dispatch();
            (
                dispatches,
                main.interaction.take_dropped(),
                main.snapshot.clone(),
                main.interaction.selecting_paragraph(),
                main.interaction.pointers_down(),
            )
        };
        let page = self.lifecycle.page();
        for dropped in dropped {
            self.report_dropped(
                page,
                &dropped.identity,
                dropped.reason,
                dropped.commit,
                dropped.frame,
            );
        }
        for dispatch in dispatches {
            match dispatch {
                Dispatch::Editor { node, commit, .. }
                    if let Some(identity) = snapshot.as_ref().and_then(|snapshot| {
                        let node = snapshot.frame.nodes.get(node)?;
                        node.input.as_ref()?.attributes.picker.as_ref()?;
                        Some(node.identity.clone())
                    }) =>
                {
                    // A date or time editor opens the View's own picker; no input method connects.
                    self.activate(
                        page,
                        false,
                        Box::new(move |session| session.open_picker(commit, &identity)),
                    );
                }
                Dispatch::Editor {
                    touch: Some(EditorTouch::Word),
                    ..
                } => {
                    if let Some(snapshot) = &snapshot {
                        self.editor_word_touched(dispatch, snapshot.clone());
                    }
                }
                Dispatch::Editor {
                    node,
                    commit,
                    point,
                    word,
                    touch,
                    keyboard,
                } => {
                    if let Some(snapshot) = &snapshot {
                        // Queued ahead of the focus request the adapter is about to send.
                        if keyboard && let Some(editor) = snapshot.frame.nodes.get(node) {
                            let identity = editor.identity.to_string();
                            let select_all = editor
                                .input
                                .as_ref()
                                .is_some_and(|input| !input.ime.multiline);
                            self.work(
                                Guard::Page(page),
                                move |_, session| {
                                    session.enter_editor_by_keyboard(identity, select_all);
                                    Ok(())
                                },
                                |_, _| {},
                            );
                        }
                        let editor = snapshot.frame.nodes.get(node);
                        // Ahead of the adapter's own request, which moves the caret.
                        if touch == Some(EditorTouch::Tap)
                            && let (Some(editor), Some(point)) = (editor, point)
                        {
                            self.editor_tapped(editor, commit, point);
                        }
                        self.adapter.focus(&dispatch, snapshot);
                        let held = touch == Some(EditorTouch::Hold);
                        if (word && touch.is_some() || held)
                            && let Some(editor) = editor
                        {
                            self.request_editor_menu(editor.identity.to_string(), held);
                        }
                    }
                }
                Dispatch::SelectEditor {
                    commit,
                    identity,
                    from,
                    to,
                } => self.activate_key(
                    page,
                    false,
                    Box::new(move |session| {
                        session.select_editor(commit, &identity, from, to, paragraph)
                    }),
                    |_| {},
                ),
                Dispatch::Click {
                    commit,
                    handle,
                    point,
                    click,
                } => {
                    let clicked = snapshot.as_ref().and_then(|snapshot| {
                        snapshot
                            .frame
                            .nodes
                            .iter()
                            .find(|node| node.on_click == Some(handle))
                    });
                    // An option in the list the focused field controls (a combobox's) keeps
                    // the field editing: no blur closes the list before the option's click.
                    let in_controlled_list =
                        snapshot
                            .as_ref()
                            .zip(clicked)
                            .is_some_and(|(snapshot, clicked)| {
                                controlled_by_focused_editor(&snapshot.frame.nodes, clicked)
                            });
                    // A `keepFocus` button (a format bar's) leaves the caret and keyboard too.
                    if !in_controlled_list && !clicked.is_some_and(|node| node.keeps_focus) {
                        self.adapter.activation();
                    }
                    let identity = clicked
                        .map(|node| node.identity.clone())
                        .unwrap_or_default();
                    self.activate_reporting(
                        page,
                        true,
                        identity.to_string(),
                        true,
                        Box::new(move |session| {
                            session.typing = Default::default();
                            session.click_control(commit, handle, &identity, point, click)
                        }),
                        |_, _| {},
                    );
                }
                Dispatch::ShowHint { identity } => self.interest_held(identity),
                Dispatch::SelectText {
                    commit,
                    identity,
                    point,
                } => {
                    self.adapter.activation();
                    self.activate(
                        page,
                        false,
                        Box::new(move |session| session.select_text(commit, &identity, point)),
                    );
                }
                Dispatch::DragSelectText {
                    commit,
                    identity,
                    from,
                    to,
                    fresh,
                } => {
                    self.adapter.activation();
                    self.activate(
                        page,
                        false,
                        Box::new(move |session| {
                            let selected = (!fresh && session.extend_text_selection(1, to)?)
                                || session.drag_select_text(commit, &identity, from, to)?;
                            if selected && paragraph {
                                session.expand_paragraphs();
                            }
                            Ok(selected)
                        }),
                    );
                }
                Dispatch::ExtendTextSelection {
                    which,
                    point,
                    region,
                    offset,
                } => {
                    self.activate(
                        page,
                        false,
                        Box::new(move |session| {
                            let selected = session.extend_text_selection_scrolled(
                                usize::from(which),
                                point,
                                &region,
                                offset,
                            )?;
                            if selected && paragraph && pointers_down {
                                session.expand_paragraphs();
                            }
                            Ok(selected)
                        }),
                    );
                }
                Dispatch::Select {
                    commit,
                    identity,
                    index,
                    value,
                } => self.activate(
                    page,
                    false,
                    Box::new(move |session| {
                        session.choose_option(commit, &identity, index, &value)
                    }),
                ),
                Dispatch::HeldSpace {
                    identity,
                    handle,
                    held,
                } => self.hear(
                    page,
                    Box::new(move |session| session.held_space(&identity, handle, held)),
                ),
                Dispatch::EditorKey {
                    commit,
                    handle,
                    identity,
                    key,
                    repeat,
                    commanded,
                } => {
                    let left = Arc::new(std::sync::atomic::AtomicBool::new(false));
                    let passed = left.clone();
                    self.activate_key(
                        page,
                        false,
                        Box::new(move |session| {
                            let run =
                                session.editor_key(commit, handle, &identity, key, commanded)?;
                            passed.store(run.left, Ordering::Release);
                            Ok(run.ran)
                        }),
                        move |inner| {
                            if left.load(Ordering::Acquire) {
                                inner.editor_key_left(key, repeat, page);
                            }
                        },
                    );
                }
                Dispatch::ScrollEditor { identity, key } => {
                    let still = Arc::new(std::sync::atomic::AtomicBool::new(false));
                    let stayed = still.clone();
                    let around = identity.clone();
                    self.activate_reporting(
                        page,
                        false,
                        String::new(),
                        false,
                        Box::new(move |session| {
                            let moved = session.scroll_editor(&identity, key)?;
                            stayed.store(!moved, Ordering::Release);
                            Ok(moved)
                        }),
                        move |inner, _| {
                            if still.load(Ordering::Acquire) {
                                let effects = inner.main().interaction.scroll_around(&around, key);
                                inner.deliver(effects);
                            }
                        },
                    );
                }
                Dispatch::SubmitEditor {
                    commit,
                    identity,
                    token,
                    key,
                } => self.activate_key(
                    page,
                    false,
                    Box::new(move |session| session.press_return(commit, &identity, token, key)),
                    |_| {},
                ),
                Dispatch::EditorCommand {
                    commit,
                    identity,
                    key,
                } => {
                    if let Some(command) = key.editor_command() {
                        self.command_editor(page, commit, identity, command);
                    }
                }
                Dispatch::ContextMenu {
                    commit,
                    handle,
                    identity,
                    payload,
                } => self.hear(
                    page,
                    Box::new(move |session| {
                        session.context_menu_event(commit, handle, &identity, &payload)
                    }),
                ),
                Dispatch::GridPage {
                    commit,
                    handle,
                    identity,
                    next,
                } => self.activate(
                    page,
                    false,
                    Box::new(move |session| {
                        session.grid_page_event(commit, handle, &identity, next)
                    }),
                ),
                Dispatch::BlurEditor { identity } => {
                    let blur: Activation = Box::new(move |session| session.blur_editor(&identity));
                    // Input behind a key must not reach the editor the key leaves.
                    if self.holds_input() {
                        self.activate_key(page, false, blur, |_| {});
                    } else {
                        self.activate(page, false, blur);
                    }
                }
                Dispatch::SnapChange {
                    commit,
                    handle,
                    region,
                    index,
                } => self.activate(
                    page,
                    false,
                    Box::new(move |session| session.snap_event(commit, handle, &region, index)),
                ),
                Dispatch::SliderPress {
                    commit,
                    handle,
                    identity,
                    pressed,
                } => {
                    let release = if pressed {
                        None
                    } else {
                        self.main().interaction.take_slider_release(&identity)
                    };
                    self.activate(
                        page,
                        false,
                        Box::new(move |session| {
                            let changed = release.map_or(Ok(false), |(change, value)| {
                                session.number_control(commit, change, &identity, value)
                            });
                            // A throwing change handler must still let go of the held press.
                            let reported = session.slider_press(commit, handle, &identity, pressed);
                            let changed = changed?;
                            Ok(reported? || changed)
                        }),
                    );
                }
                Dispatch::RepeatPress {
                    commit,
                    handle,
                    identity,
                    held,
                } => self.activate(
                    page,
                    false,
                    Box::new(move |session| session.repeat_press(commit, handle, &identity, held)),
                ),
                Dispatch::PointerEvent {
                    commit,
                    handle,
                    identity,
                    event,
                    latest,
                } => self.pointer_report(
                    page,
                    InputReport {
                        commit,
                        handle,
                        identity,
                        event: InputEvent::Pointer(event),
                    },
                    latest,
                ),
                Dispatch::PinchEvent {
                    commit,
                    handle,
                    identity,
                    event,
                } => {
                    let latest = event.phase == "move";
                    self.pointer_report(
                        page,
                        InputReport {
                            commit,
                            handle,
                            identity,
                            event: InputEvent::Pinch(event),
                        },
                        latest,
                    )
                }
                Dispatch::WheelEvent {
                    commit,
                    handle,
                    identity,
                    event,
                } => {
                    let latest = event.phase == "move";
                    self.pointer_report(
                        page,
                        InputReport {
                            commit,
                            handle,
                            identity,
                            event: InputEvent::Wheel(event),
                        },
                        latest,
                    )
                }
                Dispatch::PointerCrossing {
                    commit,
                    handle,
                    identity,
                    enter,
                } => self.hear(
                    page,
                    Box::new(move |session| {
                        session.pointer_crossing(commit, handle, &identity, enter)
                    }),
                ),
                Dispatch::FileDrop {
                    commit,
                    handle,
                    identity,
                    over,
                    payload,
                } => self.activate(
                    page,
                    false,
                    Box::new(move |session| {
                        session.file_drop_event(commit, handle, &identity, over, &payload)
                    }),
                ),
                Dispatch::Reorder {
                    commit,
                    handle,
                    identity,
                    order,
                    payload,
                } => self.activate(
                    page,
                    false,
                    Box::new(move |session| {
                        session.reorder_event(commit, handle, &identity, &order, &payload)
                    }),
                ),
                Dispatch::DragEvent {
                    commit,
                    handle,
                    identity,
                    payload,
                    settled,
                } => {
                    let element = identity.clone();
                    self.activate_reporting(
                        page,
                        false,
                        String::new(),
                        false,
                        Box::new(move |session| {
                            session.drag_event(commit, handle, &identity, &payload)
                        }),
                        move |inner, shows| {
                            if let Some(index) = settled {
                                inner.drag_settle_ran(&element, index, shows);
                            }
                        },
                    )
                }
                Dispatch::Escape { reason } => {
                    let escape: Activation = Box::new(move |session| session.escape(reason));
                    if reason == "escape" && self.editing() {
                        self.activate_key(page, false, escape, |_| {});
                    } else {
                        self.activate(page, false, escape);
                    }
                }
                Dispatch::KeyCommand { key, repeat } => {
                    let command: Activation =
                        Box::new(move |session| session.key_command(&key, repeat));
                    if self.editing() {
                        self.activate_key(page, true, command, |_| {});
                    } else {
                        self.hear(page, command);
                    }
                }
                Dispatch::PickerKey { key } => self.activate(
                    page,
                    false,
                    Box::new(move |session| session.picker_key(&key)),
                ),
                Dispatch::OpenSelect { commit, identity } => self.activate(
                    page,
                    false,
                    Box::new(move |session| session.open_select(commit, &identity)),
                ),
                Dispatch::ClearTextSelection => self.activate(
                    page,
                    false,
                    Box::new(|session| Ok(session.clear_text_selection())),
                ),
                reach @ Dispatch::Reach { .. } => self.reach(page, reach),
            }
        }
    }

    /// Run an activation; a changed View drains Logic actions and rebuilds.
    pub(super) fn activate(
        self: &Arc<Self>,
        page: PageTicket,
        announce: bool,
        activation: Activation,
    ) {
        self.activate_reporting(page, announce, String::new(), false, activation, |_, _| {});
    }

    /// Run the page's handler for an event: a frame follows only what it changed.
    pub(super) fn hear(self: &Arc<Self>, page: PageTicket, activation: Activation) {
        self.activate_reporting(page, false, String::new(), true, activation, |_, _| {});
    }

    /// Run an activation, or with `event` a handler, then `then` on the main thread with its
    /// result and where its change shows.
    pub(super) fn activate_then(
        self: &Arc<Self>,
        page: PageTicket,
        event: bool,
        activation: Activation,
        then: impl FnOnce(&Arc<Self>, Option<Result<bool, String>>, Shows) + Send + 'static,
    ) {
        self.main().activating += 1;
        self.queue_input(
            page,
            event,
            false,
            activation,
            Box::new(move |inner, result, shows| {
                inner.main().activating -= 1;
                let result = result.map(|result| result.map(|(_, changed)| changed));
                inner.activated(page, false, result.clone(), shows);
                then(inner, result, shows);
            }),
        );
    }

    /// Like `activate`, naming `identity` when the session refuses a superseded click; `then`
    /// runs on the main thread with where its change shows.
    pub(super) fn activate_reporting(
        self: &Arc<Self>,
        page: PageTicket,
        announce: bool,
        identity: String,
        event: bool,
        activation: Activation,
        then: impl FnOnce(&Arc<Self>, Shows) + Send + 'static,
    ) {
        let act = {
            let mut main = self.main();
            main.activating += 1;
            main.act_call.take()
        };
        self.queue_input(
            page,
            event,
            false,
            activation,
            Box::new(move |inner, result, shows| {
                inner.main().activating -= 1;
                let mut dropped = None;
                let result = result.map(|result| {
                    result.map(|(clicks, changed)| {
                        for click in clicks {
                            dropped = dropped.or(match click.outcome {
                                Ok(false) => Some("its callback is no longer registered"),
                                Err(reason) => Some(reason),
                                Ok(true) => None,
                            });
                            inner.report_click(page, &identity, &click);
                        }
                        changed
                    })
                });
                if let Some((call, css)) = act {
                    let outcome = match (&result, dropped) {
                        (Some(Err(error)), _) => Err(error.clone()),
                        (None, _) => Err("E_PAGE_NOT_READY: the page went away".into()),
                        (_, Some(reason)) => Err(format!("E_ACT_DROPPED: {css} {reason}")),
                        _ => Ok(serde_json::Value::Null),
                    };
                    if let Some(slot) = inner.main().automation_calls.get_mut(&call) {
                        *slot = Some(outcome);
                    }
                }
                inner.activated(page, announce, result, shows);
                then(inner, shows);
            }),
        );
    }

    /// `command` in an editor, asked for by something else than its platform's keyboard.
    pub(super) fn command_editor(
        self: &Arc<Self>,
        page: PageTicket,
        commit: crate::session::lifecycle::CommitTicket,
        identity: String,
        command: crate::text::input::Edit,
    ) {
        self.activate(
            page,
            true,
            Box::new(move |session| session.command_editor(commit, &identity, command)),
        );
    }

    /// `onPointer`, `onPinch` and `onWheel`. One `move` (or `hover`) is with the View at a time;
    /// newer ones wait, one per stream, folding into it (a pointer's positions into `samples`,
    /// a pinch's factors multiplied, a wheel's distances added), so a slow page never hears a
    /// backlog. Any other phase sends what waits first, so every stream keeps its order.
    fn pointer_report(self: &Arc<Self>, page: PageTicket, report: InputReport, latest: bool) {
        let waiting = {
            let mut main = self.main();
            if latest {
                if main.pointer_busy {
                    match main
                        .pointer_held
                        .iter_mut()
                        .find(|held| held.same_stream(&report))
                    {
                        Some(held) => held.merge(report),
                        None => main.pointer_held.push(report),
                    }
                    return;
                }
                main.pointer_busy = true;
                Vec::new()
            } else {
                std::mem::take(&mut main.pointer_held)
            }
        };
        for held in waiting {
            self.send_report(page, held, false);
        }
        self.send_report(page, report, latest);
    }

    fn send_report(self: &Arc<Self>, page: PageTicket, report: InputReport, latest: bool) {
        self.main().activating += 1;
        let (kind, payload) = (report.kind(), report.payload());
        let InputReport {
            commit,
            handle,
            identity,
            ..
        } = report;
        self.queue_input(
            page,
            true,
            latest,
            Box::new(move |session| {
                session.input_report(kind, commit, handle, &identity, &payload)
            }),
            Box::new(move |inner, result, shows| {
                let next = {
                    let mut main = inner.main();
                    main.activating -= 1;
                    if latest {
                        main.pointer_busy = false;
                        (!main.pointer_held.is_empty()).then(|| main.pointer_held.remove(0))
                    } else {
                        None
                    }
                };
                let result = result.map(|result| result.map(|(_, changed)| changed));
                inner.activated(page, false, result, shows);
                if let Some(report) = next {
                    inner.pointer_report(page, report, true);
                }
            }),
        );
    }

    /// Queue input for the worker; the next job of this page runs it before anything else.
    /// A `continuous` input (a `move` of a stream) is one of many: while builds are too slow to
    /// start after vsync, frames already built ahead show it a refresh later rather than being
    /// rebuilt for it, which would drop them and every refresh they were built for.
    fn queue_input(
        self: &Arc<Self>,
        page: PageTicket,
        event: bool,
        continuous: bool,
        run: Activation,
        done: Done<A>,
    ) {
        let after = self.main().requests_sent;
        self.input
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push_back(Queued {
                page,
                after,
                event,
                run,
                done,
            });
        let dropped = {
            // Two frames drawn before this input would only delay it; a fresh one replaces
            // both, as the session builds ahead only on a frame that will present.
            let mut main = self.main();
            let mut dropped = false;
            if !(continuous && main.builds_slow()) {
                main.input_seq += 1;
                if let Some(next) = main.next_prepared.take() {
                    main.release_input(next.input());
                    main.drop_prepared();
                    main.dirty = true;
                    dropped = true;
                }
            }
            dropped
        };
        // A frame starting now runs the input first; this job runs it if no frame did.
        self.revive();
        if dropped {
            self.schedule();
        } else {
            self.start_for_input();
        }
        self.work(
            Guard::Page(page),
            move |inner, session| {
                // Those before it ran, or went with their page.
                inner.requests_ran.fetch_max(after, Ordering::AcqRel);
                Ok(inner.run_input(session))
            },
            move |inner, result| match result {
                Some(Ok(run)) => inner.input_ran(run, false),
                Some(Err(error)) => {
                    inner.abandon_input(false);
                    if inner.lifecycle.is_current_page(page) {
                        inner.fail(error);
                    }
                }
                None => inner.abandon_input(true),
            },
        );
    }

    /// Run queued input against `session`, oldest first, up to one behind a letter that has not run:
    /// a frame may have been queued before both. Its own job runs that. Worker only.
    pub(super) fn run_input(self: &Arc<Self>, session: &mut ViewSession) -> InputRun<A> {
        self.set_loudness(session);
        let queued: Vec<_> = {
            let ran = self.requests_ran.load(Ordering::Acquire);
            let mut queue = self.input.lock().unwrap_or_else(|p| p.into_inner());
            let due = queue.iter().take_while(|queued| queued.after <= ran);
            let due = due.count();
            queue.drain(..due).collect()
        };
        let mut changed = None;
        let mut heard = false;
        let mut last = None;
        let mut ran = Vec::with_capacity(queued.len());
        let mut panicked = None;
        for Queued {
            page,
            after: _,
            event,
            run,
            done,
        } in queued
        {
            // After a native panic the page fails; what is left is answered, never dropped.
            if panicked.is_some() {
                ran.push((done, None));
                continue;
            }
            let current = self.lifecycle.is_current_page(page);
            let result = current.then(|| {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    #[cfg(test)]
                    {
                        let mut main = self.main();
                        if main.input_panics > 0 {
                            main.input_panics -= 1;
                            drop(main);
                            panic!("test fault while running input");
                        }
                    }
                    run(session).and_then(|changed| Ok(session.apply_picker_results()? || changed))
                }))
                .unwrap_or_else(|panic| {
                    let error = super::panics::describe(panic);
                    panicked = Some(error.clone());
                    Err(error)
                });
                let clicks = session.take_clicks();
                result.map(|c| (clicks, c))
            });
            if current {
                last = Some(page);
            }
            if matches!(result, Some(Ok((_, true)))) {
                heard = true;
                if !event || session.wants_render() {
                    changed = Some(page);
                } else {
                    // No frame ends the press this handler answered.
                    session.end_user_activation();
                }
            }
            ran.push((done, result));
        }
        // A timer, code after a handler's first `await` or a handler that failed does not answer what
        // it left. Asked only after input: what an earlier frame left waiting has asked for its own.
        if changed.is_none() && panicked.is_none() && last.is_some() && session.wants_render() {
            changed = last;
        }
        let haptic = if changed.is_none() && panicked.is_none() && !ran.is_empty() {
            session.take_haptic().ok().flatten()
        } else {
            None
        };
        let update = if let Some(error) = panicked {
            Err(error)
        } else if heard || (last.is_some() && !session.bridge_idle()) {
            // No frame need follow that would send what the page asks of Logic.
            self.drained(session)
        } else {
            Ok(None)
        };
        InputRun {
            ran,
            changed,
            canvas: session.canvas_due(),
            haptic,
            update,
        }
    }

    /// Finish queued input on the main thread; `rendered` when the frame that ran it
    /// already rebuilt with its change.
    pub(super) fn input_ran(self: &Arc<Self>, run: InputRun<A>, rendered: bool) {
        let InputRun {
            ran,
            update,
            changed,
            canvas,
            haptic,
        } = run;
        let shows = match changed {
            None => Shows::Nowhere,
            Some(_) if rendered => Shows::Here,
            Some(_) => Shows::Next,
        };
        if let Some(pulse) = haptic {
            self.adapter
                .apply(&[crate::interaction::view::Effect::Haptic { pulse }]);
        }
        match update {
            Ok(Some((connection, mut update))) => {
                update.changed = false;
                // One frame shows it all, asked for below.
                if !rendered {
                    update.local_changed = false;
                    update.canvas = false;
                }
                self.publish(connection, update);
            }
            Ok(None) => {}
            Err(error) if self.lifecycle.is_current_page(self.lifecycle.page()) => {
                self.fail_input(error)
            }
            Err(_) => {}
        }
        let failed = ran.iter().any(|(_, result)| matches!(result, Some(Err(_))));
        let owed = {
            let mut main = self.main();
            let changed = changed.is_some_and(|page| self.lifecycle.is_current_page(page));
            if changed && failed {
                // This frame, or the next to start, whoever asks for it.
                main.failure_left = Some(main.next_flight + u64::from(!rendered));
            }
            main.dirty |= changed && !rendered && !main.disposed;
            !rendered && !main.disposed && (changed || canvas)
        };
        for (done, result) in ran {
            done(self, result, shows);
        }
        if owed {
            self.schedule();
        }
    }

    /// Queued input whose page went away (`stale`), or that can no longer run at all.
    fn abandon_input(self: &Arc<Self>, stale: bool) {
        let abandoned: Vec<_> = {
            let mut queue = self.input.lock().unwrap_or_else(|p| p.into_inner());
            if stale {
                let (gone, kept): (std::collections::VecDeque<_>, _) = std::mem::take(&mut *queue)
                    .into_iter()
                    .partition(|queued| !self.lifecycle.is_current_page(queued.page));
                *queue = kept;
                gone.into()
            } else {
                queue.drain(..).collect()
            }
        };
        for queued in abandoned {
            (queued.done)(self, None, Shows::Nowhere);
        }
    }

    fn report_click(&self, page: PageTicket, identity: &str, click: &crate::session::ClickRecord) {
        match click.outcome {
            Ok(true) => {
                self.main().activations += 1;
                self.adapter.debug(&format!(
                    "VIEW_INPUT: click page={} node={identity:?} commit={} current={} reresolved={}",
                    page.get(),
                    click.commit.get(),
                    click.current.get(),
                    click.reresolved
                ));
            }
            Ok(false) => self.report_dropped(
                page,
                identity,
                "its callback is no longer registered",
                click.commit,
                click.current,
            ),
            Err(reason) => self.report_dropped(page, identity, reason, click.commit, click.current),
        }
    }

    /// A user activation that did nothing is never silent: warn and count it.
    pub(super) fn report_dropped(
        &self,
        page: PageTicket,
        identity: &str,
        reason: &str,
        commit: crate::session::lifecycle::CommitTicket,
        current: crate::session::lifecycle::CommitTicket,
    ) {
        self.main().dropped_activations += 1;
        self.adapter.warn(&format!(
            "VIEW_INPUT: dropped activation page={} node={identity:?} reason={reason} commit={} current={}",
            page.get(),
            commit.get(),
            current.get()
        ));
    }

    /// A handler failed: the page as drawn runs on.
    fn fail_input(self: &Arc<Self>, error: String) {
        self.fail(error);
        // Failing voided the wakeup an animation waits for, which only a frame sets again.
        let drawable = self
            .main()
            .failure
            .as_ref()
            .is_some_and(|failure| failure.recovery.kind == super::FailureKind::Candidate);
        if drawable {
            self.schedule();
        }
    }

    fn activated(
        self: &Arc<Self>,
        page: PageTicket,
        announce: bool,
        result: Option<Result<bool, String>>,
        shows: Shows,
    ) {
        let inner = self;
        match result {
            Some(Ok(true)) => {
                if inner.main().disposed || !inner.lifecycle.is_current_page(page) {
                    return;
                }
                if announce {
                    inner.adapter.clicked();
                }
                if shows == Shows::Nowhere && inner.main().animating {
                    inner.schedule();
                }
            }
            Some(Err(error)) if inner.lifecycle.is_current_page(page) => inner.fail_input(error),
            // A running animation whose queued frames gave way to this input resumes.
            _ if inner.main().animating => inner.schedule(),
            _ => {}
        }
    }

    /// Edges reached by a presented frame; queued before the next preparation
    /// so generation validation sees the frame that reached them.
    pub(super) fn reach(self: &Arc<Self>, page: PageTicket, reach: Dispatch) {
        let Dispatch::Reach {
            commit,
            edges,
            more,
        } = reach
        else {
            return;
        };
        self.work(
            Guard::Page(page),
            move |inner, session| {
                let mut changed = false;
                for edge in edges {
                    changed |= session.scroll_edge(commit, &edge)?;
                }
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
                    if (changed || more)
                        && !inner.main().disposed
                        && inner.lifecycle.is_current_page(page)
                    {
                        inner.main().dirty = true;
                        inner.schedule();
                    }
                }
                Some(Err(error)) if inner.lifecycle.is_current_page(page) => inner.fail(error),
                _ => {}
            },
        );
    }

    /// One slider proposal at a time; the next is taken once this one settles.
    fn drain_number(self: &Arc<Self>) {
        let proposal = {
            let mut main = self.main();
            if main.number_busy || main.disposed {
                return;
            }
            let proposal = main.interaction.take_number();
            main.number_busy = proposal.is_some();
            proposal
        };
        let Some((commit, handle, value, proposal)) = proposal else {
            return;
        };
        let page = proposal.page;
        let identity = proposal.identity.clone();
        self.queue_input(
            page,
            false,
            proposal.continuous,
            Box::new(move |session| session.number_control(commit, handle, &identity, value)),
            Box::new(move |inner, result, _| {
                let pending = {
                    let mut main = inner.main();
                    main.number_busy = false;
                    if main.disposed {
                        return;
                    }
                    main.interaction.number_done();
                    main.pending
                };
                match result {
                    Some(Err(error)) => {
                        let effects = inner.main().interaction.cancel_all();
                        inner.deliver(effects);
                        if inner.lifecycle.is_current_page(page) {
                            inner.fail(error);
                        }
                    }
                    // The next proposal goes once the frame showing this one presents.
                    Some(Ok((_, true))) => {}
                    _ if pending => inner.schedule(),
                    _ => inner.drain_number(),
                }
            }),
        );
    }

    /// An input-method request; edits that need the View drain Logic actions.
    pub(super) fn input(
        self: &Arc<Self>,
        request: String,
        reply: Box<dyn FnOnce(Option<String>) + Send>,
    ) {
        let (number, told, reconciled, named) = {
            let mut main = self.main();
            main.requests_sent += 1;
            (
                main.requests_sent,
                main.told_changes,
                main.reconciled,
                main.edits.named(),
            )
        };
        let asked = Asked {
            number,
            told,
            holds: self.hold_request(&request),
            shows: Shows::Nowhere,
            reply,
        };
        self.answer(asked, move |session| {
            let parsed: serde_json::Value = serde_json::from_str(&request).unwrap_or_default();
            let edit = parsed["op"] == "edit";
            let put = edit.then(|| replaced(&parsed)).flatten();
            let named = named.is_some() && named == put;
            let result = session.platform_request(&request, reconciled, named);
            if result.is_err() && edit {
                // Reject later queued edits against the failed mirror before they run.
                let blur = serde_json::json!({"op":"blur","identity":parsed["identity"],"token":parsed["token"]});
                let _ = session.input_request(&blur.to_string());
            }
            let retired = edit && !session.inputs.valid(
                parsed["identity"].as_str().unwrap_or_default(),
                parsed["token"].as_u64().unwrap_or_default(),
            );
            let put = put.filter(|_| !retired && result.is_ok());
            Answer {
                result,
                retired,
                changes: edit || parsed["op"] == "fill",
                // The other replies say nothing of the text.
                tells: matches!(
                    parsed["op"].as_str(),
                    Some("edit" | "focus" | "paste" | "query")
                ),
                put,
            }
        });
    }

    /// The platform wrote `write` to the clipboard, or not: whoever waits for it goes on.
    fn clipboard_written(
        self: &Arc<Self>,
        page: PageTicket,
        write: crate::session::clipboard::Write,
        done: bool,
    ) {
        let asked = write.cut().and_then(|cut| self.main().cuts.remove(&cut));
        let Some(asked) = asked else {
            self.work(
                Guard::Page(page),
                move |_, session| session.clipboard_written(write, done).map(drop),
                |inner, result| match result {
                    Some(Ok(())) => {
                        inner.main().dirty = true;
                        inner.schedule();
                    }
                    Some(Err(error)) => inner.fail(error),
                    None => {}
                },
            );
            return;
        };
        self.answer(asked, move |session| Answer {
            result: session
                .clipboard_written(write, done)
                .and_then(|reply| serde_json::to_string(&reply).map_err(|e| e.to_string())),
            changes: true,
            retired: false,
            tells: true,
            put: None,
        });
    }

    /// Hands the clipboard what a job of the page `page` asked for.
    pub(super) fn write_clipboard(
        self: &Arc<Self>,
        page: PageTicket,
        writes: Vec<crate::session::clipboard::Write>,
    ) {
        for write in writes {
            let content = write.content.clone();
            let inner = self.clone();
            let done = ClipboardDone::new(move |done| {
                let host = inner.clone();
                inner
                    .adapter
                    .post(Box::new(move || host.clipboard_written(page, write, done)));
            });
            self.adapter.write_clipboard(&content, done);
        }
    }

    /// Runs `job` for a request of the input method and answers it, a cut once its text is gone.
    fn answer(
        self: &Arc<Self>,
        asked: Asked,
        job: impl FnOnce(&mut crate::session::ViewSession) -> Answer + Send + 'static,
    ) {
        let page = self.lifecycle.page();
        self.main().inputs_in_flight += 1;
        let (number, told) = (asked.number, asked.told);
        self.work(
            Guard::Page(page),
            move |inner, session| {
                inner.requests_ran.fetch_max(number, Ordering::AcqRel);
                session.set_host_behind(told != session.text_changes());
                let selection = session.selection();
                let Answer {
                    result,
                    changes,
                    retired,
                    tells,
                    put,
                } = job(session);
                let shows = if session.take_key_heard() {
                    Shows::Next
                } else {
                    Shows::Nowhere
                };
                let tells = tells.then(|| session.text_changes());
                let cut = session.cut_waits();
                let needs_view = result.as_ref().map_or(true, |reply| {
                    serde_json::from_str::<serde_json::Value>(reply)
                        .ok()
                        .and_then(|reply| reply.get("needsViewRender").and_then(|v| v.as_bool()))
                        .unwrap_or(false)
                });
                let update = if changes && needs_view {
                    inner.drained(session)?
                } else {
                    None
                };
                // The platform can ignore a reply to a connection it already dropped.
                let frame = if retired || session.wants_reveal() {
                    Wants::Reveal
                } else if !needs_view && selection != session.selection() {
                    Wants::Redraw
                } else {
                    Wants::Nothing
                };
                let serial = session.input_serial();
                Ok((result, update, frame, serial, shows, tells, cut, put))
            },
            move |inner, result| {
                inner.main().inputs_in_flight -= 1;
                let Some(result) = result else {
                    if asked.holds {
                        inner.handler_ran(Shows::Nowhere);
                    }
                    return;
                };
                let (value, update, error, frame, serial, shows, tells, cut, put) = match result {
                    Ok((Ok(value), update, frame, serial, shows, tells, cut, put)) => (
                        Some(value),
                        update,
                        None,
                        frame,
                        Some(serial),
                        shows,
                        tells,
                        cut,
                        put,
                    ),
                    Ok((Err(error), update, frame, serial, shows, ..)) => (
                        None,
                        update,
                        Some(error),
                        frame,
                        Some(serial),
                        shows,
                        None,
                        None,
                        None,
                    ),
                    Err(error) => (
                        None,
                        None,
                        Some(error),
                        Wants::Nothing,
                        None,
                        Shows::Next,
                        None,
                        None,
                        None,
                    ),
                };
                if let Some(serial) = serial
                    && inner.lifecycle.is_current_page(page)
                {
                    // Frames built before this request no longer reconcile the input method.
                    let mut main = inner.main();
                    main.replied_input = main.replied_input.max(serial);
                }
                if frame != Wants::Nothing && inner.lifecycle.is_current_page(page) {
                    inner.main().dirty |= frame == Wants::Reveal;
                    inner.schedule();
                }
                if let Some((connection, update)) = update {
                    inner.publish(connection, update);
                }
                if let Some(error) = error
                    && inner.lifecycle.is_current_page(page)
                {
                    inner.fail(error);
                }
                let shows = if shows == Shows::Nowhere {
                    asked.shows
                } else {
                    shows
                };
                let alive = !inner.main().disposed && inner.lifecycle.is_current_page(page);
                if alive && let Some(cut) = cut {
                    let waits = Asked { shows, ..asked };
                    inner.main().cuts.insert(cut, waits);
                    return;
                }
                if alive {
                    {
                        let mut main = inner.main();
                        main.text_changes = tells.unwrap_or(main.text_changes);
                        // The platform keeps its own text while something newer is on its way.
                        if number == main.requests_sent {
                            main.told_changes = main.text_changes;
                        }
                    }
                    (asked.reply)(value);
                }
                if let (Some((identity, text)), Some(serial)) = (put, serial) {
                    inner.edit_answered(&identity, &text, serial);
                }
                if asked.holds {
                    inner.handler_ran(shows);
                }
            },
        );
    }
}

/// The frame an answered request needs that the platform cannot know of.
#[derive(PartialEq)]
enum Wants {
    Nothing,
    /// A selection moves without a caret to draw, and the page hears of it by frame.
    Redraw,
    /// A focus under a keyboard already up moves nothing else.
    Reveal,
}

/// A request of the input method that waits for its answer.
pub(super) struct Asked {
    /// Counts the requests, and the core's changes of the text the platform knew when it sent this.
    number: u64,
    told: u64,
    holds: bool,
    /// Where what its handler changed shows, once it ran.
    shows: Shows,
    reply: Box<dyn FnOnce(Option<String>) + Send>,
}

struct Answer {
    result: Result<String, String>,
    /// It edits, so what a handler changed goes on to Logic.
    changes: bool,
    retired: bool,
    /// The answer says what the text is.
    tells: bool,
    /// The editor and the text an edit put there.
    put: Option<(String, String)>,
}

/// The editor of an edit request and the text it puts there, if it replaces any.
fn replaced(request: &serde_json::Value) -> Option<(String, String)> {
    let edit = (request["edits"].as_array()?.iter()).rfind(|edit| edit["op"] == "replace")?;
    Some((
        request["identity"].as_str()?.to_owned(),
        edit["text"].as_str()?.to_owned(),
    ))
}

/// `clicked` sits inside an element the focused editor names in `aria-controls`.
fn controlled_by_focused_editor(
    nodes: &[crate::scene::node::NodeSnapshot],
    clicked: &crate::scene::node::NodeSnapshot,
) -> bool {
    let Some(editor) = nodes.iter().find(|node| {
        node.input
            .as_ref()
            .is_some_and(|input| input.edit_token.is_some())
    }) else {
        return false;
    };
    nodes.iter().any(|list| {
        list.element_id
            .as_ref()
            .is_some_and(|id| editor.controls.contains(id))
            && (std::ptr::eq(list, clicked) || crate::interaction::frame::descends(clicked, list))
    })
}
