//! `lxdev host system`: book answers for the app's OS dialogs, and drive the
//! one on screen through the dev session's dialog operator.

use crate::app::AppContext;
use crate::output;
use anyhow::Result;
use clap::Subcommand;
use lingxia_control_protocol::methods::session;
use lingxia_control_protocol::system_dialog::{KINDS, OperatorDoctor, OperatorState};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

#[derive(Subcommand, Clone, Debug)]
pub enum SystemCommand {
    /// Book the answer the app's next dialog of KIND gets instead of showing; nothing appears
    /// on screen and the operator is not started. `pick.file`, `pick.media`, `pick.capture`:
    /// `--file` (repeatable), `--cancel` or `--deny`. `pick.file.readwrite`: one `--file`.
    /// `pick.saveFile`: one `--file`, the destination the app then writes (a file already there
    /// is replaced). `pick.code`: `--text`. `share`: none (completed), `--cancel` or `--deny`.
    /// `openFile`, `openExternal`: none (opened) or `--deny`. Refused while a test run holds
    /// the operator
    Answer {
        #[arg(value_parser = clap::builder::PossibleValuesParser::new(KINDS))]
        kind: String,
        /// A file the dialog returns; repeat for several
        #[arg(long = "file", value_name = "PATH")]
        files: Vec<String>,
        /// The user cancels the dialog
        #[arg(long, conflicts_with_all = ["files", "deny", "text"])]
        cancel: bool,
        /// The OS denies the permission the dialog needs
        #[arg(long, conflicts_with_all = ["files", "text"])]
        deny: bool,
        /// The text a scanned code reads as (`pick.code`)
        #[arg(long, allow_hyphen_values = true)]
        text: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Outline the app's OS dialog on screen with refs (phones on USB; on iOS its permission prompt)
    Snapshot {
        #[arg(long)]
        json: bool,
    },
    /// Click a node of the latest `snapshot`; a ref from an older one is refused
    Click {
        #[arg(long = "ref", value_name = "eN")]
        reference: String,
        #[arg(long)]
        json: bool,
    },
    /// Set a text field of the latest `snapshot` (Android only; HarmonyOS input would overwrite the clipboard)
    Fill {
        #[arg(long = "ref", value_name = "eN")]
        reference: String,
        #[arg(allow_hyphen_values = true)]
        text: String,
        #[arg(long)]
        json: bool,
    },
    /// Back out of the app's OS dialog on screen; says so when none is up. An iOS prompt has no
    /// way back: click one of its buttons
    Dismiss {
        #[arg(long)]
        json: bool,
    },
}

pub fn execute(context: &AppContext, command: SystemCommand) -> Result<()> {
    let request = |method: &str, params: Option<Value>| -> Result<Value> {
        Ok(context
            .transport
            .request(method, params)?
            .unwrap_or(Value::Null))
    };
    let drive = |method: &str, params: Option<Value>| {
        once_built(
            BUILD_POLL,
            || request(method, params.clone()),
            || request(session::operator::DOCTOR, None),
        )
    };
    match command {
        SystemCommand::Answer {
            kind,
            files,
            cancel,
            deny,
            text,
            json,
        } => {
            let answer = answer_body(&kind, files, cancel, deny, text)?;
            let data = request(
                session::system::ANSWER,
                Some(json!({ "kind": kind, "answer": answer })),
            )?;
            if json {
                return output::print_json(&data, false);
            }
            println!("booked: the next {kind} answers without showing");
            Ok(())
        }
        SystemCommand::Snapshot { json } => {
            let data = drive(session::operator::SNAPSHOT, None)?;
            if json {
                return output::print_json(&data, false);
            }
            print!("{}", snapshot_text(&data));
            Ok(())
        }
        SystemCommand::Click { reference, json } => {
            let data = drive(session::operator::CLICK, Some(json!({ "ref": reference })))?;
            if json {
                return output::print_json(&data, false);
            }
            match data.get("dialog").filter(|dialog| !dialog.is_null()) {
                Some(dialog) => println!("clicked; {}", dialog_line(dialog)),
                None => println!("clicked; the dialog is gone"),
            }
            Ok(())
        }
        SystemCommand::Fill {
            reference,
            text,
            json,
        } => {
            let data = drive(
                session::operator::FILL,
                Some(json!({ "ref": reference, "text": text })),
            )?;
            if json {
                return output::print_json(&data, false);
            }
            println!("filled {reference}");
            Ok(())
        }
        SystemCommand::Dismiss { json } => {
            let data = drive(session::operator::DISMISS, None)?;
            if json {
                return output::print_json(&data, false);
            }
            if data.get("dismissed").and_then(Value::as_bool) == Some(true) {
                println!("dismissed");
            } else {
                println!("no dialog of the app is on screen");
            }
            Ok(())
        }
    }
}

const BUILD_POLL: Duration = Duration::from_secs(1);
/// The dev session gives a build up before this.
const BUILD_WITHIN: Duration = Duration::from_secs(360);

/// `verb`, waiting out the operator's first build: a verb refused meanwhile did nothing.
fn once_built(
    poll: Duration,
    verb: impl Fn() -> Result<Value>,
    doctor: impl Fn() -> Result<Value>,
) -> Result<Value> {
    let refused = match verb() {
        Err(refused) => refused,
        done => return done,
    };
    let building = || {
        doctor()
            .ok()
            .and_then(|doctor| serde_json::from_value::<OperatorDoctor>(doctor).ok())
            .is_some_and(|doctor| doctor.state == OperatorState::Building)
    };
    if !building() {
        return Err(refused);
    }
    eprintln!("building the dialog operator (first use on this checkout)...");
    let deadline = Instant::now() + BUILD_WITHIN;
    while building() {
        if Instant::now() >= deadline {
            return Err(refused);
        }
        std::thread::sleep(poll);
    }
    verb()
}

/// The booked answer for `kind`, refusing a shape the app's dialog would not read.
fn answer_body(
    kind: &str,
    files: Vec<String>,
    cancel: bool,
    deny: bool,
    text: Option<String>,
) -> Result<Value> {
    let usage = |message: String| anyhow::anyhow!("(usage): {message}");
    let refuse = |what: &str| Err(usage(format!("{kind} takes no {what}")));
    let is_picker = matches!(kind, "pick.file" | "pick.media" | "pick.capture");
    let one_file = matches!(kind, "pick.file.readwrite" | "pick.saveFile");
    if !files.is_empty() && !is_picker && !one_file {
        return refuse("--file");
    }
    if one_file && files.len() > 1 {
        return Err(usage(format!(
            "{kind} takes one --file, not {}",
            files.len()
        )));
    }
    if text.is_some() && kind != "pick.code" {
        return refuse("--text");
    }
    if cancel && matches!(kind, "openFile" | "openExternal") {
        return refuse("--cancel; it has no prompt to cancel");
    }
    let given = !files.is_empty() || cancel || deny || text.is_some();
    if !given && !matches!(kind, "openFile" | "openExternal" | "share") {
        let need = match kind {
            "pick.code" => "--text, --cancel or --deny",
            _ if one_file => "one --file, --cancel or --deny",
            _ => "--file, --cancel or --deny",
        };
        return Err(usage(format!("{kind} needs {need}")));
    }
    let mut answer = json!({ "files": files, "cancel": cancel, "denied": deny });
    if let Some(text) = text {
        answer["text"] = json!(text);
    }
    Ok(answer)
}

fn dialog_line(dialog: &Value) -> String {
    let field = |name: &str| dialog.get(name).and_then(Value::as_str);
    let mut line = format!("dialog  {}", field("class").unwrap_or("-"));
    if let Some(kind) = field("kind") {
        line.push_str("  ");
        line.push_str(kind);
    }
    line.push_str("  ");
    line.push_str(field("package").unwrap_or("-"));
    if let Some(generation) = dialog.get("generation").and_then(Value::as_u64) {
        line.push_str(&format!("  (generation {generation})"));
    }
    line
}

/// The dialog line, then each node as `page snapshot` prints one.
pub(crate) fn snapshot_text(data: &Value) -> String {
    let mut out = String::new();
    if let Some(dialog) = data.get("dialog") {
        out.push_str(&dialog_line(dialog));
        out.push('\n');
    }
    fn walk(nodes: &[Value], depth: usize, out: &mut String) {
        for node in nodes {
            let field = |name: &str| node.get(name).and_then(Value::as_str);
            out.push_str(&"  ".repeat(depth));
            out.push_str("- ");
            out.push_str(field("role").unwrap_or("other"));
            let text = field("text").or(field("label"));
            if let Some(text) = text {
                out.push_str(&format!(" {text:?}"));
            }
            if let (Some(label), Some(_)) = (field("label"), field("text")) {
                out.push_str(&format!(" (label {label:?})"));
            }
            if let Some(reference) = field("ref") {
                out.push_str(&format!(" [ref={reference}]"));
            }
            if node.get("editable").and_then(Value::as_bool) == Some(true) {
                out.push_str(" [editable]");
            }
            if node.get("enabled").and_then(Value::as_bool) == Some(false) {
                out.push_str(" [disabled]");
            }
            out.push('\n');
            if let Some(children) = node.get("children").and_then(Value::as_array) {
                walk(children, depth + 1, out);
            }
        }
    }
    if let Some(nodes) = data.get("nodes").and_then(Value::as_array) {
        walk(nodes, 0, &mut out);
    }
    out
}

/// The doctor's `system` row.
pub(crate) fn doctor_row(doctor: &OperatorDoctor) -> String {
    let detail = doctor.detail.as_deref().unwrap_or("");
    let at = || {
        let mut parts = Vec::new();
        parts.extend(doctor.backend.clone());
        parts.extend(doctor.device.clone());
        parts.extend(doctor.api.map(|api| format!("API {api}")));
        parts.join(", ")
    };
    match doctor.state {
        OperatorState::Ready => match doctor
            .holder
            .as_deref()
            .and_then(|holder| holder.strip_prefix("run:"))
        {
            Some(run_id) => format!("held by run {run_id} ({})", at()),
            None => format!("ready ({})", at()),
        },
        OperatorState::Stopped => format!("stopped ({detail})"),
        OperatorState::Building => format!("building ({detail})"),
        OperatorState::Starting => "starting".to_string(),
        OperatorState::Unavailable => format!("unavailable: {detail}"),
        OperatorState::Busy => format!("busy: {detail}"),
        OperatorState::Failed => format!("failed: {detail}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn a_verb_waits_out_the_operators_build_and_no_other_refusal() {
        use std::cell::Cell;
        let run = |states: &'static [&'static str]| {
            let (verbs, asked) = (Cell::new(0), Cell::new(0));
            let result = once_built(
                Duration::ZERO,
                || {
                    verbs.set(verbs.get() + 1);
                    match verbs.get() {
                        1 => anyhow::bail!("(unavailable): not now"),
                        _ => Ok(json!("done")),
                    }
                },
                || {
                    let state = states[asked.get().min(states.len() - 1)];
                    asked.set(asked.get() + 1);
                    Ok(json!({ "platform": "ios", "state": state }))
                },
            );
            (result.ok(), verbs.get())
        };
        assert_eq!(
            run(&["building", "building", "stopped"]),
            (Some(json!("done")), 2)
        );
        assert_eq!(run(&["unavailable"]), (None, 1));
    }

    #[derive(Parser)]
    struct Cli {
        #[command(subcommand)]
        command: SystemCommand,
    }

    #[test]
    fn answer_takes_a_known_kind_and_a_shape_its_dialog_reads() {
        let cli = Cli::try_parse_from([
            "t",
            "answer",
            "pick.file",
            "--file",
            "/a.md",
            "--file",
            "/b.md",
        ])
        .unwrap();
        assert!(
            matches!(cli.command, SystemCommand::Answer { files, cancel: false, .. } if files == ["/a.md", "/b.md"])
        );
        assert!(
            Cli::try_parse_from(["t", "answer", "pick.file", "--cancel", "--file", "/a"]).is_err()
        );
        assert!(Cli::try_parse_from(["t", "answer", "pick.nothing", "--cancel"]).is_err());
        let cli = Cli::try_parse_from(["t", "fill", "--ref", "e2", "-draft.md"]).unwrap();
        assert!(
            matches!(cli.command, SystemCommand::Fill { reference, text, .. } if reference == "e2" && text == "-draft.md")
        );

        let files = |paths: &[&str]| paths.iter().map(|path| path.to_string()).collect();
        let refused = |kind: &str, files: Vec<String>, cancel, deny, text: Option<&str>| {
            let error =
                answer_body(kind, files, cancel, deny, text.map(str::to_string)).unwrap_err();
            assert!(error.to_string().starts_with("(usage): "), "{error}");
            error.to_string()
        };
        // A save destination is one path, written by the app.
        let save = answer_body("pick.saveFile", files(&["/out.md"]), false, false, None).unwrap();
        assert_eq!(save["files"], json!(["/out.md"]));
        assert!(
            refused("pick.saveFile", files(&["/a", "/b"]), false, false, None)
                .contains("one --file")
        );
        assert!(refused("pick.saveFile", vec![], false, false, None).contains("needs"));
        assert!(refused("openFile", vec![], true, false, None).contains("--cancel"));
        assert!(refused("openExternal", files(&["/a"]), false, false, None).contains("--file"));
        assert!(refused("pick.file", vec![], false, false, Some("x")).contains("--text"));
        assert!(refused("pick.code", vec![], false, false, None).contains("--text"));
        let code =
            answer_body("pick.code", vec![], false, false, Some("https://x".into())).unwrap();
        assert_eq!(code["text"], "https://x");
        // Kinds with nothing to pick succeed by default; share's cancel is "not completed".
        for kind in ["openFile", "openExternal", "share"] {
            assert_eq!(
                answer_body(kind, vec![], false, false, None).unwrap()["cancel"],
                false
            );
        }
        assert_eq!(
            answer_body("share", vec![], true, false, None).unwrap()["cancel"],
            true
        );
        assert_eq!(
            answer_body("pick.media", vec![], false, true, None).unwrap()["denied"],
            true
        );
    }

    #[test]
    fn a_snapshot_prints_its_dialog_and_an_indented_outline() {
        let data = json!({
            "dialog": { "class": "savePicker", "kind": "pick.saveFile", "package": "com.google.android.documentsui", "generation": 3, "snapshot": 1 },
            "nodes": [
                { "ref": "e1", "role": "list", "editable": false, "enabled": true, "bounds": [0, 0, 1, 1], "children": [
                    { "ref": "e2", "role": "textField", "text": "灵霞测试.md", "editable": true, "enabled": true, "bounds": [0, 0, 1, 1] },
                    { "ref": "e3", "role": "button", "text": "SAVE", "label": "Save", "editable": false, "enabled": false, "bounds": [0, 0, 1, 1] },
                ] },
            ],
        });
        assert_eq!(
            snapshot_text(&data),
            "dialog  savePicker  pick.saveFile  com.google.android.documentsui  (generation 3)\n\
             - list [ref=e1]\n  \
               - textField \"灵霞测试.md\" [ref=e2] [editable]\n  \
               - button \"SAVE\" (label \"Save\") [ref=e3] [disabled]\n"
        );
    }

    #[test]
    fn the_doctor_row_says_what_runs_and_who_holds_it() {
        let mut doctor = OperatorDoctor {
            platform: "android".into(),
            backend: Some("uiautomation".into()),
            state: OperatorState::Ready,
            holder: Some("lxdev".into()),
            detail: None,
            device: Some("914X1UMW2".into()),
            api: Some(31),
            language: None,
            build: None,
        };
        assert_eq!(
            doctor_row(&doctor),
            "ready (uiautomation, 914X1UMW2, API 31)"
        );
        doctor.holder = Some("run:r-1".into());
        assert_eq!(
            doctor_row(&doctor),
            "held by run r-1 (uiautomation, 914X1UMW2, API 31)"
        );
        doctor.state = OperatorState::Unavailable;
        doctor.detail = Some("the phone is reached over Wi-Fi only".into());
        assert_eq!(
            doctor_row(&doctor),
            "unavailable: the phone is reached over Wi-Fi only"
        );
    }
}
