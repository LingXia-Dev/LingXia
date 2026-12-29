//! What a page's `onChange` leaves in the cell of a bound editor.
use super::editor_keys::Bench;
use super::*;
use crate::interaction::view::Key;
use serde_json::{Value, json};

pub(super) struct Field {
    pub(super) bench: Bench,
    identity: Value,
    token: Value,
}

impl Field {
    /// A page with one editor of `props`, focused; `v` is its cell, `log` a second one.
    pub(super) fn open(name: &'static str, start: &str, props: &str) -> Self {
        Self::open_as("textarea", name, start, props)
    }

    pub(super) fn open_as(tag: &str, name: &'static str, start: &str, props: &str) -> Self {
        let page = format!(
            "function render(){{const v=useLocal('{start}'),log=useLocal('');const say=s=>log.set(log.value+s+' ');return h('page',{{}},h('{tag}',{{'data-testid':'q','aria-label':'Q',{props}}}),h('text',{{'data-testid':'log'}},log.value||'-'),h('text',{{'data-testid':'cell'}},v.value||'-'))}}"
        );
        let bench = Bench::with(name, &page);
        let (identity, token) = bench.focus("q");
        bench.host.adapter().log.lock().unwrap().holds.clear();
        Self {
            bench,
            identity,
            token,
        }
    }

    fn request(&self, edits: Value) -> Value {
        json!({"op":"edit","identity":self.identity,"token":self.token,"submit":false,"edits":edits})
    }

    /// `request` about this editor.
    pub(super) fn ask(&self, mut request: Value) -> Value {
        request["identity"] = self.identity.clone();
        request["token"] = self.token.clone();
        self.bench.ask(request)
    }

    /// The editor's state in the reply.
    pub(super) fn edit(&self, edits: Value) -> Value {
        self.bench.ask(self.request(edits))["state"].clone()
    }

    /// Sends every one of `batches` before the first is answered.
    pub(super) fn at_once(&self, batches: &[Value]) {
        for edits in batches {
            let request = self.request(edits.clone());
            self.bench.host.input(request.to_string(), |_| {});
        }
        self.bench.settle();
    }

    pub(super) fn state(&self) -> Value {
        let query = json!({"op":"query","identity":self.identity,"token":self.token});
        self.bench.ask(query)["state"].clone()
    }

    pub(super) fn log(&self) -> String {
        self.bench.text("log")
    }

    pub(super) fn holds(&self) -> Vec<Hold> {
        let log = self.bench.host.adapter().log.lock().unwrap();
        log.holds.iter().map(|(hold, _)| *hold).collect()
    }
}

pub(super) fn typed(text: &str) -> Value {
    json!({"op":"replace","text":text,"cursor":1,"composing":false})
}

fn caret(at: u32) -> Value {
    json!({"op":"selection","anchor":at,"focus":at})
}

fn backspace() -> Value {
    json!({"op":"move","unit":"character","toward":"back","act":"delete"})
}

const DIGITS: &str = "bind:v,onChange(t){say(t);v.set(t.replace(/[^0-9]/g,''))}";

#[test]
fn a_bound_field_refuses_a_letter_and_undo_takes_back_what_it_took() {
    let field = Field::open("test-refuse", "", DIGITS);
    field.edit(json!([typed("1")]));
    field.edit(json!([caret(0)]));
    field.edit(json!([caret(1)]));
    field.edit(json!([typed("2")]));
    // The refused letter would be a step of its own.
    field.edit(json!([caret(0)]));
    field.edit(json!([caret(2)]));
    let refused = field.edit(json!([typed("a")]));
    assert_eq!(refused["text"], "12", "in the reply, before any frame");
    assert_eq!(refused["selection"], json!([2, 2]));
    field.bench.settle();
    assert_eq!(field.state()["text"], "12");
    assert_eq!(field.edit(json!([{"op":"undo"}]))["text"], "1");
    field.bench.settle();
    assert_eq!(field.state()["text"], "1");
    assert_eq!(field.edit(json!([{"op":"redo"}]))["text"], "12");
}

#[test]
fn letters_of_one_turn_are_judged_one_by_one() {
    let field = Field::open("test-refuse-turn", "", DIGITS);
    field.at_once(&["1", "a", "b", "2"].map(|letter| json!([typed(letter)])));
    assert_eq!(field.log(), "1 1a 1b 12 ", "none hears a refused letter");
    assert_eq!(field.state()["text"], "12");
    assert_eq!(field.bench.text("cell"), "12");
    assert_eq!(field.edit(json!([{"op":"undo"}]))["text"], "");
}

#[test]
fn an_offset_counted_with_refused_letters_keeps_the_field_open() {
    let field = Field::open("test-refuse-offset", "", DIGITS);
    // The keyboard goes on from the letters it typed before it learns they are gone.
    field.at_once(&[
        json!([typed("a")]),
        json!([typed("b")]),
        json!([caret(2), typed("1")]),
    ]);
    assert_eq!(field.state()["text"], "1");
    assert!(field.bench.host.failure().is_none());
}

#[test]
fn a_correction_of_a_word_the_page_moved_replaces_that_word() {
    let props = "bind:v,onChange(t){say(t);v.set(t.replaceAll(' ',''))}";
    let field = Field::open("test-refuse-correction", "ana", props);
    let teh = json!({"op":"selection","anchor":4,"focus":7});
    // The space is refused behind the keyboard's back, which then corrects the word it typed.
    field.at_once(&[
        json!([typed(" ")]),
        json!([typed("t")]),
        json!([typed("e")]),
        json!([typed("h")]),
        json!([teh, typed("the")]),
    ]);
    assert_eq!(field.state()["text"], "anathe");
    let word = json!({"op":"composition","start":4,"end":7});
    field.edit(json!([caret(3)]));
    field.at_once(&[json!([typed(" ")]), json!([word, typed("THE")])]);
    assert_eq!(field.state()["text"], "anaTHE");
}

#[test]
fn a_backspace_deletes_the_digit_before_the_caret_of_a_text_the_page_grouped() {
    let props = "bind:v,onChange(t){const d=t.replace(/[^0-9]/g,'');v.set(d.length>3?d.slice(0,3)+' '+d.slice(3):d)}";
    let back = json!({"op":"deleteSurrounding","before":1,"after":0,"codePoints":true});
    let field = Field::open("test-group-back", "138", props);
    field.at_once(&[json!([typed("1")]), json!([typed("2")]), json!([back])]);
    assert_eq!(field.state()["text"], "138 1");
    // Over a selection the core carried along with its text.
    let field = Field::open("test-group-back-over", "138", props);
    field.at_once(&[
        json!([typed("1")]),
        json!([{"op":"selectAll"}]),
        json!([typed("")]),
    ]);
    assert_eq!(field.state()["text"], "");
}

#[test]
fn an_answer_the_platform_does_not_take_leaves_it_counting_in_its_own_text() {
    let field = Field::open("test-refuse-untaken", "", DIGITS);
    let (host, third) = (
        field.bench.host.clone(),
        field.request(json!([caret(2), typed("1")])),
    );
    let first = field.request(json!([typed("a")]));
    field.bench.host.input(first.to_string(), move |_| {
        // The second is on its way: the platform goes on from "a5".
        host.input(third.to_string(), |_| {});
    });
    let second = field.request(json!([typed("5")]));
    field.bench.host.input(second.to_string(), |_| {});
    field.bench.settle();
    assert_eq!(field.state()["text"], "51");
}

#[test]
fn a_paste_too_long_for_the_field_leaves_it_as_it_was() {
    for props in ["bind:v", "bind:v,onPaste(){say('paste')}"] {
        let field = Field::open("test-paste-long", "", props);
        let paste = |length: usize| {
            let text = "x".repeat(length);
            json!({"op":"paste","identity":field.identity,"token":field.token,"text":text,"plain":false})
        };
        let length = |reply: Value| reply["state"]["text"].as_str().unwrap().len();
        assert_eq!(length(field.bench.ask(paste(64 * 1024 + 1))), 0);
        assert_eq!(length(field.bench.ask(paste(7 * 1024 * 1024))), 0);
        assert_eq!(length(field.bench.ask(paste(40 * 1024))), 40 * 1024);
        assert_eq!(length(field.bench.ask(paste(40 * 1024))), 40 * 1024);
        field.bench.settle();
        assert!(field.bench.host.failure().is_none(), "{props}");
        assert_eq!(
            length(json!({"state": field.edit(json!([typed("y")]))})),
            40 * 1024 + 1
        );
    }
}

#[test]
fn a_wrong_offset_is_dropped_and_typing_goes_on() {
    let field = Field::open("test-wrong-offset", "ab", "bind:v");
    let kept = field.edit(json!([caret(1), caret(9), typed("x")]));
    assert_eq!(
        (&kept["text"], &kept["selection"]),
        (&json!("ab"), &json!([2, 2]))
    );
    assert_eq!(field.edit(json!([typed("c")]))["text"], "abc");
    assert!(field.bench.host.failure().is_none());
}

#[test]
fn a_field_with_a_value_keeps_the_typing_its_page_does_not_take() {
    let field = Field::open("test-value-keeps", "", "value:v.value,onChange:say");
    field.edit(json!([typed("a")]));
    field.bench.settle();
    assert_eq!(field.state()["text"], "a");
    assert_eq!(field.log(), "a ");
}

#[test]
fn a_submit_hears_the_text_the_page_left() {
    let props = "bind:v,onChange(t){v.set(t.toUpperCase())},onSubmit(e){say(e.value)}";
    let field = Field::open("test-refuse-submit", "", props);
    let mut request = field.request(json!([typed("a")]));
    request["submit"] = true.into();
    field.bench.ask(request);
    field.bench.settle();
    assert_eq!(field.log(), "A ");
}

#[test]
fn a_page_edit_in_on_change_stays_an_undo_step_of_its_own() {
    let page = "function render(){const v=useLocal(''),e=useEditor();return h('page',{},h('textarea',{'data-testid':'q','aria-label':'Q',bind:v,ref:e,onChange(t){if(t.endsWith(':)'))e.replaceRange(t.length-2,t.length,'!')}}))}";
    let bench = Bench::with("test-refuse-page-edit", page);
    let (identity, token) = bench.focus("q");
    let field = Field {
        bench,
        identity,
        token,
    };
    field.edit(json!([typed("a:)")]));
    field.bench.settle();
    assert_eq!(field.state()["text"], "a!");
    assert_eq!(field.edit(json!([{"op":"undo"}]))["text"], "a:)");
}

const LISTED: &str = "bind:v,keys:{Backspace(e){e.preventDefault();say('back')}}";

#[test]
fn backspace_reaches_the_page_once_nothing_is_left_whatever_the_frame_shows() {
    let field = Field::open("test-back-stale", "ab", LISTED);
    // Three presses faster than any frame.
    field.at_once(&[(); 3].map(|()| json!([backspace()])));
    assert_eq!(field.state()["text"], "");
    assert_eq!(field.log(), "back ");
    // The shown field is empty and offers the key; the letter typed since goes first.
    let letter = field.request(json!([typed("c")]));
    field.bench.host.input(letter.to_string(), |_| {});
    assert!(field.bench.host.editor_key(Key::Backspace));
    field.bench.settle();
    assert_eq!(field.state()["text"], "");
    assert_eq!(field.log(), "back ");
    assert!(field.bench.key(Key::Backspace));
    assert_eq!(field.log(), "back back ", "once for one press");
}

#[test]
fn every_way_a_keyboard_deletes_reaches_the_page_at_the_start() {
    let field = Field::open("test-back-ways", "ab", LISTED);
    let surrounding =
        |points: bool| json!({"op":"deleteSurrounding","before":1,"after":0,"codePoints":points});
    field.edit(json!([caret(0)]));
    field.edit(json!([surrounding(true)]));
    field.edit(json!([surrounding(false)]));
    field.edit(json!([{"op":"finishComposition"}, surrounding(true)]));
    field.bench.settle();
    assert_eq!(
        (field.log().as_str(), &field.state()["text"]),
        ("back back back ", &json!("ab"))
    );
    // Not a Backspace: forward, over a selection, or in a composition.
    field.edit(json!([{"op":"move","unit":"character","toward":"forward","act":"delete"}]));
    field.edit(json!([{"op":"selection","anchor":1,"focus":0}]));
    field.edit(json!([backspace()]));
    field.edit(json!([{"op":"replace","text":"n","cursor":0,"composing":true}]));
    field.edit(json!([backspace()]));
    field.bench.settle();
    assert_eq!(field.log(), "back back back ");
}

#[test]
fn a_backspace_at_the_start_that_the_page_lets_pass_does_nothing() {
    let field = Field::open(
        "test-back-passed",
        "ab",
        "bind:v,keys:{Backspace(){say('back')}}",
    );
    field.edit(json!([caret(0)]));
    field.edit(json!([backspace()]));
    field.bench.settle();
    assert!(field.bench.key(Key::Backspace));
    assert_eq!(field.log(), "back back ");
    assert_eq!(field.state()["text"], "ab");
}

#[test]
fn a_deletion_holds_what_follows_only_where_the_page_may_hear_it() {
    let field = Field::open("test-back-holds", "ab", LISTED);
    field.edit(json!([backspace()]));
    assert_eq!(
        field.holds(),
        [Hold::Begin, Hold::End],
        "over with the reply: no frame is awaited"
    );
    let field = Field::open("test-back-holds-none", "ab", "bind:v");
    field.edit(json!([backspace()]));
    assert_eq!(field.holds(), []);
}

fn preedit(text: &str) -> Value {
    json!({"op":"replace","text":text,"cursor":1,"composing":true})
}

fn return_key() -> Value {
    json!([{"op":"returnKey"}])
}

#[test]
fn return_finishes_the_word_before_the_page_prevents_the_break() {
    let field = Field::open(
        "test-return-preedit",
        "",
        "bind:v,onChange(t,e){say(t+'/'+e.composing)},keys:{Enter(e){say(e.key+':'+v.value+'@'+e.selection.start);e.preventDefault()}}",
    );
    field.edit(json!([preedit("ni")]));
    let state = field.edit(return_key());
    assert_eq!(state["text"], "ni");
    assert_eq!(state["selection"], json!([2, 2]));
    assert!(state["composition"].is_null());
    field.bench.settle();
    assert_eq!(field.log(), "ni/true ni/false Enter:ni@2 ");
    assert_eq!(field.edit(json!([{"op":"undo"}]))["text"], "");
}

#[test]
fn an_action_offers_enter_after_the_word_and_submits_only_when_let_pass() {
    for tag in ["input", "textarea"] {
        for (prevent, action) in [(true, true), (false, true), (true, false), (false, false)] {
            let props = format!(
                "bind:v,enterKeyHint:'send',onChange(t,e){{say(t+'/'+e.composing)}},keys:{{Enter(e){{say(e.key+':'+v.value);if({prevent})e.preventDefault()}}}},onSubmit(e){{say('submit:'+e.value)}}"
            );
            let field = Field::open_as(tag, "test-return-action", "", &props);
            let edits = if action {
                json!([preedit("hi")])
            } else {
                json!([preedit("hi"), {"op":"returnKey"}])
            };
            let reply = field.ask(json!({"op":"edit","submit":action,"edits":edits}));
            field.bench.settle();
            assert_eq!(reply["state"]["text"], "hi");
            assert!(reply["state"]["composition"].is_null());
            assert_eq!(reply["hideOnSubmit"] == true, !prevent && tag == "input");
            assert_eq!(
                field.log(),
                if prevent {
                    "hi/true hi/false Enter:hi "
                } else {
                    "hi/true hi/false Enter:hi submit:hi "
                }
            );
            assert_eq!(field.holds(), [Hold::Begin, Hold::End]);
        }
    }
}

#[test]
fn hardware_return_let_pass_submits_once() {
    let field = Field::open_as(
        "input",
        "test-return-once",
        "hi",
        "bind:v,keys:{Enter(e){say(e.key)}},onSubmit(e){say('submit:'+e.value)}",
    );
    assert!(field.bench.key(Key::Activate));
    assert_eq!(field.log(), "Enter submit:hi ");
}

#[test]
fn a_return_let_pass_is_one_break_and_one_step() {
    let field = Field::open(
        "test-return-pass",
        "",
        "bind:v,maxLength:3,keys:{Enter(e){say(e.key+e.selection.start)}}",
    );
    let state = field.edit(json!([typed("ab"), {"op":"returnKey"}]));
    assert_eq!(state["text"], "ab\n");
    assert_eq!(field.edit(return_key())["text"], "ab\n");
    field.bench.settle();
    assert_eq!(field.log(), "Enter2 Enter3 ");
    assert_eq!(field.edit(json!([{"op":"undo"}]))["text"], "ab");
}

#[test]
fn an_unlisted_return_breaks_the_line_without_holding_input() {
    let field = Field::open("test-return-unlisted", "", "bind:v");
    assert_eq!(field.edit(return_key())["text"], "\n");
    assert!(field.holds().is_empty());
}

#[test]
fn shift_return_and_pasted_lines_do_not_offer_enter() {
    let field = Field::open(
        "test-return-shift",
        "",
        "bind:v,enterKeyHint:'send',keys:{Enter(e){say(e.key)}},onSubmit(){say('submit')}",
    );
    assert!(!field.bench.key(Key::ShiftEnter));
    field
        .bench
        .host
        .automation_request(
            &json!({"op":"act","css":"","action":{"kind":"press","key":"Shift+Enter"}}),
        )
        .unwrap();
    field.bench.settle();
    field.edit(json!([typed("a\nb")]));
    field.bench.settle();
    assert_eq!(field.log(), "-");
    assert_eq!(field.state()["text"], "\na\nb");
}

#[test]
fn a_read_only_editor_hears_return_but_keeps_its_text() {
    let field = Field::open(
        "test-return-read-only",
        "ab",
        "bind:v,readOnly:true,keys:{Enter(e){say(e.key)}}",
    );
    assert_eq!(field.edit(return_key())["text"], "ab");
    field.bench.settle();
    assert_eq!(field.log(), "Enter ");
}

const CHANGES: &str = "bind:v,onChange(t,e){say(t+'='+v.value+'/'+e.composing)}";

#[test]
fn a_bound_field_reports_one_final_value_for_each_composition() {
    let finish = json!({"op":"finishComposition"});
    for (end, expected) in [
        (typed("你"), "你"),
        (typed("ni"), "ni"),
        (finish.clone(), "ni"),
        (preedit(""), ""),
        (json!({"op":"undo"}), ""),
    ] {
        let field = Field::open("test-composition-end", "", CHANGES);
        field.at_once(&[json!([preedit("ni")]), json!([end]), json!([finish])]);
        assert_eq!(
            field.log(),
            format!("ni=ni/true {expected}={expected}/false ")
        );
        assert_eq!(field.state()["text"], expected);
    }
}

#[test]
fn blur_finishes_even_when_the_page_has_not_echoed_the_text() {
    let field = Field::open_as(
        "input",
        "test-compose-blur",
        "",
        "value:v.value,onChange(t,e){say(t+'/'+e.composing)},onBlur(){say('blur')}",
    );
    field.edit(json!([preedit("nih")]));
    field.ask(json!({"op":"blur"}));
    field.bench.settle();
    assert_eq!(field.log(), "nih/true nih/false blur ");
}

#[test]
fn moving_focus_finishes_before_blur_and_focus() {
    let page = "function render(){const log=useLocal(''),say=s=>log.set(log.value+s+' ');return h('page',{},
        h('input',{'data-testid':'q','aria-label':'Q',onChange(t,e){say(t+'/'+e.composing)},onBlur(){say('blur')}}),
        h('input',{'data-testid':'next','aria-label':'Next',onFocus(){say('focus')}}),
        h('text',{'data-testid':'log'},log.value||'-'))}";
    let bench = Bench::with("test-compose-focus", page);
    let (identity, token) = bench.focus("q");
    let field = Field {
        bench,
        identity,
        token,
    };
    field.edit(json!([preedit("ni")]));
    field.bench.settle();
    field.bench.focus("next");
    assert_eq!(field.log(), "ni/true ni/false blur focus ");
}

#[test]
fn a_page_replacement_ends_composition_silently() {
    let props = "value:v.value,onChange(t,e){say(t+'/'+e.composing);if(e.composing)v.set('page')}";
    let field = Field::open("test-compose-value", "", props);
    field.edit(json!([preedit("ni")]));
    field.bench.settle();
    assert_eq!(field.state()["text"], "page");
    assert!(field.state()["composition"].is_null());
    field.edit(json!([{"op":"finishComposition"}]));
    field.bench.settle();
    assert_eq!(field.log(), "ni/true ");
}

#[test]
fn a_keyboard_marking_a_finished_word_for_suggestions_adds_no_change() {
    let field = Field::open_as("input", "test-compose-mark", "ca", CHANGES);
    field.at_once(&[
        json!([typed("t"), {"op":"composition","start":0,"end":3}]),
        json!([caret(1)]),
        json!([{"op":"finishComposition"}]),
        json!([caret(3)]),
    ]);
    field.ask(json!({"op":"blur"}));
    field.bench.settle();
    assert_eq!(field.log(), "cat=cat/false ");
}

#[test]
fn finishing_as_typed_offers_the_visible_text_again() {
    for (refuse, expected) in [("e.composing", "ni"), ("true", "")] {
        let props = format!("bind:v,onChange(t,e){{say(t+'/'+e.composing);if({refuse})v.set('')}}");
        let field = Field::open("test-compose-refusal", "", &props);
        field.edit(json!([preedit("ni")]));
        field.bench.settle();
        assert_eq!(field.state()["text"], "ni");
        assert_eq!(
            field.edit(json!([{"op":"finishComposition"}]))["text"],
            expected
        );
        field.bench.settle();
        assert_eq!(field.log(), "ni/true ni/false ");
        assert_eq!(field.state()["text"], expected);
    }
}

#[test]
fn blur_offers_the_visible_text_even_after_a_bound_rewrite() {
    let props =
        "bind:v,onChange(t,e){if(e.composing)v.set('NI');else say(t)},onBlur(){say(v.value)}";
    let field = Field::open("test-compose-rewrite", "", props);
    field.edit(json!([preedit("ni")]));
    field.bench.settle();
    field.ask(json!({"op":"blur"}));
    field.bench.settle();
    assert_eq!(field.log(), "ni ni ");
    assert_eq!(field.bench.text("cell"), "ni");
}

#[test]
fn a_batch_can_finish_one_word_and_start_the_next() {
    let field = Field::open("test-compose-next", "", CHANGES);
    field.at_once(&[
        json!([preedit("ni")]),
        json!([typed("你"), preedit("hao")]),
        json!([typed("好")]),
    ]);
    assert_eq!(
        field.log(),
        "ni=ni/true 你=你/false 你hao=你hao/true 你好=你好/false "
    );
}

#[test]
fn a_plain_keystroke_is_the_only_change_even_on_blur() {
    let field = Field::open_as("input", "test-compose-ascii", "", CHANGES);
    field.edit(json!([typed("a")]));
    field.ask(json!({"op":"blur"}));
    field.bench.settle();
    assert_eq!(field.log(), "a=a/false ");
}

#[test]
fn a_number_input_reports_only_the_value_change() {
    let props = "type:'number',bind:v,onChange(t,e){say(t+'/'+e.composing+'/'+e.timeStamp)}";
    let field = Field::open_as("input", "test-compose-number", "", props);
    field
        .bench
        .host
        .automation_request(&json!({"op":"environment", "now":1767261630000_u64}))
        .unwrap();
    field.bench.settle();
    field.at_once(&[json!([preedit("1")]), json!([{"op":"finishComposition"}])]);
    assert_eq!(field.log(), "1/false/1767261630000 ");

    let props = "type:'number',bind:v,onChange(t){say(t);v.set('')}";
    let field = Field::open_as("input", "test-compose-number-refused", "", props);
    field.at_once(&[json!([preedit("1")]), json!([{"op":"finishComposition"}])]);
    assert_eq!(field.log(), "1 ");
    assert_eq!(field.state()["text"], "");
}

#[test]
fn a_paste_goes_in_when_its_handler_shows_something_above_the_field() {
    let page = "function render(){const v=useLocal('ac'),noticed=useLocal(false);return h('page',{},noticed.value&&h('text',{'data-testid':'notice'},'Attachment'),h('textarea',{'data-testid':'q','aria-label':'Q',bind:v,onPaste(){noticed.set(true)}}),h('text',{'data-testid':'cell'},v.value))}";
    let bench = Bench::with("test-paste-notice", page);
    let (identity, token) = bench.focus("q");
    let about = |mut request: Value| {
        request["identity"] = identity.clone();
        request["token"] = token.clone();
        bench.ask(request)["state"]["text"].clone()
    };
    about(json!({"op":"edit","submit":false,"edits":[{"op":"selection","anchor":1,"focus":1}]}));
    let paste = |text: &str| about(json!({"op":"paste","text":text,"plain":false}));
    assert_eq!(paste("b"), "abc");
    bench.settle();
    assert_eq!(bench.text("notice"), "Attachment");
    assert_eq!(bench.text("cell"), "abc");
    assert_eq!(
        paste("!"),
        "ab!c",
        "the field keeps the focus and its caret"
    );
}
