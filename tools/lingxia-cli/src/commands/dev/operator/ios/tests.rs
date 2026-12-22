use super::prompt::tests::{reading, texts};
use super::*;
use std::sync::mpsc;

const CAMERA: &str = "Used to take photos.";
const TITLE: &str = "“Demo” Would Like to Access the Camera";

/// Answers each call in order and tells what it was asked.
struct Script(VecDeque<Value>, mpsc::Sender<(String, Value)>);

impl Reader for Script {
    fn call(&mut self, op: &str, args: Value, _: Duration) -> Result<Value, OperatorError> {
        self.1.send((op.to_string(), args)).unwrap();
        Ok(self.0.pop_front().expect("one call too many"))
    }
}

fn prompts(answers: &[Reading]) -> (Prompts<Script>, mpsc::Receiver<(String, Value)>) {
    let (asked, asks) = mpsc::channel();
    let answers = answers
        .iter()
        .map(|reading| serde_json::to_value(reading).unwrap())
        .collect();
    let prompts = Prompts {
        runner: Script(answers, asked),
        texts: Arc::new(texts(&[
            ("CFBundleName", "Demo"),
            ("NSCameraUsageDescription", CAMERA),
            ("NSMicrophoneUsageDescription", "Used to record."),
        ])),
        latest: None,
        seen: None,
        generation: 0,
        snapshots: 0,
    };
    (prompts, asks)
}

fn gone() -> Reading {
    Reading {
        foreground: true,
        alerts: 0,
        alert: None,
    }
}

fn call(prompts: &mut Prompts<Script>, op: &str, args: Value) -> Result<Value, OperatorError> {
    Connection::call(prompts, op, args, Duration::from_secs(1))
}

fn click(
    prompts: &mut Prompts<Script>,
    snapshot: &Value,
    node: &str,
) -> Result<Value, OperatorError> {
    let args = json!({ "dialog": snapshot["dialog"], "node": { "ref": node } });
    call(prompts, "node.click", args)
}

fn ops(asks: &mpsc::Receiver<(String, Value)>) -> Vec<String> {
    asks.try_iter().map(|(op, _)| op).collect()
}

#[test]
fn a_click_taps_the_named_button_once() {
    let up = reading(TITLE, CAMERA);
    let (mut prompts, asks) = prompts(&[up.clone(), gone()]);
    let snapshot = call(&mut prompts, "dialog.snapshot", json!({})).unwrap();
    assert_eq!(snapshot["dialog"]["class"], "permission");
    assert_eq!(snapshot["dialog"]["kind"], "camera");
    assert_eq!(snapshot["nodes"][3]["text"], "Allow");
    let after = click(&mut prompts, &snapshot, "b1").unwrap();
    assert_eq!(after["dialog"], Value::Null);
    assert_eq!(after["pressed"], "\"Allow\" on the camera prompt");
    let asked: Vec<_> = asks.try_iter().collect();
    assert_eq!(asked.len(), 2);
    assert_eq!(asked[1].0, "prompt.tap");
    assert_eq!(asked[1].1["button"], 1);
    assert_eq!(asked[1].1["alert"], json!(up.alert));
    // The refs went with the prompt.
    let stale = click(&mut prompts, &snapshot, "b1").unwrap_err();
    assert_eq!(stale.code, "stale");
    assert!(ops(&asks).is_empty());
}

#[test]
fn a_prompt_still_up_is_ambiguous_and_never_tapped_again() {
    let up = reading(TITLE, CAMERA);
    let (mut prompts, asks) = prompts(&[up.clone(), up]);
    let snapshot = call(&mut prompts, "dialog.snapshot", json!({})).unwrap();
    let error = click(&mut prompts, &snapshot, "b1").unwrap_err();
    assert_eq!(error.code, "ambiguous");
    assert_eq!(ops(&asks), ["prompt.read", "prompt.tap"]);
    assert_eq!(
        click(&mut prompts, &snapshot, "b1").unwrap_err().code,
        "stale"
    );
}

#[test]
fn the_next_prompt_is_reported_and_needs_its_own_snapshot() {
    let next = reading(
        "“Demo” Would Like to Access the Microphone",
        "Used to record.",
    );
    let (mut prompts, _asks) = prompts(&[reading(TITLE, CAMERA), next.clone(), next]);
    let snapshot = call(&mut prompts, "dialog.snapshot", json!({})).unwrap();
    let after = click(&mut prompts, &snapshot, "b1").unwrap();
    assert_eq!(after["dialog"]["kind"], "microphone");
    let error = click(&mut prompts, &after, "b1").unwrap_err();
    assert_eq!(error.code, "stale");
    let again = call(&mut prompts, "dialog.snapshot", json!({})).unwrap();
    assert_eq!(again["dialog"]["generation"], after["dialog"]["generation"]);
}

#[test]
fn a_notification_prompt_is_shown_and_never_tapped() {
    let up = reading("“Demo” Would Like to Send You Notifications", "Alerts.");
    let (mut prompts, asks) = prompts(&[up]);
    let snapshot = call(&mut prompts, "dialog.snapshot", json!({})).unwrap();
    assert_eq!(snapshot["nodes"][3]["text"], "Allow");
    let error = click(&mut prompts, &snapshot, "b1").unwrap_err();
    assert_eq!(error.code, code::DIALOG_NOT_OWNED);
    assert!(error.message.contains("notification"), "{error}");
    assert_eq!(ops(&asks), ["prompt.read"]);
}

#[test]
fn another_apps_prompt_is_not_shown_and_a_text_is_no_button() {
    let mut behind = reading(TITLE, CAMERA);
    behind.foreground = false;
    let (mut prompts, asks) = prompts(&[behind, reading(TITLE, CAMERA)]);
    let error = call(&mut prompts, "dialog.snapshot", json!({})).unwrap_err();
    assert_eq!(error.code, code::DIALOG_NOT_OWNED);
    let snapshot = call(&mut prompts, "dialog.snapshot", json!({})).unwrap();
    assert_eq!(
        click(&mut prompts, &snapshot, "t0").unwrap_err().code,
        "usage"
    );
    assert_eq!(
        click(&mut prompts, &snapshot, "b9").unwrap_err().code,
        "usage"
    );
    assert_eq!(ops(&asks), ["prompt.read", "prompt.read"]);
}

#[test]
fn dismiss_and_fill_are_refused_and_no_prompt_is_none() {
    let (mut prompts, _asks) = prompts(&[gone(), gone(), reading(TITLE, CAMERA)]);
    let nothing = call(&mut prompts, "dialog.snapshot", json!({})).unwrap_err();
    assert_eq!(nothing.code, "not_found");
    let none = call(&mut prompts, "dialog.back", json!({})).unwrap();
    assert_eq!(none, json!({ "gone": true, "acted": false }));
    for op in ["dialog.back", "node.setText"] {
        let error = call(&mut prompts, op, json!({})).unwrap_err();
        assert_eq!(error.code, "unsupported", "{op}");
    }
}

#[test]
fn two_keys_for_one_start_fail_it() {
    let key = StartKey::new([7; 32], 50000);
    let output = Output::default();
    let line = |byte: u8| {
        let digits = frame::hex(&[byte; 32]);
        format!("LINGXIA-DIALOG-OPERATOR {} {digits}\n", key.nonce)
    };
    output.line(&key, "Test Suite started");
    assert_eq!(output.peer(Duration::ZERO), Ok(None));
    output.line(&key, &line(1));
    output.line(&key, &line(1));
    assert_eq!(output.peer(Duration::ZERO), Ok(Some([1; 32])));
    output.line(&key, &line(2));
    assert!(output.peer(Duration::ZERO).is_err());
}

#[test]
fn a_failed_start_names_the_setting_to_change() {
    for (output, setting) in [
        (
            "Timed out while enabling automation mode.",
            "Enable UI Automation",
        ),
        (
            "its profile has not been explicitly trusted by the user",
            "VPN & Device Management",
        ),
        ("Developer Mode disabled", "Developer Mode"),
        ("The device is locked", "unlock"),
        ("error: something else", "something else"),
    ] {
        let message = start_failure(output);
        assert!(message.contains(setting), "{output}: {message}");
    }
}
