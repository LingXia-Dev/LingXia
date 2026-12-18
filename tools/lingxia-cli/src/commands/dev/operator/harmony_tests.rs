use super::*;
use crate::commands::dev::operator::DialogOperator;
use crate::commands::dev::operator::present::Presentations;
use lingxia_control_protocol::presentation::{
    ClaimParams, CompleteParams, DocumentCreateParams, DriveStatus, OperatorPresentation,
    PresentParams, WireOutcome, WireShown,
};
use std::collections::BTreeMap;
use std::sync::atomic::AtomicU64;

const BUNDLE: &str = "app.lingxia.lxapp.example";
const RT: u64 = 3;

fn layout(name: &str) -> Value {
    let text = match name {
        "save-open" => include_str!("../../../../tests/fixtures/harmony/save-open.json"),
        "open-picker" => include_str!("../../../../tests/fixtures/harmony/open-picker.json"),
        "open-myphone" => include_str!("../../../../tests/fixtures/harmony/open-myphone.json"),
        "open-download" => include_str!("../../../../tests/fixtures/harmony/open-download.json"),
        "after-pick" => include_str!("../../../../tests/fixtures/harmony/after-pick.json"),
        "app-only" => include_str!("../../../../tests/fixtures/harmony/app-only.json"),
        // A list that holds the fixture's row but not only Download's files.
        "open-mixed" => {
            let text = include_str!("../../../../tests/fixtures/harmony/open-download.json")
                .replacen(
                    "currentUser/Download/gate-hm.md",
                    "currentUser/Documents/gate-hm.md",
                    1,
                );
            return serde_json::from_str(&text).unwrap();
        }
        other => panic!("no layout {other}"),
    };
    serde_json::from_str(text).unwrap()
}

const ABILITIES: &str = include_str!("../../../../tests/fixtures/harmony/aa-e.txt");
const WINDOWS: &str = include_str!("../../../../tests/fixtures/harmony/wms.txt");
const PID: &str = "47093";

/// `aa dump -e` with the picker's record taken out.
fn abilities_without_picker() -> String {
    let start = ABILITIES
        .find("    uri [/com.huawei.hmos.filemanager/")
        .unwrap();
    let rest = &ABILITIES[start + 4..];
    let end = start + 4 + rest.find("    uri [").unwrap();
    format!("{}{}", &ABILITIES[..start], &ABILITIES[end..])
}

fn locked_windows() -> String {
    WINDOWS.replacen(
        "example0 ",
        "SCBScreenLock13      0         5794    18    2110 1    0    2000 0           [ 0    0    1084 2412 ]\nexample0 ",
        1,
    )
}

fn picker_of(name: &str) -> Result<Picker, OperatorError> {
    prove(
        BUNDLE,
        PID,
        &parse_windows(WINDOWS),
        &parse_extensions(ABILITIES),
        &layout(name),
    )
}

fn snapshot_of(name: &str) -> Value {
    let picker = picker_of(name).unwrap();
    let (nodes, _) = outline(&picker.root);
    json!({ "dialog": { "class": picker.class }, "nodes": nodes })
}

fn node_of<'a>(snapshot: &'a Value, reference: &str) -> &'a Value {
    super::super::present::find(&snapshot["nodes"], &|node| {
        node["ref"].as_str() == Some(reference)
    })
    .unwrap()
}

#[test]
fn the_save_picker_is_the_apps_and_its_controls_are_found_by_id() {
    let picker = picker_of("save-open").unwrap();
    assert_eq!(picker.class, "savePicker");
    assert_eq!(
        picker.instance,
        "/com.huawei.hmos.filemanager/phone/FilePickerUIExtAbility518"
    );
    assert_eq!(picker.window, 1150);
    assert!(picker.focused);

    let snapshot = snapshot_of("save-open");
    let field =
        super::super::present::find(&snapshot["nodes"], &|node| node["role"] == "textField")
            .unwrap();
    assert_eq!(field["text"], "spike-a.md");
    assert_eq!(field["editable"], true);
    let save = HarmonyPickers::default().save_button(&snapshot).unwrap();
    let save = node_of(&snapshot, &save);
    assert_eq!(save["role"], "button");
    assert_eq!(save["children"][0]["id"], "dialog_confirm");
}

#[test]
fn ownership_fails_closed_on_every_doubt() {
    let windows = parse_windows(WINDOWS);
    let abilities = parse_extensions(ABILITIES);
    let without = parse_extensions(&abilities_without_picker());
    let prove_with = |pid: &str, windows: &Windows, abilities: &[Extension], layout: &Value| {
        prove(BUNDLE, pid, windows, abilities, layout).unwrap_err()
    };

    // No picker anywhere: nothing is up.
    let error = prove_with(PID, &windows, &without, &layout("app-only"));
    assert_eq!(error.code, "not_found", "{error}");
    // The ability says a picker of the app is up, the layout shows none.
    let error = prove_with(PID, &windows, &abilities, &layout("app-only"));
    assert_eq!(error.code, code::DIALOG_NOT_OWNED, "{error}");
    // The layout shows one, the ability is gone.
    let error = prove_with(PID, &windows, &without, &layout("save-open"));
    assert_eq!(error.code, code::DIALOG_NOT_OWNED, "{error}");
    // The foreground picker was opened by another app.
    let foreign = parse_extensions(&ABILITIES.replace(
        "root host bundle name [app.lingxia.lxapp.example]",
        "root host bundle name [com.other.app]",
    ));
    let error = prove_with(PID, &windows, &foreign, &layout("save-open"));
    assert_eq!(error.code, code::DIALOG_NOT_OWNED, "{error}");
    // Part of the picker is drawn in another window.
    let moved: Value = serde_json::from_str(
        &serde_json::to_string(&layout("save-open"))
            .unwrap()
            .replacen(
                "\"text\":\"spike-a.md\"",
                "\"text\":\"spike-a.md\",\"hostWindowId\":\"24\"",
                1,
            ),
    )
    .unwrap();
    assert!(serde_json::to_string(&moved).unwrap().contains("\"24\""));
    let error = prove_with(PID, &windows, &abilities, &moved);
    assert_eq!(error.code, code::DIALOG_NOT_OWNED, "{error}");
    // Another process's window, or two processes.
    let error = prove_with("1", &windows, &abilities, &layout("save-open"));
    assert_eq!(error.code, "not_found", "{error}");
    let error = prove_with("47093 47094", &windows, &abilities, &layout("save-open"));
    assert_eq!(error.code, "not_found", "{error}");
    // A locked phone is never acted on.
    let error = prove_with(
        PID,
        &parse_windows(&locked_windows()),
        &abilities,
        &layout("save-open"),
    );
    assert_eq!(error.code, code::UNAVAILABLE, "{error}");
    // Focus elsewhere is reported, for acts to refuse.
    let unfocused = parse_windows(&WINDOWS.replace("Focus window: 1150", "Focus window: 18"));
    assert!(
        !prove(BUNDLE, PID, &unfocused, &abilities, &layout("save-open"))
            .unwrap()
            .focused
    );
}

#[test]
fn the_open_route_takes_each_step_by_id_and_only_the_fixture() {
    let pickers = HarmonyPickers::default();
    let _ = pickers.language.set("zh-Hans-CN".into());
    let route = |name: &str| pickers.open_route(name);
    let at =
        |screen: &str, step: usize, name: &str| (route(name)[step].locate)(&snapshot_of(screen));

    for screen in ["open-picker", "open-myphone", "open-download", "after-pick"] {
        assert_eq!(picker_of(screen).unwrap().class, "openPicker", "{screen}");
    }
    let my_phone = at("open-picker", 0, "x.md").ok().unwrap();
    assert_eq!(
        node_of(&snapshot_of("open-picker"), &my_phone)["id"],
        "myPhone"
    );
    let folder = at("open-myphone", 1, "x.md").ok().unwrap();
    assert_eq!(
        node_of(&snapshot_of("open-myphone"), &folder)["id"],
        "file_item_pickerfile://docs/storage/Users/currentUser/DownloadMyPhone"
    );
    // The row is found by its decoded id, so a name the picker percent-encodes matches too.
    for name in ["lxspike-fixture.md", "最终名称.md"] {
        let row = at("open-download", 2, name).ok().unwrap();
        let id = node_of(&snapshot_of("open-download"), &row)["id"]
            .as_str()
            .unwrap()
            .to_string();
        assert_eq!(
            super::super::android::percent_decode(&id),
            format!("file_item_pickerfile://docs/storage/Users/currentUser/Download/{name}MyPhone")
        );
    }
    // A fixture not listed yet is looked for again; a name's prefix is not it.
    let miss = at("open-download", 2, "lxspike-fixture").err().unwrap();
    assert!(miss.retry);
    // Done only once exactly the fixture is picked and the button is enabled.
    let done = at("after-pick", 3, "lxspike-fixture.md").ok().unwrap();
    let after = snapshot_of("after-pick");
    assert_eq!(node_of(&after, &done)["role"], "button");
    assert!(
        at("open-download", 3, "lxspike-fixture.md")
            .err()
            .unwrap()
            .retry
    );
    let other = at("after-pick", 3, "gate-hm.md").err().unwrap();
    assert!(
        !other.retry,
        "another row picked is refused, not waited out"
    );
    // No label for the phone's language: refused, never guessed.
    let unknown = HarmonyPickers::default();
    let _ = unknown.language.set("fr-FR".into());
    assert!(
        !(unknown.open_route("lxspike-fixture.md")[3].locate)(&after)
            .err()
            .unwrap()
            .retry
    );
}

#[test]
fn the_dumps_and_replies_parse_as_the_phone_writes_them() {
    assert_eq!(
        parse_language(
            r#"{"0#ohos.system.colorMode":"light","0#ohos.system.language":"zh-Hans-CN","x":1}"#
        ),
        Some("zh-Hans-CN".into())
    );
    assert_eq!(done_label("zh-Hans-CN"), Some("完成"));
    assert_eq!(done_label("en-Latn-US"), Some("Done"));
    assert_eq!(done_label("fr-FR"), None);
    assert!(input_ok("No Error\n"));
    assert!(!input_ok("ERROR: no such device\n"));
    assert_eq!(quote("a'b; rm -rf / $(x)"), r"'a'\''b; rm -rf / $(x)'");
    assert_eq!(
        parse_bounds("[919,174][1039,294]"),
        Some([919, 174, 120, 120])
    );
    assert_eq!(parse_bounds("[5,5][1,1]"), None);
    let windows = parse_windows(WINDOWS);
    assert_eq!(windows.focus, Some(1150));
    assert!(windows.shown.contains(&("example0".into(), 47093, 1150)));
    assert!(!windows.locked());
    assert!(parse_windows(&locked_windows()).locked());
    let rows = parse_listing(&format!(
        "1 {DOWNLOAD_DIR}/a b.md\n2 {DOWNLOAD_DIR}/sub/c.md\n3 /elsewhere/d.md\nx {DOWNLOAD_DIR}/e.md\n"
    ));
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].id, rows[0].name.as_str()), (1, "a b.md"));
}

// ------------------------------ a fake phone ------------------------------

#[derive(Default)]
struct Phone {
    /// The layout on screen; `None` is the app with no picker.
    screen: Mutex<Option<&'static str>>,
    unfocused: AtomicBool,
    files: Mutex<BTreeMap<String, (u64, Vec<u8>)>>,
    inode: AtomicU64,
    taps: Mutex<Vec<(i32, i32)>>,
    scripts: Mutex<Vec<String>>,
    /// The next send lands other bytes than it was given.
    corrupt: AtomicBool,
    /// From this many taps on, `aa dump -e` names another picker instance.
    other_instance_from: Mutex<Option<usize>>,
    /// The first check of this file after it exists is followed by a foreign replacement.
    replace_after_check: Mutex<Option<&'static str>>,
    /// A tap leaving this screen replaces this file with a foreign one.
    replace_on_tap: Mutex<Option<(&'static str, &'static str)>>,
    /// A name with this prefix found absent is made by another writer at once.
    appear_after_absent: Mutex<Option<&'static str>>,
}

fn contains(node: &Value, x: i32, y: i32) -> bool {
    parse_bounds(attr(node, "bounds"))
        .is_some_and(|[bx, by, w, h]| x >= bx && x < bx + w && y >= by && y < by + h)
}

/// The ids of every node under the point.
fn ids_at(node: &Value, x: i32, y: i32, out: &mut Vec<String>) {
    if contains(node, x, y) && !attr(node, "id").is_empty() {
        out.push(attr(node, "id").to_string());
    }
    for child in children(node) {
        ids_at(child, x, y, out);
    }
}

impl Phone {
    fn open(&self, screen: &'static str) {
        *self.screen.lock().unwrap() = Some(screen);
    }

    fn up(&self) -> bool {
        self.screen.lock().unwrap().is_some()
    }

    fn add(&self, name: &str, bytes: &[u8]) -> u64 {
        let mut files = self.files.lock().unwrap();
        let inode = files
            .get(name)
            .map(|(inode, _)| *inode)
            .unwrap_or_else(|| 1000 + self.inode.fetch_add(1, Ordering::SeqCst));
        files.insert(name.to_string(), (inode, bytes.to_vec()));
        inode
    }

    /// Another writer puts a new file under `name`.
    fn replace(&self, name: &str) {
        let mut files = self.files.lock().unwrap();
        let inode = 5000 + self.inode.fetch_add(1, Ordering::SeqCst);
        files.insert(name.to_string(), (inode, b"foreign".to_vec()));
    }

    fn probe(&self) -> String {
        let screen = *self.screen.lock().unwrap();
        let layout = layout(screen.unwrap_or("app-only"));
        let other = self
            .other_instance_from
            .lock()
            .unwrap()
            .is_some_and(|from| self.taps.lock().unwrap().len() >= from);
        let abilities = if screen.is_none() {
            abilities_without_picker()
        } else if other {
            ABILITIES.replace("FilePickerUIExtAbility518", "FilePickerUIExtAbility519")
        } else {
            ABILITIES.to_string()
        };
        let windows = if self.unfocused.load(Ordering::SeqCst) {
            WINDOWS.replace("Focus window: 1150", "Focus window: 18")
        } else {
            WINDOWS.to_string()
        };
        format!(
            "{LAYOUT_MARK}\n{layout}\n{PID_MARK}\n{PID}\n{WINDOWS_MARK}\n{windows}\n{ABILITIES_MARK}\n{abilities}\n"
        )
    }

    fn tap(&self, x: i32, y: i32) {
        self.taps.lock().unwrap().push((x, y));
        let mut screen = self.screen.lock().unwrap();
        let Some(now) = *screen else { return };
        let swap = *self.replace_on_tap.lock().unwrap();
        if let Some((from, file)) = swap
            && from == now
        {
            self.replace(file);
        }
        let mut ids = Vec::new();
        ids_at(&layout(now), x, y, &mut ids);
        let has = |wanted: &str| ids.iter().any(|id| id == wanted);
        *screen = match now {
            "save-open" if has("dialog_confirm") => {
                *screen = None;
                drop(screen);
                self.add("spike-a.md", b"saved");
                return;
            }
            "open-picker" if has("myPhone") => Some("open-myphone"),
            "open-myphone"
                if has("file_item_pickerfile://docs/storage/Users/currentUser/DownloadMyPhone") =>
            {
                Some("open-download")
            }
            "open-download"
                if has(
                    "file_item_pickerfile://docs/storage/Users/currentUser/Download/lxspike-fixture.mdMyPhone",
                ) =>
            {
                Some("after-pick")
            }
            // Done carries no id; it is the button at the sheet's foot.
            "after-pick" if (820..1036).contains(&x) && (2106..2190).contains(&y) => None,
            other => Some(other),
        };
    }

    fn quoted(script: &str) -> String {
        script.split('\'').nth(1).unwrap_or_default().to_string()
    }
}

struct FakeHdc(Arc<Phone>);

impl Hdc for FakeHdc {
    fn shell(&self, script: &str, _within: Duration) -> Result<String, OperatorError> {
        let phone = &self.0;
        phone.scripts.lock().unwrap().push(script.to_string());
        let body = script
            .strip_suffix(&format!("; echo {}", quote(DONE)))
            .unwrap();
        if body.contains("dumpLayout") {
            return Ok(phone.probe());
        }
        if let Some(at) = body.strip_prefix("uitest uiInput click ") {
            let mut numbers = at.split_whitespace().map(|n| n.parse::<i32>().unwrap());
            phone.tap(numbers.next().unwrap(), numbers.next().unwrap());
            return Ok("No Error\n".into());
        }
        if body == "uitest uiInput keyEvent Back" {
            *phone.screen.lock().unwrap() = None;
            return Ok("No Error\n".into());
        }
        if body.starts_with("hidumper") {
            return Ok(WINDOWS.into());
        }
        if body == "uitest --version" {
            return Ok("7.0.0.1\n".into());
        }
        if body == "aa dump -a -c" {
            return Ok(r#"configuration: {"0#ohos.system.language":"zh-Hans-CN"}"#.into());
        }
        let files = phone.files.lock().unwrap();
        if body.starts_with("for f in") {
            return Ok(files
                .iter()
                .map(|(name, (inode, _))| format!("{inode} {DOWNLOAD_DIR}/{name}\n"))
                .collect());
        }
        if body.starts_with("if [ -f") {
            let path = Phone::quoted(body);
            let name = path.strip_prefix(&format!("{DOWNLOAD_DIR}/")).unwrap();
            let answer = match files.get(name) {
                Some((inode, bytes)) => format!("{inode}\n{}  {path}\n", sha256_hex(bytes)),
                None => "absent\n".into(),
            };
            let exists = files.contains_key(name);
            drop(files);
            let mut appear = phone.appear_after_absent.lock().unwrap();
            if !exists && appear.is_some_and(|prefix| name.starts_with(prefix)) {
                *appear = None;
                drop(appear);
                phone.replace(name);
                return Ok(answer);
            }
            drop(appear);
            let mut armed = phone.replace_after_check.lock().unwrap();
            if exists && *armed == Some(name) {
                *armed = None;
                drop(armed);
                phone.replace(name);
            }
            return Ok(answer);
        }
        drop(files);
        if body.starts_with("if ! i=$(stat") {
            let path = body.split('\'').nth(3).unwrap();
            let name = path.strip_prefix(&format!("{DOWNLOAD_DIR}/")).unwrap();
            let id: u64 = body
                .split("= ")
                .nth(1)
                .and_then(|rest| rest.split_whitespace().next())
                .unwrap()
                .parse()
                .unwrap();
            let mut files = phone.files.lock().unwrap();
            return Ok(match files.get(name).map(|(inode, _)| *inode) {
                None => "absent\n".into(),
                Some(inode) if inode == id => {
                    files.remove(name);
                    "removed\n".into()
                }
                Some(_) => "kept\n".into(),
            });
        }
        panic!("unexpected script {body}");
    }

    fn send(&self, local: &Path, remote: &str, _within: Duration) -> Result<(), OperatorError> {
        let mut bytes = std::fs::read(local).unwrap();
        if self.0.corrupt.swap(false, Ordering::SeqCst) {
            bytes.push(b'!');
        }
        let name = remote.strip_prefix(&format!("{DOWNLOAD_DIR}/")).unwrap();
        self.0.add(name, &bytes);
        Ok(())
    }
}

fn session() -> (Arc<Presentations>, Arc<Phone>, Arc<DialogOperator>) {
    let phone = Arc::new(Phone::default());
    let backend = HarmonyBackend::fake(Arc::new(FakeHdc(Arc::clone(&phone))), BUNDLE);
    let operator = Arc::new(DialogOperator::new("harmony", Some(Arc::new(backend))));
    operator
        .ensure("run-1", RT, Duration::from_secs(5))
        .unwrap();
    (Presentations::new(Arc::clone(&operator)), phone, operator)
}

fn claim(p: &Presentations) -> String {
    p.claim(
        RT,
        ClaimParams {
            run_id: "run-1".into(),
            attempt: 1,
            runtime_epoch: 1,
        },
    )
    .unwrap()
    .token
}

fn present(
    p: &Presentations,
    token: &str,
    kind: &str,
    answer: WireShown,
    request_id: &str,
) -> Result<String, lingxia_control_protocol::presentation::WireError> {
    p.present(
        RT,
        PresentParams {
            token: token.into(),
            request_id: request_id.into(),
            appid: "app".into(),
            kind: kind.into(),
            answer,
            request: json!({ "suggestedName": "spike-a.md" }),
        },
    )
    .map(|armed| armed.request_id)
}

fn wait_closed(phone: &Phone) {
    let until = Instant::now() + Duration::from_secs(20);
    while phone.up() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!phone.up(), "the drive left the picker up");
}

fn complete(
    p: &Presentations,
    token: &str,
    request: &str,
    name: &str,
    grant: &str,
) -> lingxia_control_protocol::presentation::DriveReport {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        let report = p
            .complete(
                RT,
                CompleteParams {
                    token: token.into(),
                    request_id: request.into(),
                    outcome: WireOutcome::Ok {
                        name: name.into(),
                        grant: grant.into(),
                    },
                },
            )
            .unwrap()
            .drive;
        if report.status != DriveStatus::Failed
            || report
                .error
                .as_ref()
                .is_none_or(|error| error.code != "timeout")
            || Instant::now() >= until
        {
            return report;
        }
    }
}

fn typed(phone: &Phone) -> bool {
    phone
        .scripts
        .lock()
        .unwrap()
        .iter()
        .any(|script| script.contains("inputText") || script.contains("uiInput text"))
}

#[test]
fn a_shown_save_presses_the_confirm_icon_and_verifies_the_new_file() {
    let (p, phone, _) = session();
    phone.add("gate-hm.md", b"old");
    let token = claim(&p);
    let request = present(
        &p,
        &token,
        "pick.saveFile",
        WireShown::Save { name: None },
        "s1",
    )
    .unwrap();
    phone.open("save-open");
    wait_closed(&phone);
    assert_eq!(
        *phone.taps.lock().unwrap(),
        [(979, 234)],
        "the centre of the confirm button"
    );
    let drive = complete(
        &p,
        &token,
        &request,
        "spike-a.md",
        &format!("{DOWNLOAD_URI}/spike-a.md"),
    );
    assert_eq!(drive.status, DriveStatus::Performed, "{drive:?}");
    assert!(!typed(&phone));
    // The app's grant cannot unlink: settle removes the verified save, and nothing else.
    let settled = p
        .settle(
            RT,
            lingxia_control_protocol::presentation::TokenParams { token },
        )
        .unwrap();
    assert!(settled.failures.is_empty(), "{:?}", settled.failures);
    let left: Vec<String> = phone.files.lock().unwrap().keys().cloned().collect();
    assert_eq!(left, ["gate-hm.md"]);
}

#[test]
fn a_save_already_there_before_the_dialog_fails_verification() {
    let (p, phone, _) = session();
    phone.add("spike-a.md", b"older");
    let token = claim(&p);
    let request = present(
        &p,
        &token,
        "pick.saveFile",
        WireShown::Save { name: None },
        "s1",
    )
    .unwrap();
    phone.open("save-open");
    wait_closed(&phone);
    let drive = complete(
        &p,
        &token,
        &request,
        "spike-a.md",
        &format!("{DOWNLOAD_URI}/spike-a.md"),
    );
    assert_eq!(drive.status, DriveStatus::Failed);
    assert_eq!(drive.step, "verify");
    // Not provably this save's: left in place.
    p.settle(
        RT,
        lingxia_control_protocol::presentation::TokenParams { token },
    )
    .unwrap();
    assert!(phone.files.lock().unwrap().contains_key("spike-a.md"));
}

#[test]
fn a_named_save_is_driven_only_under_the_suggested_name_and_never_typed() {
    let (p, phone, _) = session();
    let token = claim(&p);
    let refused = present(
        &p,
        &token,
        "pick.saveFile",
        WireShown::Save {
            name: Some("other.md".into()),
        },
        "s1",
    )
    .unwrap_err();
    assert_eq!(refused.code, "unsupported", "{refused:?}");
    assert!(phone.taps.lock().unwrap().is_empty());

    let request = present(
        &p,
        &token,
        "pick.saveFile",
        WireShown::Save {
            name: Some("spike-a.md".into()),
        },
        "s2",
    )
    .unwrap();
    phone.open("save-open");
    wait_closed(&phone);
    let drive = complete(
        &p,
        &token,
        &request,
        "spike-a.md",
        &format!("{DOWNLOAD_URI}/spike-a.md"),
    );
    assert_eq!(drive.status, DriveStatus::Performed, "{drive:?}");
    assert!(!typed(&phone));
}

#[test]
fn a_shown_open_walks_to_the_fixture_and_confirms_with_done() {
    let (p, phone, _) = session();
    let token = claim(&p);
    let created = p
        .document_create(
            RT,
            DocumentCreateParams {
                token: token.clone(),
                name: "lxspike-fixture.md".into(),
                text: "fixture body\n".into(),
            },
        )
        .unwrap();
    assert_eq!(created.grant, format!("{DOWNLOAD_URI}/lxspike-fixture.md"));
    let request = present(
        &p,
        &token,
        "pick.file.readwrite",
        WireShown::Open {
            document: created.id.clone(),
        },
        "o1",
    )
    .unwrap();
    phone.open("open-picker");
    wait_closed(&phone);
    assert_eq!(
        phone.taps.lock().unwrap().len(),
        4,
        "My phone, Download, the row, Done"
    );
    let drive = complete(
        &p,
        &token,
        &request,
        "lxspike-fixture.md",
        &created.grant.replace('-', "%2D"),
    );
    assert_eq!(drive.status, DriveStatus::Performed, "{drive:?}");
}

#[test]
fn a_picker_reopened_in_the_download_folder_skips_the_navigation() {
    let (p, phone, _) = session();
    let token = claim(&p);
    let created = p
        .document_create(
            RT,
            DocumentCreateParams {
                token: token.clone(),
                name: "lxspike-fixture.md".into(),
                text: "fixture body\n".into(),
            },
        )
        .unwrap();
    let request = present(
        &p,
        &token,
        "pick.file.readwrite",
        WireShown::Open {
            document: created.id.clone(),
        },
        "o1",
    )
    .unwrap();
    phone.open("open-download");
    wait_closed(&phone);
    assert_eq!(phone.taps.lock().unwrap().len(), 2, "the row, Done");
    let drive = complete(
        &p,
        &token,
        &request,
        "lxspike-fixture.md",
        &created.grant.replace('-', "%2D"),
    );
    assert_eq!(drive.status, DriveStatus::Performed, "{drive:?}");
}

/// A shown open of `lxspike-fixture.md` presented to the picker on `screen`.
fn open_on(screen: &'static str) -> (Arc<Presentations>, Arc<Phone>, String, String, String) {
    let (p, phone, _) = session();
    let token = claim(&p);
    let created = p
        .document_create(
            RT,
            DocumentCreateParams {
                token: token.clone(),
                name: "lxspike-fixture.md".into(),
                text: "fixture body\n".into(),
            },
        )
        .unwrap();
    let request = present(
        &p,
        &token,
        "pick.file.readwrite",
        WireShown::Open {
            document: created.id.clone(),
        },
        "o1",
    )
    .unwrap();
    phone.open(screen);
    (p, phone, token, request, created.grant)
}

/// The drive's report once it stopped, its dialog left as it was.
fn stopped(p: &Presentations, token: &str) -> lingxia_control_protocol::presentation::DriveReport {
    let settled = p
        .settle(
            RT,
            lingxia_control_protocol::presentation::TokenParams {
                token: token.into(),
            },
        )
        .unwrap();
    settled.drives.into_iter().next().unwrap()
}

#[test]
fn a_picker_reopened_on_my_phone_skips_only_the_proven_step() {
    let (p, phone, token, request, grant) = open_on("open-myphone");
    wait_closed(&phone);
    assert_eq!(
        phone.taps.lock().unwrap().len(),
        3,
        "Download, the row, Done"
    );
    let drive = complete(&p, &token, &request, "lxspike-fixture.md", &grant);
    assert_eq!(drive.status, DriveStatus::Performed, "{drive:?}");
}

#[test]
fn a_fixture_row_on_a_list_not_provably_download_is_never_tapped() {
    let (p, phone, token, _, _) = open_on("open-mixed");
    std::thread::sleep(Duration::from_millis(1500));
    assert!(
        phone.taps.lock().unwrap().is_empty(),
        "the row is listed, but the list holds another folder's file"
    );
    assert_eq!(*phone.screen.lock().unwrap(), Some("open-mixed"));
    let drive = stopped(&p, &token);
    assert_ne!(drive.status, DriveStatus::Performed, "{drive:?}");
}

#[test]
fn another_picker_instance_mid_route_stops_the_drive() {
    let (p, phone, token, _, _) = open_on("open-picker");
    *phone.other_instance_from.lock().unwrap() = Some(1);
    let until = Instant::now() + Duration::from_secs(10);
    while phone.taps.lock().unwrap().is_empty() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    let drive = stopped(&p, &token);
    assert_eq!(drive.status, DriveStatus::Failed, "{drive:?}");
    assert!(
        drive
            .error
            .as_ref()
            .unwrap()
            .message
            .contains("another picker"),
        "{drive:?}"
    );
    assert_eq!(
        phone.taps.lock().unwrap().len(),
        1,
        "nothing is tapped on the new picker"
    );
}

#[test]
fn a_fixture_replaced_before_done_is_never_confirmed() {
    let (p, phone, token, _, _) = open_on("open-download");
    *phone.replace_on_tap.lock().unwrap() = Some(("open-download", "lxspike-fixture.md"));
    let until = Instant::now() + Duration::from_secs(10);
    while phone.taps.lock().unwrap().is_empty() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    let drive = stopped(&p, &token);
    assert_eq!(drive.status, DriveStatus::Failed, "{drive:?}");
    assert_eq!(drive.step, "choose");
    assert_eq!(phone.taps.lock().unwrap().len(), 1, "Done is never tapped");
    // The foreign file is left.
    assert_eq!(
        phone.files.lock().unwrap()["lxspike-fixture.md"].1,
        b"foreign"
    );
}

#[test]
fn a_grant_to_a_fixture_replaced_after_done_fails_verification() {
    let (p, phone, token, request, grant) = open_on("open-download");
    *phone.replace_on_tap.lock().unwrap() = Some(("after-pick", "lxspike-fixture.md"));
    wait_closed(&phone);
    let drive = complete(&p, &token, &request, "lxspike-fixture.md", &grant);
    assert_eq!(drive.status, DriveStatus::Failed, "{drive:?}");
    assert_eq!(drive.step, "verify");
    // The replacement is not the fixture: the session's cleanup leaves it.
    p.settle(
        RT,
        lingxia_control_protocol::presentation::TokenParams { token },
    )
    .unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(
        phone.files.lock().unwrap()["lxspike-fixture.md"].1,
        b"foreign"
    );
}

#[test]
fn a_save_replaced_after_the_picker_closed_is_neither_verified_nor_removed() {
    let (p, phone, _) = session();
    *phone.replace_after_check.lock().unwrap() = Some("spike-a.md");
    let token = claim(&p);
    let request = present(
        &p,
        &token,
        "pick.saveFile",
        WireShown::Save { name: None },
        "s1",
    )
    .unwrap();
    phone.open("save-open");
    wait_closed(&phone);
    let drive = complete(
        &p,
        &token,
        &request,
        "spike-a.md",
        &format!("{DOWNLOAD_URI}/spike-a.md"),
    );
    assert_eq!(drive.status, DriveStatus::Failed, "{drive:?}");
    assert_eq!(drive.step, "verify");
    p.settle(
        RT,
        lingxia_control_protocol::presentation::TokenParams { token },
    )
    .unwrap();
    assert_eq!(phone.files.lock().unwrap()["spike-a.md"].1, b"foreign");
}

#[test]
fn an_act_needs_the_same_picker_and_the_apps_window_in_front() {
    let phone = Arc::new(Phone::default());
    let mut uitest = Uitest {
        hdc: Arc::new(FakeHdc(Arc::clone(&phone))),
        bundle: BUNDLE.into(),
        layout: "/data/local/tmp/lingxia-op-test.json".into(),
        stopped: Arc::new(AtomicBool::new(false)),
        state: Bindings::default(),
    };
    let within = Duration::from_secs(10);
    assert_eq!(
        uitest
            .call(
                "dialog.snapshot",
                json!({ "expect": { "class": null } }),
                within
            )
            .unwrap_err()
            .code,
        "not_found"
    );
    phone.open("save-open");
    let snapshot = uitest
        .call(
            "dialog.snapshot",
            json!({ "expect": { "class": null } }),
            within,
        )
        .unwrap();
    let save = HarmonyPickers::default().save_button(&snapshot).unwrap();
    let click = json!({ "expect": { "class": "savePicker" }, "dialog": snapshot["dialog"], "node": { "ref": save } });

    phone.unfocused.store(true, Ordering::SeqCst);
    assert_eq!(
        uitest
            .call("node.click", click.clone(), within)
            .unwrap_err()
            .code,
        "failed"
    );
    phone.unfocused.store(false, Ordering::SeqCst);
    // Another picker screen came up meanwhile: the ref names nothing on it.
    phone.open("open-picker");
    assert_eq!(
        uitest
            .call("node.click", click.clone(), within)
            .unwrap_err()
            .code,
        "stale"
    );
    assert!(phone.taps.lock().unwrap().is_empty());

    // Typing would go through the user's clipboard.
    let fill = uitest
        .call("node.setText", json!({ "text": "x" }), within)
        .unwrap_err();
    assert_eq!(
        (fill.code.as_str(), fill.message.as_str()),
        ("unsupported", NO_TYPING)
    );
    assert!(!typed(&phone));

    // Back leaves the bound picker; a second Back finds none and does nothing.
    let back = uitest.call("dialog.back", json!({}), within).unwrap();
    assert_eq!(
        (back["gone"].as_bool(), back["acted"].as_bool()),
        (Some(true), Some(true))
    );
    let again = uitest
        .call(
            "dialog.back",
            json!({ "dialog": { "record": back["record"] } }),
            within,
        )
        .unwrap();
    assert_eq!(again["acted"], false);

    uitest.stopped.store(true, Ordering::SeqCst);
    assert_eq!(
        uitest
            .call("dialog.snapshot", json!({}), within)
            .unwrap_err()
            .code,
        frame::LOST
    );
}

#[test]
fn a_grant_placed_is_not_a_save_the_operator_may_remove_until_adopted() {
    let phone = Arc::new(Phone::default());
    let store = HarmonyDownloads::new(Arc::new(FakeHdc(Arc::clone(&phone))));
    phone.replace("theirs.md");
    let Placed::Row(id) = store.place(&format!("{DOWNLOAD_URI}/theirs.md")) else {
        panic!("a file in Download is a row");
    };
    // Placing a grant records nothing: the foreign file is out of `remove`'s reach.
    store.remove(id).unwrap();
    assert_eq!(phone.files.lock().unwrap()["theirs.md"].1, b"foreign");
    // The save the drive saw made is.
    store.adopt(id, "theirs.md");
    store.remove(id).unwrap();
    assert!(!phone.files.lock().unwrap().contains_key("theirs.md"));
}

#[test]
fn a_fixture_is_changed_and_removed_only_as_the_file_it_was_made() {
    let phone = Arc::new(Phone::default());
    let store = HarmonyDownloads::new(Arc::new(FakeHdc(Arc::clone(&phone))));
    let bytes = |name: &str| {
        phone
            .files
            .lock()
            .unwrap()
            .get(name)
            .map(|(_, b)| b.clone())
    };

    // The name on disk carries a token no other writer can know.
    let row = store.create("灵霞.md", "one").unwrap();
    let token = row
        .name
        .strip_prefix("灵霞-lxop-")
        .and_then(|rest| rest.strip_suffix(".md"))
        .unwrap();
    assert!(
        token.len() == 16 && token.chars().all(|c| c.is_ascii_hexdigit()),
        "{}",
        row.name
    );
    assert_ne!(store.create("灵霞.md", "x").unwrap().name, row.name);
    assert_eq!(store.named(&row.name).unwrap()[0].id, row.id);
    store.write(row.id, "two").unwrap();
    assert_eq!(bytes(&row.name).unwrap(), b"two");
    assert!(!store.baseline().unwrap().is_new(row.id));

    // Replaced by another file of the same name: neither written nor removed, and said so.
    phone.replace(&row.name);
    assert_eq!(store.write(row.id, "three").unwrap_err().code, "failed");
    assert_eq!(store.remove(row.id).unwrap_err().code, "failed");
    assert_eq!(bytes(&row.name).unwrap(), b"foreign");

    // A file made at the path between the check and the send is reported, never removed.
    *phone.appear_after_absent.lock().unwrap() = Some("raced-lxop-");
    let error = store.create("raced.md", "mine").unwrap_err();
    assert_eq!(error.code, "failed", "{error}");
    assert!(
        phone
            .files
            .lock()
            .unwrap()
            .keys()
            .any(|name| name.starts_with("raced-lxop-"))
    );
    // A send that did not land what was sent is left in place and reported.
    phone.corrupt.store(true, Ordering::SeqCst);
    assert_eq!(store.create("bent.md", "mine").unwrap_err().code, "failed");
    assert!(
        phone
            .files
            .lock()
            .unwrap()
            .keys()
            .any(|name| name.starts_with("bent-lxop-"))
    );

    let made = store.create("gone.md", "x").unwrap();
    store.remove(made.id).unwrap();
    assert!(bytes(&made.name).is_none());
    // Gone already is done.
    store.remove(made.id).unwrap();
    assert_eq!(
        store.place(&format!("{DOWNLOAD_URI}/sub/x.md")),
        Placed::Elsewhere
    );
    assert_eq!(store.place("file://media/Photo/1"), Placed::Elsewhere);
}
