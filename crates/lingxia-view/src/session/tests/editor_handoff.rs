//! The platform still has the old editor until it takes the frame with the new focus.
use super::editor_keys::Bench;
use super::editor_refusal::typed;
use super::*;
use serde_json::{Value, json};

const PAGE: &str = r#"function render(){
    const first=useLocal(''), next=useLocal(''), log=useLocal(''), swapped=useLocal(false), editor=useEditor();
    const say=s=>log.set(log.value+s+'|');
    const old=h('textarea',{key:'old','data-testid':'old','aria-label':'Old',bind:first,
        onChange(t){say('old:'+t);if(t.startsWith('- ')){
            swapped.set(true);first.set('');next.set(t.slice(2));editor.focus();
        }}});
    const fresh=h('textarea',{key:'new','data-testid':'new','aria-label':'New',ref:editor,
        value:next.value,onChange(t,e){say((e.composing?'pre:':'new:')+t);next.set(t)}});
    return h('page',{},swapped.value?fresh:old,
        h('text',{'data-testid':'log'},log.value||'_'),h('text',{'data-testid':'saved'},'['+next.value+']'))
}"#;

struct Keyboard {
    bench: Bench,
    identity: Value,
    token: Value,
}

impl Keyboard {
    fn open(name: &'static str, page: &str) -> Self {
        let bench = Bench::with(name, page);
        let (identity, token) = bench.focus("old");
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

    fn send(&self, edits: Value) {
        self.bench
            .host
            .input(self.request(edits).to_string(), |_| {});
    }

    fn type_text(&self, text: &str) {
        self.send(json!([typed(text)]));
    }

    fn flush_on_switch(&self, text: &str) {
        let host = self.bench.host.clone();
        let request = self.request(json!([typed(text)])).to_string();
        self.bench.host.adapter().log.lock().unwrap().on_reconcile =
            Some(Box::new(move || host.input(request, |_| {})));
    }

    fn drawn(&self) -> String {
        let snapshot = self.bench.host.snapshot().unwrap();
        let node = snapshot
            .frame
            .nodes
            .iter()
            .find(|node| node.test_id == "new")
            .unwrap();
        node.input
            .as_ref()
            .unwrap()
            .edit
            .as_ref()
            .unwrap()
            .text
            .clone()
    }

    fn check(&self, value: &str, log: &str) {
        self.bench.settle();
        assert_eq!(self.bench.text("log"), log);
        assert_eq!(self.bench.text("saved"), format!("[{value}]"));
        assert_eq!(self.drawn(), value);
    }
}

#[test]
fn ordinary_typing_is_answered_without_a_platform_frame() {
    let k = Keyboard::open("test-typing-ordinary", PAGE);
    let (tx, rx) = channel();
    for letter in ["a", "b", "c"] {
        let tx = tx.clone();
        k.bench.host.input(
            k.request(json!([typed(letter)])).to_string(),
            move |reply| {
                tx.send(reply).unwrap();
            },
        );
    }
    k.bench.platform.settle(&[]);
    for expected in ["a", "ab", "abc"] {
        let reply: Value = serde_json::from_str(&rx.try_recv().unwrap().unwrap()).unwrap();
        assert_eq!(reply["token"], k.token);
        assert_eq!(reply["state"]["text"], expected);
    }
    assert!(k.bench.host.adapter().log.lock().unwrap().holds.is_empty());
    k.bench.settle();
    assert_eq!(k.bench.text("log"), "old:a|old:ab|old:abc|");
}

#[test]
fn edits_queued_behind_the_swap_frame_reach_the_new_caret_in_order() {
    let page = PAGE
        .replace("t.slice(2)", "'()'")
        .replace("editor.focus()", "editor.focus();editor.setSelection(1,1)")
        .replace("ref:editor", "ref:editor,maxLength:5");
    let k = Keyboard::open("test-typing-behind-frame", &page);
    k.type_text("-");
    k.type_text(" ");
    k.bench.host.request_frame();
    k.bench.platform.settle(&[]);
    for letter in ["a", "b", "c", "d"] {
        k.type_text(letter);
    }
    k.check("(abc)", "old:-|old:- |new:(a)|new:(ab)|new:(abc)|");
    assert!(k.bench.host.adapter().log.lock().unwrap().holds.is_empty());
    assert!(k.bench.ask(k.request(json!([typed("late")]))).is_null());
}

#[test]
fn a_burst_before_render_is_heard_even_when_the_old_draft_would_draw_it() {
    let page = PAGE
        .replace("value:next.value", "value:first.value||next.value")
        .replace("editor.focus();", "")
        .replace("ref:editor", "autoFocus:true");
    let k = Keyboard::open("test-typing-before-frame", &page);
    for letter in ["-", " ", "a", "b", "c"] {
        k.type_text(letter);
    }
    k.check("abc", "old:-|old:- |new:a|new:ab|new:abc|");
}

#[test]
fn typing_continues_from_what_the_old_handler_heard_before_a_slow_render() {
    let page = PAGE
        .replace("value:next.value", "bind:first")
        .replace("editor.focus();", "")
        .replace("ref:editor", "autoFocus:true");
    for report in [
        None,
        Some(json!([])),
        Some(json!([{"op":"selection","anchor":3,"focus":3}])),
        Some(json!([{"op":"finishComposition"}])),
    ] {
        let k = Keyboard::open("test-typing-slow", &page);
        k.bench.host.exhaust_typing_checks();
        for text in ["- ", "a", "b", "c"] {
            k.type_text(text);
        }
        if let Some(report) = report {
            k.send(report);
            k.bench.host.request_frame();
            k.bench.platform.settle(&[]);
            k.type_text("d");
        } else {
            k.flush_on_switch("d");
        }
        k.check("abcd", "old:- |old:a|old:ab|old:abc|new:abcd|");
        assert!(k.bench.ask(k.request(json!([typed("late")]))).is_null());
    }
}

#[test]
fn a_slow_secure_editor_keeps_its_last_batch_private() {
    let page = PAGE.replace(
        "'textarea',{key:'old'",
        "'input',{type:'password',key:'old'",
    );
    for secure in [false, true] {
        let page = if secure {
            page.replace(
                "'textarea',{key:'new'",
                "'input',{type:'password',key:'new'",
            )
        } else {
            page.clone()
        };
        let k = Keyboard::open("test-typing-slow-private", &page);
        k.bench.host.exhaust_typing_checks();
        k.type_text("- ");
        k.type_text("a");
        k.send(json!([]));
        k.flush_on_switch("secret");
        if secure {
            k.check("secret", "old:- |old:a|new:secret|");
        } else {
            k.check("", "old:- |old:a|");
        }
    }
}

#[test]
fn a_requested_caret_follows_the_letters_typed_before_it_lands() {
    let page = r#"function render(){
        const v=useLocal('hello'), editor=useEditor(), moved=useLocal(false);
        const field=(id,ref)=>h('textarea',{key:id,'data-testid':id,'aria-label':id,ref,bind:v,
            onChange(t){if(t==='# hello'){
                v.set('hello');MOVE editor.setSelection(0,0);
            }}});
        return h('page',{},moved.value?field('new',editor):field('old',REF),
            h('text',{'data-testid':'saved'},v.value))
    }"#;
    for (id, action, handle) in [
        ("old", "", "editor"),
        ("new", "moved.set(true);editor.focus();", "undefined"),
    ] {
        let page = page.replace("MOVE", action).replace("REF", handle);
        let mut k = Keyboard::open("test-typing-caret", &page);
        k.bench.host.exhaust_typing_checks();
        k.send(json!([{"op":"selection","anchor":0,"focus":0}]));
        k.type_text("# ");
        k.type_text("a");
        k.bench.settle();
        assert_eq!(k.bench.text("saved"), "ahello");
        (k.identity, k.token) = k.bench.focus(id);
        for letter in ["b", "c", "d"] {
            k.type_text(letter);
        }
        k.bench.settle();
        assert_eq!(k.bench.text("saved"), "abcdhello");
    }
}

#[test]
fn a_requested_range_stays_around_the_same_characters() {
    let page = r#"function render(){
        const v=useLocal('a😀b'), editor=useEditor();
        return h('page',{},h('textarea',{'data-testid':'old','aria-label':'Field',ref:editor,bind:v,
            onChange(t){if(t==='a#😀b'){v.set('a😀b');editor.setSelection(1,3)}}}))
    }"#;
    let k = Keyboard::open("test-typing-range-carry", page);
    k.bench.host.exhaust_typing_checks();
    k.send(json!([{"op":"selection","anchor":1,"focus":1}]));
    k.type_text("#");
    k.type_text("🌿");
    k.bench.settle();
    let reply = k.bench.ask(k.request(json!([typed("x")])));
    assert_eq!(reply["state"]["text"], "a🌿xb");
}

#[test]
fn a_return_on_its_way_to_the_old_editor_is_heard_by_the_new_one() {
    let page = PAGE
        .replace("bind:first", "bind:first,keys:{Enter(){say('wrong')}}")
        .replace(
            "ref:editor",
            "ref:editor,keys:{Enter(e){e.preventDefault();say(e.key+':'+next.value)}}",
        );
    for hardware in [false, true] {
        let k = Keyboard::open("test-typing-return", &page);
        k.type_text("- seed");
        if hardware {
            assert!(
                k.bench
                    .host
                    .editor_key(crate::interaction::view::Key::Activate)
            );
        } else {
            k.send(json!([{"op":"returnKey"}]));
        }
        k.check("seed", "old:- seed|Enter:seed|");
        let log = k.bench.host.adapter().log.lock().unwrap();
        assert!(matches!(
            log.holds.as_slice(),
            [(Hold::Begin, _), (Hold::End, _)]
        ));
    }
}

#[test]
fn a_return_batched_with_the_swap_takes_the_new_editors_action() {
    let page = PAGE.replace(
        "ref:editor",
        "ref:editor,enterKeyHint:'send',onSubmit(e){say('submit:'+e.value)},keys:{Enter(){say('key')}}",
    );
    let k = Keyboard::open("test-typing-return-submit", &page);
    k.send(json!([typed("- seed"), {"op":"returnKey"}]));
    k.check("seed", "old:- seed|key|submit:seed|");
}

#[test]
fn the_final_change_gives_return_to_the_editor_it_focuses() {
    let page = PAGE
        .replace(
            "onChange(t){say('old:'+t);if(",
            "onChange(t,e){say('old:'+e.composing);if(!e.composing && ",
        )
        .replace(
            "ref:editor",
            "ref:editor,keys:{Enter(e){say('key:'+next.value);e.preventDefault()}}",
        );
    for end in [json!([]), json!([{"op":"finishComposition"}])] {
        let k = Keyboard::open("test-typing-final-change", &page);
        k.send(json!([{"op":"replace","text":"- seed","cursor":1,"composing":true}]));
        k.bench.settle();
        let mut edits = end;
        edits
            .as_array_mut()
            .unwrap()
            .push(json!({"op":"returnKey"}));
        k.send(edits);
        k.check("seed", "old:true|old:false|key:seed|");
    }
}

#[test]
fn one_replacement_already_delivered_the_whole_text() {
    let k = Keyboard::open("test-typing-one", PAGE);
    k.type_text("- abc");
    k.check("abc", "old:- abc|");
}

#[test]
fn a_page_can_move_focus_without_removing_the_old_editor() {
    let page = PAGE
        .replace("swapped.value?fresh:old", "old,fresh")
        .replace("first.set('');", "");
    let k = Keyboard::open("test-typing-focus", &page);
    k.type_text("- ");
    k.type_text("x");
    k.check("x", "old:- |new:x|");
}

#[test]
fn typing_follows_each_focus_move_but_never_leaves_a_secure_chain() {
    for rendered in [false, true] {
        for (middle, last, reaches_last) in [
            ("", "", true),
            ("type:'password',", "", false),
            ("autoComplete:'current-password',", "", false),
            ("autoComplete:'new-password',", "type:'password',", true),
        ] {
            let page = r#"function render(){
                const b=useEditor(),c=useEditor(),log=useLocal('');
                const say=s=>log.set(log.value+s+'|');
                return h('page',{},
                    h('input',{'data-testid':'old','aria-label':'A',maxLength:1,onChange(t){say('a'+t);b.focus()}}),
                    h('input',{MIDDLE ref:b,'aria-label':'B',maxLength:1,onChange(t){say('b'+t);c.focus()}}),
                    h('input',{LAST ref:c,'aria-label':'C',onChange(t){say('c'+t)}}),
                    h('text',{'data-testid':'log'},log.value||'_'))
            }"#.replace("MIDDLE",middle).replace("LAST",last);
            let k = Keyboard::open("test-typing-chain", &page);
            for digit in ["1", "2", "3"] {
                k.type_text(digit);
                if rendered {
                    k.bench.host.request_frame();
                    k.bench.platform.settle(&[]);
                }
            }
            k.bench.settle();
            assert_eq!(
                k.bench.text("log"),
                if reaches_last { "a1|b2|c3|" } else { "a1|b2|" }
            );
        }
    }
}

#[test]
fn a_word_started_before_the_move_can_only_replace_its_suffix() {
    let page = PAGE
        .replace("t.startsWith('- ')", "t==='h'")
        .replace("t.slice(2)", "'!'");
    let k = Keyboard::open("test-typing-prefix", &page);
    for t in ["h", "he", "hel", "other", "hay", "ha", "h", "hi"] {
        k.send(json!([{"op":"replace","text":t,"cursor":1,"composing":true}]));
    }
    k.type_text("hit");
    k.type_text("x");
    k.check(
        "!itx",
        "old:h|new:!e|new:!el|new:!ay|new:!a|new:!|new:!i|new:!it|new:!itx|",
    );
}

fn back(before: u32) -> Value {
    json!({"op":"deleteSurrounding","before":before,"after":0,"codePoints":true})
}

#[test]
fn only_carried_text_can_be_backspaced() {
    let k = Keyboard::open("test-typing-delete", PAGE);
    k.type_text("- seed");
    k.bench.host.request_frame();
    k.send(json!([back(1)]));
    k.type_text("😀");
    k.send(json!([back(2)]));
    k.send(json!([back(1)]));
    k.type_text("x");
    let key = json!({"op":"move","unit":"character","toward":"back","act":"delete"});
    k.send(json!([key]));
    k.send(json!([key]));
    k.check("seed", "old:- seed|new:seed😀|new:seed|new:seedx|new:seed|");
}

#[test]
fn commands_and_corrections_are_local_to_the_departed_editor() {
    let k = Keyboard::open("test-typing-range", PAGE);
    k.type_text("- seed");
    k.bench.host.request_frame();
    k.type_text("a");
    k.send(json!([{"op":"undo"}]));
    k.send(json!([back(4), typed("wrong")]));
    k.send(json!([{"op":"selection","anchor":0,"focus":2}]));
    k.send(json!([{"op":"finishComposition"},typed("wrong")]));
    k.send(json!([{"op":"composition","start":1,"end":4},typed("wrong")]));
    k.send(json!([{"op":"selection","anchor":0,"focus":0}]));
    k.send(json!([{"op":"deleteSurrounding","before":0,"after":1,"codePoints":true}]));
    k.type_text("b");
    k.check("seedab", "old:- seed|new:seeda|new:seedab|");
}

#[test]
fn successive_preedits_replace_one_another_as_plain_text() {
    let k = Keyboard::open("test-typing-compose", PAGE);
    k.type_text("- ");
    k.bench.host.request_frame();
    for t in ["n", "ni"] {
        k.send(json!([{"op":"replace","text":t,"cursor":1,"composing":true}]));
    }
    k.type_text("你");
    k.check("你", "old:- |new:n|new:ni|new:你|");
}

#[test]
fn private_typing_never_enters_a_plain_editor() {
    let page = PAGE.replace(
        "'textarea',{key:'old'",
        "'input',{type:'password',key:'old'",
    );
    let k = Keyboard::open("test-typing-private", &page);
    k.type_text("- ");
    k.bench.host.request_frame();
    k.type_text("secret");
    k.check("", "old:- |");
}

#[test]
fn removal_without_focus_does_not_authorize_a_later_connection() {
    let k = Keyboard::open("test-typing-no-focus", &PAGE.replace("editor.focus();", ""));
    k.type_text("- ");
    k.bench.host.request_frame();
    k.type_text("x");
    k.bench.settle();
    k.bench.focus("new");
    k.type_text("y");
    k.check("", "old:- |");
}

#[test]
fn a_tap_or_tab_chooses_a_field_independently_of_typing() {
    let page = PAGE.replace("swapped.value?fresh:old", "old,fresh");
    for tab in [false, true] {
        let k = Keyboard::open("test-typing-user", &page);
        k.type_text("s");
        let host = &k.bench.host;
        let snapshot = host.snapshot().unwrap();
        let next = snapshot
            .frame
            .nodes
            .iter()
            .find(|node| node.test_id == "new")
            .unwrap();
        if tab {
            host.key(crate::interaction::view::Key::Tab, false, false);
        } else {
            let [x, y, w, h] = next.bounds;
            tap(
                host,
                (x + w * 0.5) * snapshot.scale,
                (y + h * 0.5) * snapshot.scale,
            );
        }
        // The fake input method grants the focus, before receiving the old mirror's final edit.
        host.input(
            json!({"op":"focus","identity":next.identity,"generation":snapshot.generation})
                .to_string(),
            |_| {},
        );
        k.type_text("x");
        k.check("", "old:s|");
    }
}

#[test]
fn a_later_replacement_cannot_pick_up_a_previous_change() {
    let page = PAGE.replace(
        "swapped.value?fresh:old",
        "swapped.value?fresh:old,h('button',{'data-testid':'go',onClick(){swapped.set(true);editor.focus()}},'Go')",
    );
    let k = Keyboard::open("test-typing-later", &page);
    k.type_text("s");
    k.bench.settle();
    k.bench
        .host
        .automation_request(
            &json!({"op":"act","css":"[data-testid=\"go\"]","action":{"kind":"click"}}),
        )
        .unwrap();
    k.bench.host.request_frame();
    k.type_text("x");
    k.check("", "old:s|");
}

#[test]
fn leaving_the_page_ends_the_handoff() {
    let k = Keyboard::open("test-typing-away", PAGE);
    k.type_text("- ");
    k.bench.host.request_frame();
    k.bench.host.set_visible(false);
    k.bench.host.set_visible(true);
    k.type_text("x");
    k.check("", "old:- |");
}

#[test]
fn a_new_page_cannot_inherit_a_handoff() {
    let k = Keyboard::open("test-typing-page", PAGE);
    k.type_text("- ");
    k.bench.host.request_frame();
    k.bench.platform.settle(&[]);
    let page = PAGE
        .replace("swapped.value?fresh:old", "fresh")
        .replace("ref:editor", "autoFocus:true");
    k.bench.host.load(source(&page));
    k.bench.settle();
    k.type_text("x");
    k.check("", "_");
}

#[test]
fn a_named_replacement_does_not_follow_the_focus() {
    for kind in ["fill", "type"] {
        let k = Keyboard::open("test-typing-named", PAGE);
        k.type_text("- ");
        let host = &k.bench.host;
        host.request_frame();
        let request =
            json!({"op":"act","css":"[data-testid=\"old\"]","action":{"kind":kind,"text":"wrong"}});
        let call = host.automation_request(&request).unwrap()["call"].clone();
        let replacement = sent_edits(host)[0].clone().unwrap();
        k.send(json!([{"op":"finishComposition"},{"op":"selectAll"},typed(&replacement)]));
        k.check("", "old:- |");
        let error = host
            .automation_request(&json!({"op":"result","call":call}))
            .unwrap_err();
        assert!(error.starts_with("E_EDIT_FAILED"), "{error}");
    }
}
