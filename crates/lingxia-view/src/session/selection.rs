//! Static-text selection: long-press selects a word (or everything for
//! `select-all`), handles move either end, Copy reads the selected text. An end
//! dragged onto another selectable text selects every one between, in tree order.
use super::*;
use crate::interaction::input_state::{TextEnd, TextSelection};
use parley::editing::{Cursor, Selection};

impl ViewSession {
    fn selectable(&self, identity: &str) -> Option<Arc<crate::scene::retained::SelectableText>> {
        let retained = self.retained.as_ref()?;
        let index = retained
            .nodes
            .iter()
            .position(|node| node.identity == identity && node.selectable.is_some())?;
        retained.selectables[index].clone()
    }

    /// The `<text>` with an `id` that `pressed` shares a parent with (a text laid over or
    /// under the control, or inside it) whose visible part holds logical point `point`, and
    /// the UTF-16 offset into its shown text a caret there takes: what a press reports.
    pub(super) fn text_at(&self, pressed: &str, point: [f32; 2]) -> Option<(String, u32)> {
        let retained = self.retained.as_ref()?;
        let parent = pressed.rsplit_once('/')?.0;
        let candidate = |index: usize| {
            let node = &retained.nodes[index];
            node.element_id.is_some()
                && retained.selectables[index].is_some()
                && node.identity.len() > parent.len()
                && node.identity.starts_with(parent)
                && node.identity.as_bytes()[parent.len()] == b'/'
        };
        // Most presses land on controls with no such text: skip composing the page.
        if !(0..retained.nodes.len()).any(candidate) {
            return None;
        }
        let composed = retained.compose(&self.scroll_offsets).ok()?;
        let index = (0..retained.nodes.len()).rev().find(|&index| {
            let [x, y, w, h] = composed.nodes[index].visible_bounds;
            candidate(index) && (x..=x + w).contains(&point[0]) && (y..=y + h).contains(&point[1])
        })?;
        let node = &retained.nodes[index];
        let text = retained.selectables[index].as_ref()?;
        let [x, y] = Self::local_in(retained, &composed, index, point)?;
        let byte = text.authored_byte(Cursor::from_point(&*text.layout, x, y).index());
        Some((
            node.element_id.clone()?,
            text.text[..byte].encode_utf16().count() as u32,
        ))
    }

    /// The paragraph-local point for a logical point on the presented frame;
    /// composing again follows scrolls, sticky offsets and transforms.
    fn local(&self, identity: &str, point: [f32; 2]) -> Option<[f32; 2]> {
        let retained = self.retained.as_ref()?;
        let index = retained.nodes.iter().position(|n| n.identity == identity)?;
        self.local_at(index, point)
    }

    fn local_at(&self, index: usize, point: [f32; 2]) -> Option<[f32; 2]> {
        let retained = self.retained.as_ref()?;
        let composed = retained.compose(&self.scroll_offsets).ok()?;
        Self::local_in(retained, &composed, index, point)
    }

    fn local_in(
        retained: &crate::scene::retained::RetainedLayout,
        composed: &crate::DisplayList,
        index: usize,
        point: [f32; 2],
    ) -> Option<[f32; 2]> {
        let text = retained.selectables[index].as_ref()?;
        let [x, y] = [
            composed.nodes[index].bounds[0] - retained.nodes[index].bounds[0],
            composed.nodes[index].bounds[1] - retained.nodes[index].bounds[1],
        ];
        Some([point[0] - text.origin[0] - x, point[1] - text.origin[1] - y])
    }

    /// Long-press at a logical point of the presented frame: select the word
    /// there, or the whole text for `select-all`.
    pub fn select_text(
        &mut self,
        generation: lifecycle::CommitTicket,
        identity: &str,
        point: [f32; 2],
    ) -> Result<bool, String> {
        self.check_input_active()?;
        if self.input_commit(generation, identity, false).is_none()
            || point.iter().any(|v| !v.is_finite())
        {
            return Ok(false);
        }
        let (Some(text), Some([x, y])) = (self.selectable(identity), self.local(identity, point))
        else {
            return Ok(false);
        };
        let all = self.retained.as_ref().is_some_and(|retained| {
            retained
                .nodes
                .iter()
                .any(|n| n.identity == identity && n.selectable == Some("all"))
        });
        let range = if all {
            0..text.text.len()
        } else {
            let word = Selection::word_from_point(&*text.layout, x, y).text_range();
            let word = text.authored_byte(word.start)..text.authored_byte(word.end);
            let at = text.authored_byte(Cursor::from_point(&*text.layout, x, y).index());
            crate::text::words::snap(&text.text, word, at)
        };
        let Some(index) = self.selectable_index(identity) else {
            return Ok(false);
        };
        self.set_selection((index, range.start), (index, range.end));
        Ok(true)
    }

    fn selectable_index(&self, identity: &str) -> Option<usize> {
        let retained = self.retained.as_ref()?;
        retained
            .nodes
            .iter()
            .position(|node| node.identity == identity && node.selectable.is_some())
            .filter(|&index| retained.selectables[index].is_some())
    }

    /// The selectable text an end dragged to a logical point lands in, and the byte there:
    /// the one under the point, else the nearest, vertically first (the gap between two
    /// paragraphs belongs to the closer one).
    /// The selectable text nearest `point` that a selection anchored in node `anchor` may
    /// reach: in the anchor's panel, not inert.
    fn selectable_at(&self, point: [f32; 2], anchor: usize) -> Option<(usize, usize)> {
        let retained = self.retained.as_ref()?;
        let composed = retained.compose(&self.scroll_offsets).ok()?;
        let gap = |v: f32, start: f32, size: f32| (start - v).max(v - start - size).max(0.0);
        let panels = crate::interaction::input_state::Panels::new(&retained.nodes);
        let index = (0..retained.nodes.len())
            .filter(|&index| {
                let [_, _, w, h] = composed.nodes[index].visible_bounds;
                panels.joins(anchor, index)
                    && retained.nodes[index].selectable.is_some()
                    && retained.selectables[index].is_some()
                    && w > 0.0
                    && h > 0.0
            })
            .min_by(|&a, &b| {
                let key = |index: usize| {
                    let [x, y, w, h] = composed.nodes[index].visible_bounds;
                    (gap(point[1], y, h), gap(point[0], x, w))
                };
                key(a)
                    .partial_cmp(&key(b))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })?;
        let text = retained.selectables[index].as_ref()?;
        let [x, y] = Self::local_in(retained, &composed, index, point)?;
        Some((
            index,
            text.authored_byte(Cursor::from_point(&*text.layout, x, y).index()),
        ))
    }

    /// A mouse drag across selectable text: select from the text under `from` to the text
    /// under `to`, both logical points of the presented frame.
    pub fn drag_select_text(
        &mut self,
        generation: lifecycle::CommitTicket,
        identity: &str,
        from: [f32; 2],
        to: [f32; 2],
    ) -> Result<bool, String> {
        self.check_input_active()?;
        if self.input_commit(generation, identity, false).is_none()
            || from.iter().chain(&to).any(|v| !v.is_finite())
        {
            return Ok(false);
        }
        let (Some(index), Some(text), Some([fx, fy])) = (
            self.selectable_index(identity),
            self.selectable(identity),
            self.local(identity, from),
        ) else {
            return Ok(false);
        };
        let Some(focus) = self.selectable_at(to, index) else {
            return Ok(false);
        };
        let anchor = text.authored_byte(Cursor::from_point(&*text.layout, fx, fy).index());
        self.set_selection((index, anchor), focus);
        Ok(true)
    }

    pub(super) fn expand_paragraphs(&mut self) {
        let Some(selection) = self.inputs.text_selection.as_ref() else {
            return;
        };
        let (Some(a), Some(f)) = (
            self.selectable_index(&selection.anchor.identity),
            self.selectable_index(&selection.focus.identity),
        ) else {
            return;
        };
        let backwards = (a, selection.anchor.at) > (f, selection.focus.at);
        let edge =
            |end: &TextEnd, last| crate::text::words::paragraph_edge(&end.text, end.at, last);
        self.set_selection(
            (a, edge(&selection.anchor, backwards)),
            (f, edge(&selection.focus, !backwards)),
        );
    }

    /// Move the anchor (0) or focus (1) end to the text under `point`.
    pub fn move_text_selection(
        &mut self,
        identity: &str,
        which: usize,
        point: [f32; 2],
    ) -> Result<bool, String> {
        self.check_input_active()?;
        if !self
            .inputs
            .text_selection
            .as_ref()
            .is_some_and(|s| s.ends_in(identity))
        {
            return Ok(false);
        }
        self.extend_text_selection(which, point)
    }

    /// Move the selection's anchor (0) or focus (1) end to the selectable text at `point`,
    /// keeping the other: a drag that goes on while a scroll moves the text under it.
    pub fn extend_text_selection(&mut self, which: usize, point: [f32; 2]) -> Result<bool, String> {
        self.check_input_active()?;
        let Some(current) = self.inputs.text_selection.clone() else {
            return Ok(false);
        };
        if point.iter().any(|v| !v.is_finite()) {
            return Ok(false);
        }
        let (Some(anchor), Some(focus)) = (
            self.selectable_index(&current.anchor.identity),
            self.selectable_index(&current.focus.identity),
        ) else {
            return Ok(false);
        };
        // The end that stays decides the panel the moving end may reach.
        let Some(at) = self.selectable_at(point, if which == 0 { focus } else { anchor }) else {
            return Ok(false);
        };
        if which == 0 {
            self.set_selection(at, (focus, current.focus.at));
        } else {
            self.set_selection((anchor, current.anchor.at), at);
        }
        Ok(true)
    }

    /// [`Self::extend_text_selection`] with `region` already at `offset`: an edge scroll's
    /// step reaches the session before the frame that carries its offset.
    pub fn extend_text_selection_scrolled(
        &mut self,
        which: usize,
        point: [f32; 2],
        region: &str,
        offset: f32,
    ) -> Result<bool, String> {
        let before = self.scroll_offsets.insert(region.to_owned(), offset);
        let extended = self.extend_text_selection(which, point);
        match before {
            Some(before) => self.scroll_offsets.insert(region.to_owned(), before),
            None => self.scroll_offsets.remove(region),
        };
        extended
    }

    /// Select All from a static selection in `identity`: every selectable text in its
    /// selection root, the top-layer panel (dialog, popover) it is in, else the page outside
    /// every panel. Inert texts are left out.
    pub fn select_all_texts(&mut self, identity: &str) -> Result<bool, String> {
        self.check_input_active()?;
        let Some(retained) = self.retained.as_ref() else {
            return Ok(false);
        };
        let nodes = &retained.nodes;
        let panels = crate::interaction::input_state::Panels::new(nodes);
        let Some(own) = self.selectable_index(identity) else {
            return Ok(false);
        };
        let texts: Vec<usize> = (0..nodes.len())
            .filter(|&index| {
                nodes[index].selectable.is_some()
                    && retained.selectables[index].is_some()
                    && panels.joins(own, index)
            })
            .collect();
        let (Some(&first), Some(&last)) = (texts.first(), texts.last()) else {
            return Ok(false);
        };
        let length = retained.selectables[last]
            .as_ref()
            .map_or(0, |t| t.text.len());
        self.set_selection((first, 0), (last, length));
        Ok(true)
    }

    /// Select from `anchor` to `focus`, each a selectable node index and a byte in its text.
    /// Across texts, an end in a `select-all` text takes that whole text, as a browser does.
    fn set_selection(&mut self, anchor: (usize, usize), focus: (usize, usize)) {
        let Some(retained) = self.retained.as_ref() else {
            return;
        };
        let forward = anchor.0 < focus.0;
        let end = |(index, at): (usize, usize), toward_end: bool| {
            let text = &retained.selectables[index].as_ref().unwrap().text;
            let at = match retained.nodes[index].selectable {
                Some("all") if anchor.0 != focus.0 => {
                    if toward_end {
                        text.len()
                    } else {
                        0
                    }
                }
                _ => at,
            };
            TextEnd {
                identity: retained.nodes[index].identity.to_string(),
                text: text.clone(),
                at,
            }
        };
        let selection = TextSelection {
            anchor: end(anchor, !forward),
            focus: end(focus, forward),
        };
        if self.pending_inputs.is_none() {
            self.pending_inputs = Some(self.inputs.clone());
        }
        self.inputs.text_selection = Some(selection);
        self.input_dirty = true;
    }

    /// Accessibility SetSelection: UTF-16 offsets into the node text.
    pub fn set_text_selection(
        &mut self,
        identity: &str,
        start: u32,
        end: u32,
    ) -> Result<bool, String> {
        self.check_input_active()?;
        let Some(text) = self.selectable(identity) else {
            return Ok(false);
        };
        let byte = |units: u32| {
            let mut seen = 0;
            text.text
                .char_indices()
                .find(|(_, c)| {
                    let found = seen >= units as usize;
                    seen += c.len_utf16();
                    found
                })
                .map(|(at, _)| at)
                .unwrap_or(text.text.len())
        };
        let Some(index) = self.selectable_index(identity) else {
            return Ok(false);
        };
        self.set_selection((index, byte(start)), (index, byte(end)));
        Ok(true)
    }

    /// Drop the static-text selection (tap elsewhere, page hidden, Copy done).
    pub fn clear_text_selection(&mut self) -> bool {
        let had = self.inputs.text_selection.take().is_some();
        self.input_dirty |= had;
        had
    }

    /// The selected text for Copy, in logical order; texts across a selection join with
    /// newlines, as paragraphs copy from a browser.
    pub fn selected_text(&self) -> Option<String> {
        let selection = self.inputs.text_selection.as_ref()?;
        if selection.anchor.identity == selection.focus.identity {
            let (a, f) = (selection.anchor.at, selection.focus.at);
            return selection
                .anchor
                .text
                .get(a.min(f)..a.max(f))
                .map(str::to_owned);
        }
        let retained = self.retained.as_ref()?;
        let parts = selection.parts(&retained.nodes, &retained.selectables)?;
        let texts: Vec<&str> = parts
            .into_iter()
            .map(|(index, range)| &retained.selectables[index].as_ref().unwrap().text[range])
            .collect();
        Some(texts.join("\n"))
    }
}
