//! `keys` on an editor: the keys its map lists go to the page while the caret stays.
use super::*;
use crate::interaction::view::Key;

const PAGE: &str = "function render(){const q=useLocal(''),open=useLocal(true),log=useLocal('');const say=s=>()=>log.set(log.value+s+' ');const take=s=>e=>{e.preventDefault();say(s)()};return h('page',{},h('input',{'data-testid':'q',bind:q,'aria-label':'Search',onSubmit:say('submit'),keys:{ArrowDown:take('down'),Enter:take('enter'),PageDown:take('page')}}),h('input',{'data-testid':'plain',value:'','aria-label':'Plain'}),h('popover',{id:'list',mode:'auto',open:open.value,onOpenChange(next){open.set(next)},'data-testid':'list'},h('text',{},'List')),h('text',{'data-testid':'log'},log.value||'-'))}";

pub(super) struct Bench {
    pub(super) platform: Platform,
    pub(super) host: ViewHost<Fake>,
}

impl Bench {
    fn new(name: &'static str) -> Self {
        Self::with(name, PAGE)
    }

    pub(super) fn with(name: &'static str, page: &str) -> Self {
        let worker = ViewWorker::spawn(name).unwrap();
        let platform = Platform::new(&[&worker]);
        let host = platform.host(&worker, &source(page), false);
        host.set_visible(true);
        platform.settle(&[&host]);
        Self { platform, host }
    }

    pub(super) fn settle(&self) {
        self.platform.settle(&[&self.host]);
        self.host.request_frame();
        self.platform.settle(&[&self.host]);
        run_frames(&self.platform, &self.host, 2);
    }

    pub(super) fn ask(&self, request: serde_json::Value) -> serde_json::Value {
        let (tx, rx) = channel();
        self.host.input(request.to_string(), move |reply| {
            let _ = tx.send(reply);
        });
        self.platform.settle(&[&self.host]);
        serde_json::from_str(&rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap()).unwrap()
    }

    /// Focuses the editor `id` as a platform editor does; its identity and token.
    pub(super) fn focus(&self, id: &str) -> (serde_json::Value, serde_json::Value) {
        let snapshot: serde_json::Value =
            serde_json::from_str(self.host.snapshot().unwrap().json()).unwrap();
        let identity = snapshot["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|node| node["testId"] == id)
            .unwrap()["identity"]
            .clone();
        let token = self.ask(serde_json::json!({"op":"focus","identity":identity,"generation":snapshot["generation"]}))["token"].clone();
        self.settle();
        (identity, token)
    }

    pub(super) fn key(&self, key: Key) -> bool {
        let taken = self.host.editor_key(key);
        self.settle();
        taken
    }

    pub(super) fn text(&self, id: &str) -> String {
        self.host
            .automation_request(
                &serde_json::json!({"op": "query", "css": format!("[data-testid=\"{id}\"]")}),
            )
            .unwrap()["text"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    }

    fn list_open(&self) -> bool {
        self.host
            .automation_request(
                &serde_json::json!({"op": "query", "css": "[data-testid=\"list\"]", "all": true}),
            )
            .unwrap()["count"]
            == 1
    }
}

#[test]
fn a_focused_editor_gives_the_page_the_keys_its_map_lists_and_keeps_the_rest() {
    let bench = Bench::new("test-editor-keys");
    assert!(!bench.key(Key::Down), "no editor has focus");
    bench.focus("q");
    assert!(bench.key(Key::Down));
    assert!(bench.key(Key::PageDown));
    assert!(
        bench.key(Key::Activate),
        "a listed Enter is the page's, not a submit"
    );
    assert_eq!(bench.text("log"), "down page enter ");
    assert!(!bench.key(Key::Up), "not listed: the editor keeps it");
    assert!(!bench.key(Key::Left));
    assert_eq!(bench.text("log"), "down page enter ");
    // Escape is not in the map: it closes the topmost overlay, then is the editor's again.
    assert!(bench.list_open());
    assert!(bench.key(Key::Escape));
    assert!(!bench.list_open(), "the popover closed");
    assert!(!bench.key(Key::Escape), "nothing left to close");
}

#[test]
fn a_composing_input_method_keeps_every_key_and_an_editor_without_a_map_keeps_them_all() {
    let bench = Bench::new("test-editor-keys-ime");
    let (identity, token) = bench.focus("q");
    bench.ask(
        serde_json::json!({"op":"edit","identity":identity,"token":token,"submit":false,
        "edits":[{"op":"replace","text":"ni","cursor":1,"composing":true}]}),
    );
    bench.settle();
    assert!(
        !bench.key(Key::Down),
        "the candidate window owns the arrows"
    );
    assert!(!bench.key(Key::Activate));
    bench.ask(
        serde_json::json!({"op":"edit","identity":identity,"token":token,"submit":false,
        "edits":[{"op":"finishComposition"}]}),
    );
    bench.settle();
    assert!(
        bench.key(Key::Down),
        "composition over: the page takes it again"
    );
    assert_eq!(bench.text("log"), "down ");
    bench.focus("plain");
    assert!(!bench.key(Key::Down));
    assert!(!bench.key(Key::Activate));
}

#[test]
fn automation_presses_a_listed_key_on_an_editor_and_refuses_one_that_is_not() {
    let bench = Bench::new("test-editor-keys-automation");
    let press = |key: &str| {
        let answer = bench.host.automation_request(&serde_json::json!({"op":"act","css":"[data-testid=\"q\"]","action":{"kind":"press","key":key}}));
        bench.settle();
        answer
    };
    press("ArrowDown").unwrap();
    press("Enter").unwrap();
    assert_eq!(bench.text("log"), "down enter ");
    assert!(press("Escape").is_ok(), "Escape closes the open popover");
    assert!(!bench.list_open());
    let refused = press("ArrowLeft").unwrap_err();
    assert!(refused.starts_with("E_NOT_SUPPORTED"), "{refused}");
}

#[test]
fn a_listed_key_pressed_straight_after_typing_reaches_the_page() {
    let bench = Bench::new("test-editor-keys-after-typing");
    let (identity, token) = bench.focus("q");
    let edit = |text: &str| {
        serde_json::json!({"op":"edit","identity":identity,"token":token,"submit":false,
        "edits":[{"op":"replace","text":text,"cursor":1,"composing":false}]})
        .to_string()
    };
    // The key arrives with the edit, before any frame shows the typed text.
    bench.host.input(edit("b"), |_| {});
    let taken = bench.host.editor_key(Key::Activate);
    bench.settle();
    assert!(taken, "same tick: the page takes the listed key");
    assert_eq!(bench.text("log"), "enter ");
    // And after the edit's reply, still before a frame.
    bench.ask(serde_json::from_str(&edit("a")).unwrap());
    let taken = bench.host.editor_key(Key::Down);
    bench.settle();
    assert!(taken, "after the reply: the page takes the listed key");
    assert_eq!(bench.text("log"), "enter down ");
}

/// A typeahead as pages write it: a controlled value, a list that follows the text.
const TYPEAHEAD: &str = "function render(){const q=useLocal(''),open=useLocal(false),active=useLocal(0),log=useLocal('');const all=['Apple','Banana'];const matches=all.filter(n=>n.toLowerCase().startsWith(q.value.toLowerCase()));const shown=open.value&&matches.length>0;return h('page',{},h('view',{id:'field'},h('input',{'data-testid':'q',value:q.value,'aria-label':'Fruit',role:'combobox','aria-expanded':shown,'aria-activedescendant':shown?'opt-'+active.value:undefined,onChange(text){q.set(text);open.set(true);active.set(0)},onFocus(){open.set(true)},onBlur(){open.set(false)},keys:{ArrowDown(e){e.preventDefault();active.set(active.value+1)},Enter(e){e.preventDefault();log.set(log.value+'took '+matches[active.value]+' ');open.set(false)}}})),h('popover',{id:'list',mode:'manual',anchor:'field',open:shown,'data-testid':'list'},matches.map((n,i)=>h('button',{key:n,id:'opt-'+i,role:'option',onClick(){}},n))),h('text',{'data-testid':'log'},log.value||'-'))}";

#[test]
fn a_typeahead_takes_enter_once_the_typed_text_is_on_screen() {
    let bench = Bench::with("test-editor-keys-typeahead", TYPEAHEAD);
    let (identity, token) = bench.focus("q");
    for text in ["b", "a", "n"] {
        bench.ask(
            serde_json::json!({"op":"edit","identity":identity,"token":token,"submit":false,
            "edits":[{"op":"replace","text":text,"cursor":1,"composing":false}]}),
        );
        bench.settle();
    }
    assert!(bench.key(Key::Activate), "the page takes the listed Enter");
    assert_eq!(bench.text("log"), "took Banana ");
}

/// An editor listing the keys 9.1 adds, beside page key commands.
const COMMANDS: &str = "function render(){const log=useLocal(''),covered=useLocal(false);const say=s=>()=>log.set(log.value+s+' ');const take=s=>e=>{e.preventDefault();say(s)()};useKeyCommand('Mod+K',say('page-k'));useKeyCommand('Mod+B',say('page-b'));useKeyCommand('Mod+Shift+P',say('page-p'));return h('page',{},h('input',{'data-testid':'q',value:'','aria-label':'Tags',keys:{Backspace:take('back'),Tab:take('tab'),'Shift+Tab':take('backtab'),'Mod+B':take('bold'),'Mod+/':take('slash')}}),h('input',{'data-testid':'plain',value:'x','aria-label':'Plain'}),h('text',{'data-testid':'log'},log.value||'-'))}";

#[test]
fn platform_codes_carry_backspace_tab_and_mod_chords_to_an_editors_keys() {
    use crate::interaction::view::{MOD_BASE, MOD_SHIFT_BASE};
    let bench = Bench::with("test-editor-keys-chords", COMMANDS);
    bench.focus("q");
    // As adapters send them: a chord's letter in either case.
    for code in [
        12,
        0,
        13,
        MOD_BASE + i64::from(b'b'),
        MOD_BASE + i64::from(b'/'),
    ] {
        assert!(bench.key(Key::from_code(code).unwrap()), "code {code}");
    }
    assert_eq!(bench.text("log"), "back tab backtab bold slash ");
    assert_eq!(
        Key::from_code(MOD_SHIFT_BASE + i64::from(b'p')),
        Some(Key::ModShift('P'))
    );
}

#[test]
fn page_key_commands_run_unless_the_focused_editor_lists_the_chord() {
    let bench = Bench::with("test-key-commands", COMMANDS);
    let page_key = |key: Key, shift: bool| {
        let taken = bench.host.key(key, shift, false);
        bench.settle();
        taken
    };
    assert!(
        page_key(Key::Mod('K'), false),
        "no editor: the page command"
    );
    assert!(
        page_key(Key::Mod('P'), true),
        "Shift turns it into Mod+Shift+P"
    );
    assert!(!page_key(Key::Mod('J'), false), "nothing binds Mod+J");
    assert_eq!(bench.text("log"), "page-k page-p ");
    bench.focus("q");
    assert!(bench.key(Key::Mod('B')), "the editor lists Mod+B");
    assert!(bench.key(Key::Mod('K')), "it does not list Mod+K");
    assert_eq!(bench.text("log"), "page-k page-p bold page-k ");
    bench.focus("plain");
    assert!(
        bench.key(Key::Mod('B')),
        "an editor without keys leaves it to the page"
    );
    assert!(!bench.key(Key::Backspace), "Backspace stays the editor's");
    assert_eq!(bench.text("log"), "page-k page-p bold page-k page-b ");
}

#[test]
fn automation_presses_a_page_key_command() {
    let bench = Bench::with("test-key-commands-automation", COMMANDS);
    bench
        .host
        .automation_request(
            &serde_json::json!({"op":"act","css":"","action":{"kind":"press","key":"Mod+Shift+P"}}),
        )
        .unwrap();
    bench.settle();
    assert_eq!(bench.text("log"), "page-p ");
}

#[test]
fn backspace_reaches_the_page_only_at_the_start_and_a_held_chord_runs_once() {
    let bench = Bench::with(
        "test-editor-keys-backspace-start",
        "function render(){const q=useLocal(''),log=useLocal('');useKeyCommand('Mod+K',()=>log.set(log.value+'k '));return h('page',{},h('input',{'data-testid':'q',bind:q,'aria-label':'Tags',keys:{Backspace(e){e.preventDefault();log.set(log.value+'back ')}}}),h('text',{'data-testid':'log'},log.value||'-'))}",
    );
    let page_key = |repeat: bool| {
        let taken = bench.host.key(Key::Mod('K'), false, repeat);
        bench.settle();
        taken
    };
    assert!(page_key(false));
    assert!(page_key(true), "a repeat is taken");
    assert!(page_key(false), "a new press runs again");
    assert_eq!(bench.text("log"), "k k ");
    let (identity, token) = bench.focus("q");
    assert!(bench.key(Key::Backspace), "empty: the page's");
    bench.ask(
        serde_json::json!({"op":"edit","identity":identity,"token":token,"submit":false,
        "edits":[{"op":"replace","text":"ab","cursor":1,"composing":false}]}),
    );
    bench.settle();
    assert!(
        !bench.key(Key::Backspace),
        "after text the editor deletes a whole character itself"
    );
    assert_eq!(bench.text("log"), "k k back ");
}

/// An editor listing arrow and `Mod+Shift` chords, beside page commands for the same kinds.
const CHORDS: &str = "function render(){const log=useLocal('');const say=s=>()=>log.set(log.value+s+' ');const take=s=>e=>{e.preventDefault();say(s)()};useKeyCommand('Mod+Shift+ArrowDown',say('page-down'));useKeyCommand('Alt+ArrowUp',say('page-alt'));useKeyCommand('Mod+Shift+V',say('page-plain'));useKeyCommand('Mod+Shift+C',say('page-copy'));return h('page',{},h('textarea',{'data-testid':'q',value:'','aria-label':'Body',keys:{'Mod+Shift+ArrowUp':take('up'),'Alt+ArrowDown':take('alt-down'),'Mod+Shift+V':take('plain')}}),h('text',{'data-testid':'log'},log.value||'-'))}";

#[test]
fn arrow_and_mod_shift_chords_reach_an_editors_keys_then_the_page_commands() {
    use crate::interaction::view::MOD_SHIFT_BASE;
    assert_eq!(Key::from_code(17), Some(Key::ModShiftUp));
    assert_eq!(Key::from_code(20), Some(Key::AltDown));
    assert_eq!(
        Key::from_command_name("Mod+Shift+V"),
        Some(Key::ModShift('V'))
    );
    assert_eq!(Key::from_command_name("Alt+ArrowUp"), Some(Key::AltUp));
    for refused in ["Mod+V", "Mod+C", "Mod+Y", "Mod+ArrowUp", "Alt+ArrowLeft"] {
        assert_eq!(Key::from_command_name(refused), None, "{refused}");
    }
    let bench = Bench::with("test-editor-keys-arrow-chords", CHORDS);
    bench.focus("q");
    // As adapters send them.
    for code in [17, 20, MOD_SHIFT_BASE + i64::from(b'v')] {
        assert!(bench.key(Key::from_code(code).unwrap()), "code {code}");
    }
    assert_eq!(bench.text("log"), "up alt-down plain ");
    // Not listed: the page's command for the chord, then the editor's own.
    assert!(bench.key(Key::ModShiftDown));
    assert!(bench.key(Key::AltUp));
    assert!(bench.key(Key::ModShift('C')));
    assert!(
        !bench.key(Key::ModShift('X')),
        "Mod+Shift+X stays with editing"
    );
    assert_eq!(
        bench.text("log"),
        "up alt-down plain page-down page-alt page-copy "
    );
}

#[test]
fn a_listed_chord_the_handler_lets_pass_is_the_page_commands_before_the_carets() {
    let bench = Bench::with(
        "test-editor-keys-chord-passed",
        "function render(){const log=useLocal('');const say=s=>()=>log.set(log.value+s+' ');useKeyCommand('Mod+Shift+ArrowDown',say('page'));return h('page',{},h('textarea',{'data-testid':'q',value:'','aria-label':'Body',keys:{'Mod+Shift+ArrowDown':say('heard')}}),h('text',{'data-testid':'log'},log.value||'-'))}",
    );
    bench.focus("q");
    assert!(bench.key(Key::ModShiftDown));
    assert_eq!(bench.text("log"), "heard page ");
}

#[test]
fn arrow_chords_run_page_commands_without_an_editor_and_never_move_focus() {
    let bench = Bench::with("test-key-commands-arrow-chords", CHORDS);
    let page_key = |key: Key| {
        let taken = bench.host.key(key, false, false);
        bench.settle();
        taken
    };
    assert!(page_key(Key::ModShiftDown));
    assert!(page_key(Key::AltUp));
    assert!(page_key(Key::ModShift('V')));
    assert!(!page_key(Key::ModShiftUp), "only the editor binds it");
    assert_eq!(bench.text("log"), "page-down page-alt page-plain ");
}

#[test]
fn automation_presses_arrow_and_mod_shift_chords_into_an_editor_and_the_page() {
    let bench = Bench::with("test-key-commands-automation-chords", CHORDS);
    let press = |css: &str, key: &str| {
        bench
            .host
            .automation_request(
                &serde_json::json!({"op":"act","css":css,"action":{"kind":"press","key":key}}),
            )
            .unwrap();
        bench.settle();
    };
    press("[data-testid=\"q\"]", "Mod+Shift+ArrowUp");
    press("[data-testid=\"q\"]", "Mod+Shift+C");
    bench.focus("q");
    press("", "Alt+ArrowDown");
    press("", "Mod+Shift+ArrowDown");
    assert_eq!(bench.text("log"), "up page-copy alt-down page-down ");
}

/// A chat composer: Enter sends, Shift+Enter breaks the line after the page hears it, and its `keys` list a page chord.
const COMPOSER: &str = "function render(){const log=useLocal('');const say=s=>()=>log.set(log.value+s+' ');const take=s=>e=>{e.preventDefault();say(s)()};useKeyCommand('Mod+Enter',say('page-send'));useKeyCommand('Mod+Shift+Enter',say('page-all'));return h('page',{},h('textarea',{'data-testid':'q',value:'','aria-label':'Message',keys:{Enter:take('send'),'Shift+Enter':say('break'),'Mod+S':take('save')}}),h('text',{'data-testid':'log'},log.value||'-'))}";

#[test]
fn enter_chords_and_any_command_chord_reach_an_editors_keys_then_the_page() {
    assert_eq!(Key::from_editor_name("Shift+Enter"), Some(Key::ShiftEnter));
    assert_eq!(Key::from_editor_name("Mod+S"), Some(Key::Mod('S')));
    assert_eq!(
        Key::from_command_name("Mod+Shift+Enter"),
        Some(Key::ModShiftEnter)
    );
    assert_eq!(
        Key::from_command_name("Shift+Enter"),
        None,
        "an editing key only"
    );
    assert_eq!(
        Key::from_editor_name("Mod+C"),
        None,
        "copy stays with editing"
    );
    let bench = Bench::with("test-editor-keys-enter-chords", COMPOSER);
    bench.focus("q");
    // As adapters send them: Shift+Enter 21, Mod+Enter 22, Mod+Shift+Enter 23, Mod+S.
    for code in [
        21,
        7,
        crate::interaction::view::MOD_BASE + i64::from(b's'),
        22,
        23,
    ] {
        assert!(bench.key(Key::from_code(code).unwrap()), "code {code}");
    }
    assert_eq!(bench.text("log"), "break send save page-send page-all ");
}

#[test]
fn automation_presses_enter_chords_into_an_editor_and_the_page() {
    let bench = Bench::with("test-key-commands-automation-enter", COMPOSER);
    let press = |css: &str, key: &str| {
        bench
            .host
            .automation_request(
                &serde_json::json!({"op":"act","css":css,"action":{"kind":"press","key":key}}),
            )
            .unwrap();
        bench.settle();
    };
    press("[data-testid=\"q\"]", "Shift+Enter");
    press("[data-testid=\"q\"]", "Mod+Enter");
    bench.focus("q");
    press("", "Shift+Enter");
    press("", "Mod+Shift+Enter");
    assert_eq!(bench.text("log"), "break page-send break page-all ");
}

#[test]
fn an_editors_repeat_flag_runs_quick_presses_and_swallows_a_held_chord() {
    let bench = Bench::with("test-editor-keys-repeat-flag", CHORDS);
    bench.focus("q");
    for repeat in [false, false, true, true] {
        assert!(
            bench
                .host
                .editor_key_repeating(Key::ModShiftDown, Some(repeat))
        );
        bench.settle();
    }
    assert_eq!(
        bench.text("log"),
        "page-down page-down ",
        "two presses run twice even within 150 ms; the repeats run nothing"
    );
}

/// Two textareas and a field whose `keys` hear Backspace and Enter: `take` prevents them, the others do not.
const DEFAULTS: &str = "function render(){const a=useLocal(''),b=useLocal(''),c=useLocal(''),log=useLocal('');const say=s=>log.set(log.value+s+' ');const keys=take=>({Backspace(e){say('back@'+e.selection.start+'-'+e.selection.end);if(take)e.preventDefault()},Enter(e){say('enter');if(take)e.preventDefault()}});return h('page',{},h('textarea',{'data-testid':'take',bind:a,'aria-label':'Take',keys:keys(true)}),h('textarea',{'data-testid':'pass',bind:b,'aria-label':'Pass',keys:keys(false)}),h('input',{'data-testid':'line',bind:c,'aria-label':'Line',onSubmit(){say('submit')},keys:keys(false)}),h('text',{'data-testid':'log'},log.value||'-'),h('text',{'data-testid':'values'},JSON.stringify([a.value,b.value,c.value])))}";

#[test]
fn enter_edits_after_the_page_hears_it_and_backspace_before() {
    let bench = Bench::with("test-editor-keys-defaults", DEFAULTS);
    let press = |key: &str| {
        bench
            .host
            .automation_request(
                &serde_json::json!({"op":"act","css":"","action":{"kind":"press","key":key}}),
            )
            .unwrap();
        bench.settle();
    };
    for id in ["take", "pass", "line"] {
        let (identity, token) = bench.focus(id);
        bench.ask(
            serde_json::json!({"op":"edit","identity":identity,"token":token,"submit":false,
            "edits":[{"op":"replace","text":"ab","cursor":1,"composing":false}]}),
        );
        bench.settle();
        press("Backspace");
        press("Enter");
    }
    assert_eq!(
        bench.text("values"),
        r#"["a","a\n","a"]"#,
        "Backspace has text to delete; Enter prevented does nothing, else a line break or a submit"
    );
    assert_eq!(bench.text("log"), "enter enter enter submit ");
}

/// A page binding the plain arrows beside a slider and an editor, which use them.
const PLAIN_ARROWS: &str = "function render(){const log=useLocal('');const v=useLocal(5);useKeyCommand('ArrowLeft',()=>log.set(log.value+'prev '));useKeyCommand('ArrowRight',()=>log.set(log.value+'next '));return h('page',{},h('slider',{'data-testid':'s','aria-label':'Level',min:0,max:10,bind:v}),h('textarea',{'data-testid':'q',value:'','aria-label':'Body'}),h('text',{'data-testid':'log'},log.value||'-'))}";

#[test]
fn plain_arrows_run_page_commands_only_when_nothing_focused_uses_them() {
    assert_eq!(Key::from_command_name("ArrowLeft"), Some(Key::Left));
    let bench = Bench::with("test-key-commands-plain-arrows", PLAIN_ARROWS);
    let page_key = |key: Key| {
        let taken = bench.host.key(key, false, false);
        bench.settle();
        taken
    };
    assert!(page_key(Key::Right));
    assert!(page_key(Key::Left));
    assert_eq!(bench.text("log"), "next prev ");
    assert!(page_key(Key::Tab), "the slider is the first stop");
    assert!(page_key(Key::Right), "the slider steps");
    assert_eq!(bench.text("log"), "next prev ", "the slider took it");
    // In an editor the caret moves: neither its own path nor the page's runs the command.
    bench.focus("q");
    assert!(!bench.host.editor_key(Key::Right), "the editor keeps it");
    bench.settle();
    page_key(Key::Left);
    assert_eq!(
        bench.text("log"),
        "next prev ",
        "no command runs while it edits"
    );
}

#[test]
fn plain_arrows_stay_with_a_focused_composite() {
    let bench = Bench::with(
        "test-key-commands-plain-arrows-composite",
        "function render(){const log=useLocal('');useKeyCommand('ArrowRight',()=>log.set(log.value+'next '));return h('page',{},h('view',{role:'listbox','aria-label':'Items'},h('button',{role:'option','aria-selected':true,onClick(){}},'A'),h('button',{role:'option','aria-selected':false,onClick(){}},'B')),h('text',{'data-testid':'log'},log.value||'-'))}",
    );
    assert!(bench.host.key(Key::Tab, false, false));
    bench.settle();
    bench.host.key(Key::Right, false, false);
    bench.settle();
    assert_eq!(bench.text("log"), "-", "a list keeps its arrows");
}

#[test]
fn plain_arrows_reach_a_viewers_command_in_its_dialog_and_past_an_unzoomed_picture() {
    let bench = Bench::with(
        "test-key-commands-plain-arrows-dialog",
        "function render(){const log=useLocal('');const i=useLocal(0);useKeyCommand('ArrowRight',()=>log.set(log.value+'next '));return h('page',{},h('dialog',{open:true,onOpenChange(){},closedBy:'closerequest','aria-label':'Viewer'},h('view',{'aria-label':'Picture','data-testid':'pic',onPinch(){},style:{width:80,height:60}}),h('text',{'data-testid':'log'},log.value||'-')))}",
    );
    assert_eq!(bench.text("log"), "-");
    let taken = bench.host.key(Key::Right, false, false);
    bench.settle();
    assert!(taken);
    assert_eq!(bench.text("log"), "next ");
    // On a focused zoomable picture not zoomed in, the arrow has nothing to pan: still the page's.
    assert!(bench.host.key(Key::Tab, false, false));
    bench.settle();
    let focused = bench
        .host
        .automation_request(&serde_json::json!({"op": "query", "css": "[data-testid=\"pic\"]"}));
    assert_eq!(
        focused.unwrap()["focused"],
        true,
        "the picture is the keyboard stop"
    );
    assert!(bench.host.key(Key::Right, false, false));
    bench.settle();
    assert_eq!(bench.text("log"), "next next ");
}

/// A TV page: remote keys bound beside buttons the D-pad moves between and a search field.
const REMOTE: &str = "function render(){const log=useLocal('');const say=s=>()=>log.set(log.value+s+' ');useKeyCommand('ChannelUp',say('ch+'),{repeat:true});useKeyCommand('ColorF0Red',say('red'));useKeyCommand(['1','2'],d=>log.set(log.value+d+' '));useKeyCommand('ContextMenu',say('page-menu'));return h('page',{},h('view',{onContextMenu:say('row-menu')},h('button',{'data-testid':'a',onClick:say('a')},'A')),h('button',{'data-testid':'b',onClick:say('b')},'B'),h('input',{'data-testid':'q',value:'','aria-label':'Search'}),h('text',{'data-testid':'log'},log.value||'-'))}";

fn named(name: &str) -> Key {
    Key::from_command_name(name).unwrap()
}

#[test]
fn remote_keys_reach_the_page_while_the_d_pad_moves_focus() {
    let bench = Bench::with("test-key-commands-remote", REMOTE);
    let page_key = |key: Key, repeat: bool| {
        let taken = bench.host.key(key, false, repeat);
        bench.settle();
        taken
    };
    assert!(page_key(named("ChannelUp"), false));
    assert!(page_key(named("ColorF0Red"), false));
    assert!(
        page_key(Key::Char('2'), false),
        "a digit with nothing focused"
    );
    assert!(
        !page_key(named("ChannelDown"), false),
        "an unbound remote key falls through to the system"
    );
    assert_eq!(bench.text("log"), "ch+ red 2 ");
    // The D-pad still moves focus and presses: traversal comes before any binding.
    assert!(page_key(Key::Down, false));
    assert!(page_key(Key::Down, false));
    assert!(page_key(Key::Activate, false));
    assert_eq!(
        bench.text("log"),
        "ch+ red 2 b ",
        "focus moved to B and Enter pressed it"
    );
    assert!(
        page_key(named("ChannelUp"), true),
        "a repeating binding runs on repeat"
    );
    assert!(page_key(named("ColorF0Red"), true), "a held key is taken");
    assert_eq!(bench.text("log"), "ch+ red 2 b ch+ ", "red does not repeat");
}

#[test]
fn menu_goes_to_the_focused_context_menu_first_and_digits_stay_text_in_an_editor() {
    let bench = Bench::with("test-key-commands-remote-menu", REMOTE);
    let page_key = |key: Key| {
        let taken = bench.host.key(key, false, false);
        bench.settle();
        taken
    };
    assert!(
        page_key(Key::ContextMenu),
        "nothing focused: the page's Menu"
    );
    assert!(page_key(Key::Tab));
    assert!(
        page_key(Key::ContextMenu),
        "A sits in a row with onContextMenu"
    );
    assert!(page_key(Key::Tab));
    assert!(
        page_key(Key::ContextMenu),
        "B has none around it: the page's again"
    );
    assert_eq!(bench.text("log"), "page-menu row-menu page-menu ");
    bench.focus("q");
    assert!(!bench.key(Key::Char('1')), "a digit is the editor's text");
    assert!(
        !bench.host.key(Key::ContextMenu, false, false),
        "an editor keeps the Menu key"
    );
    assert!(
        bench.key(named("ChannelUp")),
        "a remote key is still the page's"
    );
    assert_eq!(bench.text("log"), "page-menu row-menu page-menu ch+ ");
}

#[test]
fn bare_keys_are_never_an_editors_keys() {
    for name in ["ChannelUp", "MediaPlayPause", "ContextMenu", "1"] {
        assert!(Key::from_command_name(name).is_some(), "{name}");
        assert_eq!(Key::from_editor_name(name), None, "{name}");
    }
    assert_eq!(Key::from_code(24), Some(named("ColorF0Red")));
    assert_eq!(Key::from_code(41), Some(named("MediaRecord")));
    assert_eq!(Key::from_code(42), Some(Key::Confirm));
    assert_eq!(Key::from_code(44), Some(Key::HeadsetHook));
    assert_eq!(Key::from_code(45), None);
}

#[test]
fn a_remotes_ok_held_opens_the_menu_around_the_focus_and_pressed_presses() {
    let bench = Bench::with("test-key-commands-remote-ok", REMOTE);
    let press = |key: Key, repeat: bool| {
        let taken = bench.host.key(key, false, repeat);
        bench.settle();
        taken
    };
    assert!(press(Key::Tab, false));
    assert!(press(Key::Confirm, false));
    assert_eq!(
        bench.text("log"),
        "-",
        "A has a menu around it: the press waits"
    );
    assert!(press(Key::ConfirmUp, false));
    assert_eq!(
        bench.text("log"),
        "a ",
        "released before a repeat, it presses"
    );
    assert!(press(Key::Confirm, false));
    assert!(press(Key::Confirm, true));
    assert!(press(Key::ConfirmUp, false));
    assert_eq!(
        bench.text("log"),
        "a row-menu ",
        "held, it opens the menu and does not press"
    );
    assert!(press(Key::Tab, false));
    assert!(press(Key::Confirm, false));
    assert_eq!(
        bench.text("log"),
        "a row-menu b ",
        "no menu around B: it presses at once"
    );
    assert!(!press(Key::ConfirmUp, false));
}

#[test]
fn a_digit_typed_with_shift_is_still_the_digit() {
    let bench = Bench::with("test-key-commands-shifted-digit", REMOTE);
    assert!(
        bench.host.key(Key::Char('2'), true, false),
        "AZERTY's top row"
    );
    bench.settle();
    assert_eq!(bench.text("log"), "2 ");
}

static ROUTED: std::sync::Mutex<Vec<(String, bool)>> = std::sync::Mutex::new(Vec::new());

#[test]
fn an_unbound_media_key_goes_to_the_hosts_router() {
    crate::renderer::video::set_media_key_router(|name, repeat| {
        ROUTED.lock().unwrap().push((name.to_owned(), repeat));
        name != "MediaRecord"
    });
    let bench = Bench::with("test-key-commands-media-router", REMOTE);
    assert!(bench.host.key(named("MediaPlayPause"), false, false));
    assert!(bench.host.key(named("MediaFastForward"), false, true));
    assert!(
        !bench.host.key(named("MediaRecord"), false, false),
        "what the router does not take falls through to the system"
    );
    assert!(
        !bench.host.key(named("ColorF1Green"), false, false),
        "a remote key has no router"
    );
    assert!(
        !bench.host.key(Key::HeadsetHook, false, false),
        "a headset's button unbound stays the system's"
    );
    assert_eq!(
        *ROUTED.lock().unwrap(),
        [
            ("MediaPlayPause".to_owned(), false),
            ("MediaFastForward".to_owned(), true),
            ("MediaRecord".to_owned(), false),
        ]
    );
}
