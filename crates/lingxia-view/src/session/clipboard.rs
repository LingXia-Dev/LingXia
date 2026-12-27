//! What a page or one of its editors puts on the system clipboard. A handler's `copy()` and an
//! editor's own Copy and Cut take one way: asked for here, written by the platform, and told here
//! whether it is there.
use crate::engine::{JSContext, JSFunc};
use crate::platform::ClipboardContent;
use crate::text::input::Edit;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};

/// Ids of `copy()` calls and cuts, for every page in the process: one that an isolate before a hot swap
/// asked for settles nothing of the new one's.
static NEXT_ID: AtomicU32 = AtomicU32::new(1);

/// The text an editor removes once the clipboard has it.
struct Cut {
    id: u32,
    token: u64,
    identity: String,
    range: [u32; 2],
    text: String,
}

pub(crate) struct Write {
    pub content: ClipboardContent,
    /// The `copy()` that waits for it; an editor's own copy has none.
    call: Option<u32>,
    cut: Option<Cut>,
}

impl Write {
    /// The id of the cut that waits for it.
    pub(crate) fn cut(&self) -> Option<u32> {
        self.cut.as_ref().map(|cut| cut.id)
    }
}

#[derive(Default)]
pub(super) struct Writes {
    wanted: Vec<Write>,
    /// A `copy()` in the running handler asked for what no clipboard takes.
    refused: bool,
}

pub(super) type Shared = Rc<RefCell<Writes>>;

pub(super) fn install(context: &JSContext, writes: &Shared) -> Result<(), String> {
    let global = context.global();
    let asked = Rc::clone(writes);
    let copy = move |text: String, html: rong::function::Optional<String>| {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        asked.borrow_mut().wanted.push(Write {
            content: ClipboardContent { text, html: html.0 },
            call: Some(id),
            cut: None,
        });
        f64::from(id)
    };
    let copy = JSFunc::new(context, copy).map_err(|e| e.to_string())?;
    global
        .set("__lingxiaCopy", copy)
        .map_err(|e| e.to_string())?;
    let refused = Rc::clone(writes);
    let refuse = JSFunc::new(context, move || refused.borrow_mut().refused = true);
    global
        .set("__lingxiaCopyRefused", refuse.map_err(|e| e.to_string())?)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

impl super::ViewSession {
    /// What the page and its editors asked for since the last call, in order.
    pub(crate) fn take_clipboard_writes(&self) -> Vec<Write> {
        std::mem::take(&mut self.clipboard.borrow_mut().wanted)
    }

    /// The cut among what the page asked for since the last [`Self::take_clipboard_writes`].
    pub(crate) fn cut_waits(&self) -> Option<u32> {
        self.clipboard.borrow().wanted.iter().find_map(Write::cut)
    }

    /// Copy or `cut` asked for in editor `identity`: its handler hears it, and the selected text goes
    /// to the clipboard unless the handler prevented that or put something else there. Whether a
    /// handler ran.
    pub(super) fn copy_edit(
        &mut self,
        token: u64,
        identity: &str,
        cut: bool,
    ) -> Result<bool, String> {
        let Some((handler, text, range)) = self.inputs.copied(identity, cut) else {
            return Ok(false);
        };
        let before = {
            let mut writes = self.clipboard.borrow_mut();
            writes.refused = false;
            writes.wanted.len()
        };
        let outcome = match handler {
            Some(handler) => self.hear_command(handler, identity)?,
            None => 0,
        };
        let mut writes = self.clipboard.borrow_mut();
        // What the page asked for in the place of the text and could not have stays in the editor.
        if outcome == 2 || writes.refused || text.is_empty() {
            return Ok(outcome != 0);
        }
        if writes.wanted.len() == before {
            writes.wanted.push(Write {
                content: ClipboardContent {
                    text: text.clone(),
                    html: None,
                },
                call: None,
                cut: None,
            });
        }
        if cut && let Some(last) = writes.wanted.last_mut() {
            last.cut = Some(Cut {
                id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
                token,
                identity: identity.to_owned(),
                range,
                text,
            });
        }
        Ok(outcome != 0)
    }

    /// The platform wrote it, or not: a cut removes its text, then the `copy()` settles. The reply for
    /// the platform's input connection when it was a cut.
    pub(crate) fn clipboard_written(
        &mut self,
        write: Write,
        done: bool,
    ) -> Result<Option<crate::InputReply>, String> {
        let reply = match &write.cut {
            Some(cut) => self.cut_written(cut, done)?,
            None => None,
        };
        if let Some(id) = write.call {
            self.eval(&format!(
                "typeof __lingxiaCopied === 'function' && __lingxiaCopied({id}, {done})"
            ))?;
        }
        Ok(reply)
    }

    fn cut_written(&mut self, cut: &Cut, done: bool) -> Result<Option<crate::InputReply>, String> {
        self.input_serial += 1;
        let [start, end] = cut.range;
        // The page's handler may have changed the text meanwhile: only what was copied goes.
        let still = self.inputs.text_between(&cut.identity, cut.range);
        let edits = [
            Edit::FinishComposition,
            // Offsets of the core's text, which the platform's may be behind.
            Edit::Caret {
                anchor: start,
                focus: end,
                line_end: false,
                column: None,
            },
            Edit::Replace {
                text: String::new(),
                cursor: 1,
                composing: false,
            },
        ];
        let edits = if done && still.as_ref() == Some(&cut.text) {
            &edits[..]
        } else {
            &[]
        };
        self.edit_input(cut.token, &cut.identity, edits, false)
    }
}
