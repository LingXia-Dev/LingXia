//! Bounded host input messages. Called only on the owning View worker.
use crate::{
    ViewSession,
    text::{
        caret::{Act, Motion, Toward, Unit},
        input::{Edit, MAX_BATCH_EDITS, OffsetUnit},
    },
};
use serde::Deserialize;

pub const MAX_REQUEST_BYTES: usize = crate::protocol::limits::INPUT_REQUEST_BYTES;
/// A paste carries the clipboard's text and HTML, so it alone may be larger.
pub const MAX_PASTE_REQUEST_BYTES: usize = crate::protocol::limits::PASTE_REQUEST_BYTES;

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", deny_unknown_fields)]
enum Request {
    DragHitTest {
        identity: String,
        generation: crate::session::lifecycle::CommitTicket,
        token: u64,
        point: [f32; 2],
        edge: [i8; 2],
    },
    HitTest {
        identity: String,
        generation: crate::session::lifecycle::CommitTicket,
        point: [f32; 2],
        word: bool,
    },
    Focus {
        identity: String,
        generation: crate::session::lifecycle::CommitTicket,
    },
    Query {
        identity: String,
        token: u64,
    },
    Blur {
        identity: String,
        token: u64,
    },
    Edit {
        identity: String,
        token: u64,
        edits: Vec<HostEdit>,
        submit: bool,
    },
    /// What the system's autofill put in the page's fields, all at once; no focus moves. Only a
    /// host and its own core exchange it, so it stays out of `contracts/view/schema.json`: a new
    /// contract hash would refuse every bundle already built.
    Fill {
        fields: Vec<Fill>,
    },
    /// A paste into an editor with `onPaste`; the core inserts unless the page cancels.
    Paste {
        identity: String,
        token: u64,
        text: String,
        #[serde(default)]
        html: Option<String>,
        plain: bool,
        /// A pasted picture or copied files, already copied into the app's temp storage.
        #[serde(default)]
        files: Option<Vec<crate::session::files::HostFile>>,
        /// Flavours the platform left out: `"html"` past the budget, `"files"` it could not copy.
        #[serde(default)]
        omitted: Option<Vec<String>>,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Fill {
    identity: String,
    text: String,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", deny_unknown_fields)]
enum HostEdit {
    Selection {
        anchor: u32,
        focus: u32,
    },
    Move {
        unit: Unit,
        toward: Toward,
        act: Act,
    },
    SelectAll,
    Composition {
        start: u32,
        end: u32,
    },
    Replace {
        text: String,
        cursor: i32,
        composing: bool,
    },
    FinishComposition,
    ReturnKey,
    Undo,
    Redo,
    Copy,
    Cut,
    DeleteSurrounding {
        before: u32,
        after: u32,
        #[serde(rename = "codePoints")]
        code_points: bool,
    },
}

impl From<HostEdit> for Edit {
    fn from(edit: HostEdit) -> Self {
        match edit {
            HostEdit::Selection { anchor, focus } => Self::Selection { anchor, focus },
            HostEdit::Move { unit, toward, act } => Self::Move(Motion { unit, toward, act }),
            HostEdit::SelectAll => Self::SelectAll,
            HostEdit::Composition { start, end } => Self::Composition { start, end },
            HostEdit::Replace {
                text,
                cursor,
                composing,
            } => Self::Replace {
                text,
                cursor,
                composing,
            },
            HostEdit::FinishComposition => Self::FinishComposition,
            HostEdit::ReturnKey => Self::ReturnKey,
            HostEdit::Undo => Self::Undo,
            HostEdit::Redo => Self::Redo,
            HostEdit::Copy => Self::Copy,
            HostEdit::Cut => Self::Cut,
            HostEdit::DeleteSurrounding {
                before,
                after,
                code_points,
            } => Self::DeleteSurrounding {
                before,
                after,
                unit: if code_points {
                    OffsetUnit::CodePoint
                } else {
                    OffsetUnit::Utf16
                },
            },
        }
    }
}

impl Request {
    fn within_safe_integer_bounds(&self) -> bool {
        const MAX: u64 = crate::protocol::MAX_FRAME_SAFE_INTEGER;
        match *self {
            Self::DragHitTest {
                generation, token, ..
            } => generation.get() <= MAX && token <= MAX,
            Self::HitTest { generation, .. } | Self::Focus { generation, .. } => {
                generation.get() <= MAX
            }
            Self::Query { token, .. }
            | Self::Blur { token, .. }
            | Self::Edit { token, .. }
            | Self::Paste { token, .. } => token <= MAX,
            Self::Fill { .. } => true,
        }
    }
}

/// The last of a request's `edits`: the one a page may hear before the editor acts.
pub(crate) fn last_of(edits: &serde_json::Value) -> Option<Edit> {
    let last = edits.as_array()?.last()?;
    Some(HostEdit::deserialize(last).ok()?.into())
}

/// Whether `request` is a well-formed host input request (the platforms' builders are tested against it).
#[cfg(test)]
pub(crate) fn parses(request: &str) -> bool {
    serde_json::from_str::<Request>(request).is_ok_and(|req| req.within_safe_integer_bounds())
}

impl ViewSession {
    /// Returns JSON null for an expired connection or stale focus request.
    pub fn input_request(&mut self, request: &str) -> Result<String, String> {
        self.platform_request(request, self.seen_commit.get(), false)
    }

    pub(super) fn platform_request(
        &mut self,
        request: &str,
        reconciled: u64,
        named: bool,
    ) -> Result<String, String> {
        let size = request.len();
        let request: Request =
            serde_json::from_str(request).map_err(|_| "VIEW_INPUT: invalid host request")?;
        if !request.within_safe_integer_bounds() {
            return Err("VIEW_INPUT: invalid host request".into());
        }
        if size > MAX_REQUEST_BYTES && !matches!(request, Request::Paste { .. }) {
            return Err("VIEW_INPUT: request budget exceeded".into());
        }
        if matches!(
            request,
            Request::Focus { .. }
                | Request::Blur { .. }
                | Request::Edit { .. }
                | Request::Fill { .. }
                | Request::Paste { .. }
        ) {
            self.input_serial += 1;
            if !matches!(request, Request::Edit { .. }) {
                self.typing = Default::default();
            }
        }
        let reply = match request {
            Request::DragHitTest {
                identity,
                generation,
                token,
                point,
                edge,
            } => {
                let selection =
                    self.drag_hit_test_input(generation, &identity, token, point, edge)?;
                return serde_json::to_string(
                    &selection.map(|selection| serde_json::json!({"selection":selection})),
                )
                .map_err(|e| e.to_string());
            }
            Request::HitTest {
                identity,
                generation,
                point,
                word,
            } => {
                let selection = self.hit_test_input(generation, &identity, point, word)?;
                return serde_json::to_string(
                    &selection.map(|selection| serde_json::json!({"selection":selection})),
                )
                .map_err(|e| e.to_string());
            }
            Request::Focus {
                identity,
                generation,
            } => self.focus_input(generation, &identity)?,
            Request::Query { identity, token } => self.input_state(token, &identity),
            Request::Blur { identity, token } => {
                return Ok(self.blur_input(token, &identity)?.to_string());
            }
            Request::Edit {
                identity,
                token,
                edits,
                submit,
            } => {
                if edits.len() + usize::from(submit) > MAX_BATCH_EDITS {
                    return Err("VIEW_INPUT: too many edits".into());
                }
                let edits: Vec<_> = edits.into_iter().map(Edit::from).collect();
                self.request_edits(token, &identity, &edits, submit, reconciled, named)?
            }
            Request::Fill { fields } => {
                let fields = fields
                    .into_iter()
                    .map(|field| (field.identity, field.text))
                    .collect();
                let filled = self.fill_editors(fields)?;
                return Ok(serde_json::json!({ "needsViewRender": filled }).to_string());
            }
            Request::Paste {
                identity,
                token,
                text,
                html,
                plain,
                files,
                omitted,
            } => {
                use crate::session::files;
                const FLAVORS: &[&str] = &["text", "html", "files"];
                if size > MAX_PASTE_REQUEST_BYTES {
                    log::error!(target: "lingxia_view", "editor {identity} left out a paste of {size} bytes");
                    let reply = self.edit_input(token, &identity, &[], false)?;
                    return serde_json::to_string(&reply).map_err(|e| e.to_string());
                }
                let omitted = omitted.unwrap_or_default();
                let files = files.unwrap_or_default();
                files::check(&files)?;
                let paste = crate::session::editing::Paste {
                    text,
                    html,
                    plain,
                    text_omitted: files::omits(&omitted, FLAVORS, "text")?,
                    html_omitted: files::omits(&omitted, FLAVORS, "html")?,
                    files,
                    files_omitted: files::omits(&omitted, FLAVORS, "files")?,
                };
                self.paste_input(token, &identity, paste)?
            }
        };
        serde_json::to_string(&reply).map_err(|e| e.to_string())
    }
}

/// The input protocol's `paste` request. Text and html past their cap or the request's budget are
/// left out and named in `omitted`, never sent to be refused.
pub fn paste_request(
    identity: &str,
    token: u64,
    text: &str,
    html: Option<&str>,
    files: Vec<serde_json::Value>,
    files_omitted: bool,
) -> serde_json::Value {
    use crate::protocol::limits;
    use serde_json::json;
    let build = |text: Option<&str>, html_kept: bool| {
        let mut request = json!({
            "op": "paste",
            "identity": identity,
            "token": token,
            "text": text.unwrap_or_default(),
            "plain": false,
        });
        if let Some(html) = html.filter(|_| html_kept) {
            request["html"] = json!(html);
        }
        if !files.is_empty() {
            request["files"] = json!(files);
        }
        let omitted: Vec<&str> = [
            (text.is_none(), "text"),
            (html.is_some() && !html_kept, "html"),
            (files_omitted, "files"),
        ]
        .into_iter()
        .filter_map(|(left_out, name)| left_out.then_some(name))
        .collect();
        if !omitted.is_empty() {
            request["omitted"] = json!(omitted);
        }
        request
    };
    let fits = |request: &serde_json::Value| request.to_string().len() <= MAX_PASTE_REQUEST_BYTES;
    let text = Some(text).filter(|text| text.len() <= limits::CLIPBOARD_BYTES);
    let mut request = build(
        text,
        html.is_some_and(|html| html.len() <= limits::CLIPBOARD_BYTES),
    );
    if !fits(&request) {
        request = build(text, false);
    }
    if !fits(&request) {
        request = build(None, false);
    }
    request
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_queries_reject_stale_frames_and_unpresented_edits() {
        let source = crate::session::tests::source(
            "function render(){return h('input',{value:'hello world',style:{height:50,fontSize:20,padding:8}})}",
        );
        let mut page = ViewSession::new(&source).unwrap();
        let frame = page.prepare_native(300, 100, 1.0, true, None, Ok).unwrap();
        let id = &frame.nodes[0].identity;
        let generation = page.generation();
        let request=serde_json::json!({"op":"hitTest","identity":id,"generation":generation,"point":[12,20],"word":true}).to_string();
        let reply: serde_json::Value =
            serde_json::from_str(&page.input_request(&request).unwrap()).unwrap();
        assert_eq!(reply["selection"], serde_json::json!([0, 5]));
        let focused = page.focus_input(generation, id).unwrap().unwrap();
        assert_eq!(page.input_request(&request).unwrap(), "null");
        page.prepare_native(300, 100, 1.0, false, None, Ok).unwrap();
        // The focus redecorated the field but moved none of its text: the older frame still answers.
        let reply: serde_json::Value =
            serde_json::from_str(&page.input_request(&request).unwrap()).unwrap();
        assert_eq!(reply["selection"], serde_json::json!([0, 5]));
        let current = page.generation();
        assert!(
            page.hit_test_input(current, id, [12.0, 20.0], false)
                .unwrap()
                .is_some()
        );
        page.edit_input(
            focused.token,
            id,
            &[Edit::Replace {
                text: "changed".into(),
                cursor: 1,
                composing: false,
            }],
            false,
        )
        .unwrap();
        assert!(
            page.hit_test_input(current, id, [12.0, 20.0], false)
                .unwrap()
                .is_none()
        );
        assert!(
            page.prepare_native::<()>(300, 100, 1.0, false, None, |_| Err(
                "failed presentation".into()
            ))
            .is_err()
        );
        assert!(
            page.hit_test_input(current, id, [12.0, 20.0], false)
                .unwrap()
                .is_none()
        );
    }

    /// A paste reaches `onPaste` with its flavours; a handler that cancels inserts its own
    /// result, otherwise the core inserts the plain text (line breaks as spaces on one line).
    #[test]
    fn a_paste_reaches_on_paste_and_inserts_unless_cancelled() {
        use serde_json::{Value, json};
        let source = crate::session::tests::source(
            "function render(){const doc=useLocal('ab'),line=useLocal(''),seen=useLocal(''),editor=useEditor();return h('view',{},h('textarea',{bind:doc,ref:editor,'aria-label':'Doc',style:{height:60},onPaste:e=>{seen.set(JSON.stringify([e.text,e.html??null,e.selection.start,e.selection.end,e.plain,e.omitted]));if(e.html){e.preventDefault();editor.replaceRange(e.selection.start,e.selection.end,'<'+e.text+'>')}}}),h('input',{bind:line,'aria-label':'Line',style:{height:30}}),h('text',{},seen.value))}",
        );
        let mut page = ViewSession::new(&source).unwrap();
        let frame = page.prepare_native(300, 200, 1.0, true, None, Ok).unwrap();
        let editors: Vec<String> = frame
            .nodes
            .iter()
            .filter(|node| node.input.is_some())
            .map(|node| node.identity.to_string())
            .collect();
        let (doc, line) = (&editors[0], &editors[1]);
        let focus = |page: &mut ViewSession, id: &str| {
            let generation = page.generation();
            page.focus_input(generation, id).unwrap().unwrap().token
        };
        let request = |page: &mut ViewSession, value: Value| -> Value {
            serde_json::from_str(&page.input_request(&value.to_string()).unwrap()).unwrap()
        };
        let seen = |page: &mut ViewSession| -> Value {
            let frame = page.prepare_native(300, 200, 1.0, true, None, Ok).unwrap();
            let text = frame
                .nodes
                .iter()
                .rev()
                .find(|n| n.tag == "text")
                .unwrap()
                .text
                .clone();
            serde_json::from_str(&text).unwrap()
        };
        let token = focus(&mut page, doc);
        request(
            &mut page,
            json!({"op":"edit","identity":doc,"token":token,"edits":[{"op":"selection","anchor":1,"focus":1}],"submit":false}),
        );
        let reply = request(
            &mut page,
            json!({"op":"paste","identity":doc,"token":token,"text":"3*4","html":"<b>3*4</b>","plain":false}),
        );
        assert_eq!(reply["needsViewRender"], true);
        assert_eq!(
            seen(&mut page),
            json!(["3*4", "<b>3*4</b>", 1, 1, false, []])
        );
        let state = request(
            &mut page,
            json!({"op":"query","identity":doc,"token":token}),
        );
        assert_eq!(
            state["state"]["text"], "a<3*4>b",
            "the handler's own insert, not the default"
        );
        // A plain paste carries no html, so the handler lets the default insert it.
        let reply = request(
            &mut page,
            json!({"op":"paste","identity":doc,"token":token,"text":"x\r\ny","html":"<i>x</i>","plain":true}),
        );
        assert_eq!(reply["state"]["text"], "a<3*4>x\nyb");
        assert_eq!(seen(&mut page)[1], Value::Null);
        // Too large an html is left out and named.
        let big = "<p>".repeat(crate::protocol::limits::CLIPBOARD_BYTES / 3 + 1);
        request(
            &mut page,
            json!({"op":"paste","identity":doc,"token":token,"text":"","html":big,"plain":false}),
        );
        assert_eq!(seen(&mut page)[5], json!(["html"]));
        // No handler: the core inserts, a single line taking breaks as spaces.
        let token = focus(&mut page, line);
        let reply = request(
            &mut page,
            json!({"op":"paste","identity":line,"token":token,"text":"one\ntwo","plain":false}),
        );
        assert_eq!(reply["state"]["text"], "one two");
    }

    /// A paste with no text (html alone, a picture, or files that all failed to copy) leaves the
    /// selection standing when the page does not take it.
    #[test]
    fn a_paste_without_text_keeps_the_selection() {
        use serde_json::{Value, json};
        for handler in ["", ",onPaste(){}"] {
            let source = crate::session::tests::source(&format!(
                "function render(){{const doc=useLocal('abc');return h('textarea',{{bind:doc,'aria-label':'Doc',style:{{height:60}}{handler}}})}}",
            ));
            let mut page = ViewSession::new(&source).unwrap();
            let frame = page.prepare_native(300, 200, 1.0, true, None, Ok).unwrap();
            let doc = frame.nodes[0].identity.to_string();
            let generation = page.generation();
            let token = page.focus_input(generation, &doc).unwrap().unwrap().token;
            let mut request = |value: Value| -> Value {
                serde_json::from_str(&page.input_request(&value.to_string()).unwrap()).unwrap()
            };
            request(
                json!({"op":"edit","identity":doc,"token":token,"edits":[{"op":"selection","anchor":1,"focus":3}],"submit":false}),
            );
            for (flavor, brought) in [("html", json!("<img>")), ("omitted", json!(["files"]))] {
                let mut paste =
                    json!({"op":"paste","identity":doc,"token":token,"text":"","plain":false});
                paste[flavor] = brought;
                let state = &request(paste)["state"];
                assert_eq!(state["text"], "abc", "{flavor}{handler}");
                assert_eq!(state["selection"], json!([1, 3]), "{flavor}{handler}");
            }
        }
    }

    /// A platform that left the html out to stay in budget names it; the page hears that, and
    /// the plain text still goes in.
    #[test]
    fn a_paste_whose_html_the_platform_left_out_names_it_omitted() {
        use serde_json::{Value, json};
        let source = crate::session::tests::source(
            "function render(){const doc=useLocal('ab'),seen=useLocal('');return h('view',{},h('textarea',{bind:doc,'aria-label':'Doc',style:{height:60},onPaste:e=>seen.set(JSON.stringify([e.html??null,e.omitted]))}),h('text',{},seen.value))}",
        );
        let mut page = ViewSession::new(&source).unwrap();
        let frame = page.prepare_native(300, 200, 1.0, true, None, Ok).unwrap();
        let doc = frame
            .nodes
            .iter()
            .find(|node| node.input.is_some())
            .unwrap()
            .identity
            .to_string();
        let generation = page.generation();
        let token = page.focus_input(generation, &doc).unwrap().unwrap().token;
        let request = |page: &mut ViewSession, value: Value| page.input_request(&value.to_string());
        request(
            &mut page,
            json!({"op":"edit","identity":doc,"token":token,"edits":[{"op":"selection","anchor":2,"focus":2}],"submit":false}),
        )
        .unwrap();
        let reply: Value = serde_json::from_str(
            &request(
                &mut page,
                json!({"op":"paste","identity":doc,"token":token,"text":"x","plain":false,"omitted":["html"]}),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(reply["state"]["text"], "abx");
        let frame = page.prepare_native(300, 200, 1.0, true, None, Ok).unwrap();
        let seen = &frame
            .nodes
            .iter()
            .rev()
            .find(|n| n.tag == "text")
            .unwrap()
            .text;
        assert_eq!(
            serde_json::from_str::<Value>(seen).unwrap(),
            json!([null, ["html"]])
        );
        assert!(
            request(
                &mut page,
                json!({"op":"paste","identity":doc,"token":token,"text":"x","plain":false,"omitted":["rtf"]}),
            )
            .is_err()
        );
    }

    /// A pasted picture reaches `onPaste` as its temp copy; a plain paste carries none, files
    /// the platform could not copy are named, and a native path never reaches the page.
    #[test]
    fn a_pasted_picture_reaches_on_paste_as_its_temp_copy() {
        use serde_json::{Value, json};
        let source = crate::session::tests::source(
            "function render(){const doc=useLocal(''),seen=useLocal('');return h('view',{},h('textarea',{bind:doc,'aria-label':'Doc',style:{height:60},onPaste:e=>seen.set(JSON.stringify([e.files,e.omitted]))}),h('text',{},seen.value))}",
        );
        let mut page = ViewSession::new(&source).unwrap();
        let frame = page.prepare_native(300, 200, 1.0, true, None, Ok).unwrap();
        let doc = frame
            .nodes
            .iter()
            .find(|node| node.input.is_some())
            .unwrap()
            .identity
            .to_string();
        let generation = page.generation();
        let token = page.focus_input(generation, &doc).unwrap().unwrap().token;
        let paste = |page: &mut ViewSession, files: Value, plain: bool, omitted: Value| {
            page.input_request(
                &json!({"op":"paste","identity":doc,"token":token,"text":"","plain":plain,"files":files,"omitted":omitted})
                    .to_string(),
            )
            .map(|_| {
                let frame = page.prepare_native(300, 200, 1.0, true, None, Ok).unwrap();
                let text = &frame.nodes.iter().rev().find(|n| n.tag == "text").unwrap().text;
                serde_json::from_str::<Value>(text).unwrap()
            })
        };
        let shot =
            json!({"path":"lx://temp/0f3a","type":"image/png","name":"Screenshot.png","size":5120});
        assert_eq!(
            paste(&mut page, json!([shot]), false, json!(["files"])).unwrap(),
            json!([[shot], ["files"]])
        );
        assert_eq!(
            paste(&mut page, json!([shot]), true, Value::Null).unwrap(),
            json!([[], []]),
            "a plain paste asked for text alone"
        );
        let native = json!({"path":"/Users/me/Desktop/a.png","type":"image/png","size":1});
        assert!(paste(&mut page, json!([native]), false, Value::Null).is_err());
    }

    #[test]
    fn protocol_rejects_control_edits_and_ambiguous_offsets() {
        for edit in [
            r#"{"op":"focus"}"#,
            r#"{"op":"value","text":"override"}"#,
            r#"{"op":"selection","anchor":-1,"focus":0}"#,
            r#"{"op":"selection","anchor":0.5,"focus":0}"#,
            r#"{"op":"selection","anchor":0,"focus":0,"extra":true}"#,
            r#"{"op":"replace","text":"\ud800","cursor":1,"composing":true}"#,
        ] {
            assert!(serde_json::from_str::<HostEdit>(edit).is_err(), "{edit}");
        }
        let edit: HostEdit = serde_json::from_str(
            r#"{"op":"replace","text":"\u4f60\ud83d\ude00","cursor":-1,"composing":true}"#,
        )
        .unwrap();
        assert!(
            matches!(Edit::from(edit), Edit::Replace { text, cursor: -1, composing: true } if text == "\u{4f60}\u{1f600}")
        );
    }

    #[test]
    fn a_paste_carries_its_files_and_names_what_it_left_out() {
        use serde_json::json;
        let file = json!({"path": "lx://temp/abc", "type": "text/plain", "size": 1});
        let request = paste_request("doc", 7, "x", Some("<b>x</b>"), vec![file.clone()], true);
        assert_eq!(
            request,
            json!({
                "op": "paste", "identity": "doc", "token": 7, "text": "x", "plain": false,
                "html": "<b>x</b>", "files": [file], "omitted": ["files"],
            })
        );
        let bare = paste_request("doc", 7, "x", None, Vec::new(), false);
        assert!(bare.get("files").is_none() && bare.get("omitted").is_none());
    }

    #[test]
    fn what_is_past_its_cap_or_the_request_budget_is_left_out_and_named() {
        use serde_json::json;
        let left = |text: &str, html: &str, files_omitted| {
            let request = paste_request("doc", 1, text, Some(html), Vec::new(), files_omitted);
            assert!(request.to_string().len() <= MAX_PASTE_REQUEST_BYTES);
            let html = request.get("html").is_some();
            (
                request["text"] == json!(text),
                html,
                request["omitted"].clone(),
            )
        };
        let long = "a".repeat(crate::protocol::limits::CLIPBOARD_BYTES + 1);
        assert_eq!(left("x", &long, false), (true, false, json!(["html"])));
        assert_eq!(left(&long, "<b>", false), (false, true, json!(["text"])));
        // Escaped, a quote takes two bytes and a control letter six.
        let whole = "h".repeat(crate::protocol::limits::CLIPBOARD_BYTES);
        let quotes = "\"".repeat(crate::protocol::limits::CLIPBOARD_BYTES);
        assert_eq!(
            left(&quotes, &whole, true),
            (true, false, json!(["html", "files"]))
        );
        let control = "\u{1}".repeat(crate::protocol::limits::CLIPBOARD_BYTES);
        assert_eq!(
            left(&control, "<b>", false),
            (false, false, json!(["text", "html"]))
        );
    }
}
