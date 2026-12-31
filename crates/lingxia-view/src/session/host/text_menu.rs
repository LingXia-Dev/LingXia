//! The floating text menu: whether it shows, where, and with which actions.
//! Adapters draw it and report clicks and user dismissal; core decides the rest.
use super::{FrameSnapshot, Guard, Inner};
use crate::interaction::view::Dispatch;
use crate::platform::PlatformAdapter;
use crate::scene::node::NodeSnapshot;
use crate::session::lifecycle::CommitTicket;
use serde::Serialize;
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum MenuAction {
    Cut,
    Copy,
    /// Offered while the clipboard holds something; the platform reads it only on click.
    Paste,
    SelectAll,
    Undo,
    Redo,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MenuTarget {
    /// Selectable static text; core runs its actions.
    Text { identity: String },
    /// The focused editor; the platform runs its actions through the input connection.
    Editor { identity: String },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TextMenu {
    pub target: MenuTarget,
    /// Logical rect the menu points at.
    pub anchor: [f32; 4],
    pub actions: Vec<MenuAction>,
}

/// A platform may close the menu for a press just before the core hears of that press.
const CLOSED_BY_PRESS: Duration = Duration::from_millis(100);

/// How long an editor's menu waits for the focus its press asked for. A page may refuse it.
const FOCUS_WAIT: Duration = Duration::from_secs(1);

/// An editor menu asked for by a press or a handle release.
#[derive(Debug)]
struct EditorRequest {
    identity: String,
    /// Until when the menu waits for the focus the press gives the editor; none once it is there.
    waits: Option<Duration>,
    /// The clipboard held something to paste when it was asked for.
    paste: bool,
    /// Text and whether a range was selected when it first showed; either
    /// changing dismisses it.
    shown: Option<(String, bool)>,
}

#[derive(Debug, Default)]
pub(super) struct MenuState {
    editor: Option<EditorRequest>,
    pub(super) dragging: bool,
    shown: Option<TextMenu>,
    /// A mouse selects without a menu; it shows for the static text a secondary click asked for.
    fine: bool,
    requested: Option<String>,
    /// When the last press began and when an editor's menu was last closed by hand.
    pressed_at: Duration,
    closed_at: Option<Duration>,
}

fn union(rects: &[[f32; 4]]) -> Option<[f32; 4]> {
    let mut rects = rects.iter();
    let first = *rects.next()?;
    Some(rects.fold(first, |[x, y, w, h], r| {
        let (left, top) = (x.min(r[0]), y.min(r[1]));
        let (right, bottom) = ((x + w).max(r[0] + r[2]), (y + h).max(r[1] + r[3]));
        [left, top, right - left, bottom - top]
    }))
}

impl<F> super::Main<F> {
    pub(super) fn text_menu_shown(&self) -> Option<TextMenu> {
        self.text_menu.shown.clone()
    }
}

impl MenuState {
    pub(super) fn set_fine_pointer(&mut self, fine: bool) {
        self.fine = fine;
    }

    /// The editor menu goes at `now`: remembered when it was on screen.
    fn close_editor(&mut self, now: Duration) -> bool {
        if let Some(TextMenu {
            target: MenuTarget::Editor { .. },
            ..
        }) = self.shown
        {
            self.closed_at = Some(now);
        }
        self.editor.take().is_some()
    }

    fn closed_by_press(&self) -> bool {
        self.closed_at
            .is_some_and(|at| at + CLOSED_BY_PRESS >= self.pressed_at)
    }

    /// `held`: a finger is down, and an editor's menu waits until it is lifted.
    fn decide(&mut self, nodes: &[NodeSnapshot], held: bool, now: Duration) -> Option<TextMenu> {
        if self.dragging {
            return None;
        }
        let selected = nodes
            .iter()
            .find(|node| node.input.is_none() && node.text_selection.is_some());
        // A selection across texts marks each with its part; the first carries the geometry.
        let spans = |identity: Option<&str>| {
            nodes.iter().any(|node| {
                node.input.is_none()
                    && node.selection_range.is_some()
                    && identity.is_none_or(|identity| *node.identity == *identity)
                    && selected.is_some_and(|carrier| carrier.identity != node.identity)
            })
        };
        if selected.is_none()
            || self.requested.as_deref().is_some_and(|requested| {
                selected.is_some_and(|node| *node.identity != *requested) && !spans(Some(requested))
            })
        {
            self.requested = None;
        }
        if let Some(node) = selected.filter(|_| !self.fine || self.requested.is_some()) {
            let selection = node.text_selection.as_ref().unwrap();
            let mut actions = Vec::new();
            if node.selection_range.is_some_and(|[a, b]| a != b) || spans(None) {
                actions.push(MenuAction::Copy);
            }
            actions.push(MenuAction::SelectAll);
            return Some(TextMenu {
                target: MenuTarget::Text {
                    identity: node.identity.to_string(),
                },
                anchor: union(&selection.selection).unwrap_or(node.bounds),
                actions,
            });
        }
        if (self.editor.as_ref()?.waits).is_some_and(|until| now >= until) {
            self.editor = None;
        }
        let request = self.editor.as_mut()?;
        let found = nodes.iter().find_map(|node| {
            let input = node.input.as_ref()?;
            let edit = input.edit.as_ref()?;
            (node.identity == request.identity && input.edit_token.is_some_and(|t| t > 0))
                .then_some((node, input, edit))
        });
        let Some((node, input, edit)) = found else {
            if request.waits.is_none() {
                self.editor = None;
            }
            return None;
        };
        request.waits = None;
        if held {
            return None;
        }
        let selected = edit.selection[0] != edit.selection[1];
        match &request.shown {
            None => request.shown = Some((edit.text.clone(), selected)),
            Some((text, was_selected)) if *text != edit.text || (*was_selected && !selected) => {
                self.editor = None;
                return None;
            }
            Some(_) => {}
        }
        let editable = !input.attributes.read_only;
        let mut actions = Vec::new();
        let mut offer = |offered: bool, action| actions.extend(offered.then_some(action));
        let open = !input.secure;
        let cuts = edit.can_cut.unwrap_or(selected);
        offer(open && cuts && editable, MenuAction::Cut);
        offer(open && edit.can_copy.unwrap_or(selected), MenuAction::Copy);
        offer(editable && request.paste, MenuAction::Paste);
        offer(!edit.text.is_empty(), MenuAction::SelectAll);
        offer(edit.can_undo && editable, MenuAction::Undo);
        offer(edit.can_redo && editable, MenuAction::Redo);
        if actions.is_empty() {
            return None;
        }
        Some(TextMenu {
            target: MenuTarget::Editor {
                identity: node.identity.to_string(),
            },
            anchor: node.bounds,
            actions,
        })
    }
}

impl<A: PlatformAdapter> Inner<A> {
    /// Re-decide against the presented frame and tell the adapter about a change.
    pub(super) fn update_text_menu(self: &Arc<Self>) {
        let now = self.adapter.now();
        let changed = {
            let mut main = self.main();
            let snapshot = main.snapshot.clone();
            let held = !main.text_menu.fine && main.interaction.pointers_down();
            let next = snapshot.and_then(|s| main.text_menu.decide(&s.frame.nodes, held, now));
            (main.text_menu.shown != next).then(|| {
                main.text_menu.shown = next.clone();
                next
            })
        };
        if let Some(menu) = changed {
            self.adapter.text_menu(menu.as_ref());
        }
    }

    /// A press or a released handle asks for the editor's menu; `waits` when the press also
    /// gives the editor the focus.
    pub(super) fn request_editor_menu(self: &Arc<Self>, identity: String, waits: bool) {
        let paste = self.adapter.can_paste();
        let waits = waits.then(|| self.adapter.now() + FOCUS_WAIT);
        self.main().text_menu.editor = Some(EditorRequest {
            identity,
            waits,
            paste,
            shown: None,
        });
        self.update_text_menu();
    }

    /// A press on the page began: it closes the editor's menu.
    pub(super) fn press_text_menu(self: &Arc<Self>) {
        self.dismiss_editor_menu();
        self.main().text_menu.pressed_at = self.adapter.now();
    }

    /// A press or a scroll on the page, or a stopped caret, dismisses the editor menu.
    pub(super) fn dismiss_editor_menu(self: &Arc<Self>) {
        let now = self.adapter.now();
        let had = self.main().text_menu.close_editor(now);
        if had {
            self.update_text_menu();
        }
    }

    /// A finger tapped the focused `editor`: its menu shows when the caret stays where it was,
    /// unless this press closed it.
    pub(super) fn editor_tapped(
        self: &Arc<Self>,
        editor: &NodeSnapshot,
        commit: CommitTicket,
        point: [f32; 2],
    ) {
        let caret = editor.input.as_ref().and_then(|input| {
            input.edit_token.filter(|token| *token > 0)?;
            let edit = input.edit.as_ref()?;
            (edit.composition.is_none() && edit.selection[0] == edit.selection[1])
                .then_some(edit.selection)
        });
        let Some(caret) = caret else {
            return;
        };
        if self.main().text_menu.closed_by_press() {
            return;
        }
        let identity = editor.identity.to_string();
        let tapped = identity.clone();
        self.work(
            Guard::Page(self.lifecycle.page()),
            move |_, session| session.hit_test_input(commit, &tapped, point, false),
            move |inner, hit| {
                if let Some(Ok(Some(hit))) = hit
                    && hit == caret
                {
                    inner.request_editor_menu(identity, false);
                }
            },
        );
    }

    /// A double tap or a long press in an editor: its menu shows, with the word under the
    /// finger selected when there is one.
    pub(super) fn editor_word_touched(
        self: &Arc<Self>,
        mut dispatch: Dispatch,
        snapshot: Arc<FrameSnapshot>,
    ) {
        let Dispatch::Editor {
            node,
            commit,
            point: Some(point),
            ..
        } = dispatch
        else {
            return;
        };
        let Some(editor) = snapshot.frame.nodes.get(node) else {
            return;
        };
        let identity = editor.identity.to_string();
        let touched = identity.clone();
        self.work(
            Guard::Page(self.lifecycle.page()),
            move |_, session| Ok(session.on_input_text(commit, &touched, point)),
            move |inner, on_text| {
                let Some(on_text) = on_text else {
                    return;
                };
                if let Dispatch::Editor { word, .. } = &mut dispatch {
                    *word = matches!(on_text, Ok(true));
                }
                inner.adapter.focus(&dispatch, &snapshot);
                inner.request_editor_menu(identity, true);
            },
        );
    }

    pub(super) fn set_handle_drag(self: &Arc<Self>, active: bool) {
        let editor = {
            let mut main = self.main();
            main.text_menu.dragging = active;
            // Releasing an editor handle shows its menu again.
            (!active)
                .then(|| {
                    main.snapshot.as_ref().and_then(|s| {
                        s.frame
                            .nodes
                            .iter()
                            .find(|n| {
                                n.input
                                    .as_ref()
                                    .is_some_and(|i| i.edit_token.is_some_and(|t| t > 0))
                            })
                            .map(|n| n.identity.clone())
                    })
                })
                .flatten()
        };
        match editor {
            Some(identity) => self.request_editor_menu(identity.to_string(), false),
            None => self.update_text_menu(),
        }
    }

    /// The user closed the menu (back, outside touch): a static selection goes with it,
    /// except a mouse's, which outlives its context menu.
    pub(super) fn text_menu_dismissed(self: &Arc<Self>) -> bool {
        let now = self.adapter.now();
        let (shown, fine) = {
            let mut main = self.main();
            main.text_menu.close_editor(now);
            main.text_menu.requested = None;
            (main.text_menu.shown.take(), main.text_menu.fine)
        };
        !fine
            && matches!(
                shown,
                Some(TextMenu {
                    target: MenuTarget::Text { .. },
                    ..
                })
            )
    }

    /// A secondary click at a logical point: the menu for the static selection or the
    /// focused editor there. False when neither is under the point.
    pub(super) fn context_menu(self: &Arc<Self>, point: [f32; 2]) -> bool {
        let inside = |b: [f32; 4]| {
            point[0] >= b[0] && point[1] >= b[1] && point[0] < b[0] + b[2] && point[1] < b[1] + b[3]
        };
        let (text, editor) = {
            let main = self.main();
            let Some(snapshot) = main.snapshot.clone() else {
                return false;
            };
            let nodes = &snapshot.frame.nodes;
            let text = nodes
                .iter()
                .rev()
                .find(|n| {
                    n.input.is_none() && n.selection_range.is_some() && inside(n.visible_bounds)
                })
                .map(|n| n.identity.clone());
            let editor = nodes
                .iter()
                .rev()
                .find(|n| {
                    n.input
                        .as_ref()
                        .is_some_and(|i| i.edit_token.is_some_and(|t| t > 0))
                        && inside(n.visible_bounds)
                })
                .map(|n| n.identity.clone());
            (text, editor)
        };
        if let Some(identity) = text {
            self.main().text_menu.requested = Some(identity.to_string());
            self.update_text_menu();
            return true;
        }
        if let Some(identity) = editor {
            self.request_editor_menu(identity.to_string(), false);
            return true;
        }
        // No text menu there: the page's own, when an element under the point asks for one.
        let effects = self.main().interaction.context_menu(point);
        match effects {
            Some(effects) => {
                self.deliver(effects);
                true
            }
            None => false,
        }
    }
}
