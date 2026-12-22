use crate::{client, project};
use anyhow::Result;
use chrono::{DateTime, Local, TimeZone};
use lingxia_control_commands::transport::Transport;
use serde_json::{Value, json};

/// `lxdev status --check` exits with the `unavailable` code when the session is not ready.
pub const NOT_READY_EXIT: i32 = 8;

/// `lxdev status [--json]`: every running session of this user, with its
/// state (starting, ready, stale), target, name, project, host build and log.
pub fn execute(json_output: bool) -> Result<()> {
    let sessions = project::list_all_sessions()?;
    let probes: Vec<project::SessionProbe> = sessions.iter().map(project::probe_session).collect();
    if json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&to_json(&sessions, &probes))?
        );
    } else {
        print!("{}", render(&sessions, &probes));
    }
    Ok(())
}

fn to_json(sessions: &[project::SessionInfo], probes: &[project::SessionProbe]) -> Value {
    let state_home = lingxia_control_protocol::dev_session::broker::state_home_display();
    let broker = lingxia_control_protocol::dev_session::broker::broker_endpoint_display();
    let sessions = Value::Array(
        sessions
            .iter()
            .zip(probes)
            .enumerate()
            .map(|(index, (s, probe))| {
                json!({
                    "ordinal": index + 1,
                    "session_id": s.session_id,
                    "name": s.name,
                    "pid": s.pid,
                    "target": s.target,
                    "context_root": s.project_root,
                    "content": s.content,
                    "started_at": s.started_at,
                    "ws_url": s.ws_url,
                    "log_file": s.log_file,
                    "output": s.output,
                    "state_home": state_home,
                    "broker": broker,
                    "cli_build": s.build,
                    "cli_current": cli_current(s),
                    "host_build": probe.runtime_build,
                    "presented": probe.presented,
                    "state": probe.state.as_str(),
                    "runtime_connected": probe.state == project::SessionState::Ready,
                    "stale": probe.state == project::SessionState::Stale,
                })
            })
            .collect(),
    );
    json!({ "sessions": sessions })
}

/// `lxdev status --check [SESSION]`: probe the session, its host and its lxapp runtime.
/// Prints the report either way; returns whether all of it is ready.
pub fn check(selector: &project::SessionSelector, json_output: bool) -> Result<bool> {
    let report = match project::resolve_session(selector) {
        Ok(info) => {
            let state = project::probe_session(&info).state;
            let (host, app) = if state == project::SessionState::Ready {
                let transport = client::DevSession::new(&info.ws_url);
                let ask = |method: &str| match transport.request(method, None) {
                    Ok(Some(value)) => Ok(value),
                    Ok(None) => Err("no answer".to_string()),
                    Err(err) => Err(format!("{err:#}")),
                };
                (
                    ask(lingxia_control_protocol::methods::app::DOCTOR),
                    ask(lingxia_control_protocol::methods::lxapp::DOCTOR),
                )
            } else {
                let skipped = || Err(format!("not probed: the session is {}", state.as_str()));
                (skipped(), skipped())
            };
            check_report(Ok((&info, state)), host, app)
        }
        Err(err) => check_report(
            Err(format!("{err:#}")),
            Err(String::new()),
            Err(String::new()),
        ),
    };
    if json_output {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        print!("{}", render_check(&report));
    }
    Ok(report["ready"] == true)
}

type Probe = std::result::Result<Value, String>;

fn check_report(
    session: std::result::Result<(&project::SessionInfo, project::SessionState), String>,
    host: Probe,
    app: Probe,
) -> Value {
    let item =
        |name: &str, ok: bool, detail: String| json!({ "name": name, "ok": ok, "detail": detail });
    let (summary, session_check) = match &session {
        Ok((info, state)) => (
            json!({
                "id": info.session_id,
                "name": info.name,
                "target": info.target,
                "projectRoot": info.project_root,
                "state": state.as_str(),
            }),
            item(
                "session",
                *state == project::SessionState::Ready,
                format!("{} {} {}", info.session_id, info.target, state.as_str()),
            ),
        ),
        Err(reason) => (Value::Null, item("session", false, reason.clone())),
    };
    let mut checks = vec![session_check];
    // With no session there is nothing to probe: one failing row, not three.
    if session.is_ok() {
        let probe = |name: &str, result: &Probe, detail: fn(&Value) -> String| match result {
            Ok(value) => item(name, true, detail(value)),
            Err(reason) => item(name, false, reason.clone()),
        };
        checks.push(probe("host", &host, |doctor| {
            doctor["platform"].as_str().unwrap_or("-").to_string()
        }));
        checks.push(probe("app", &app, |doctor| {
            let input = &doctor["capabilities"]["page_input"];
            let input = match (input["supported"].as_bool(), input["tier"].as_str()) {
                (Some(true), Some(tier)) => format!("yes ({tier})"),
                (Some(true), None) => "yes".to_string(),
                _ => "no".to_string(),
            };
            format!(
                "{} backend; page input {input}",
                doctor["backend"].as_str().unwrap_or("-")
            )
        }));
    }
    let ready = checks.iter().all(|check| check["ok"] == true);
    json!({
        "ready": ready,
        "session": summary,
        "checks": checks,
        "host": host.ok(),
        "app": app.ok(),
    })
}

fn render_check(report: &Value) -> String {
    let mut out = String::new();
    let mut first_failure = None;
    for check in report["checks"].as_array().into_iter().flatten() {
        let name = check["name"].as_str().unwrap_or("-");
        let ok = check["ok"] == true;
        let detail = check["detail"].as_str().unwrap_or("");
        if !ok && first_failure.is_none() {
            first_failure = Some(name);
        }
        out.push_str(&format!(
            "{name:<8} {:<4} {}\n",
            if ok { "ok" } else { "FAIL" },
            detail.lines().next().unwrap_or("")
        ));
    }
    match first_failure {
        None => out.push_str("ready\n"),
        Some(name) => out.push_str(&format!("not ready: {name}\n")),
    }
    out
}

/// The table, each session's log under its row.
fn render(sessions: &[project::SessionInfo], probes: &[project::SessionProbe]) -> String {
    if sessions.is_empty() {
        return "No running app session. Start one with `lingxia dev`.\n".to_string();
    }
    let rows: Vec<[String; 8]> = sessions
        .iter()
        .zip(probes)
        .enumerate()
        .map(|(index, (info, probe))| {
            [
                (index + 1).to_string(),
                info.session_id.clone(),
                info.name.clone().unwrap_or_else(|| "-".to_string()),
                info.target.clone(),
                probe.state.as_str().to_string(),
                host_label(probe),
                if info.started_at == 0 {
                    "-".to_string()
                } else {
                    format_started(info.started_at)
                },
                info.content
                    .as_ref()
                    .map(|content| content.display())
                    .unwrap_or(&info.project_root)
                    .to_string(),
            ]
        })
        .collect();
    let header = [
        "#", "ID", "NAME", "TARGET", "STATE", "HOST", "STARTED", "CONTENT",
    ];
    let mut widths = header.map(str::len);
    for row in &rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.chars().count());
        }
    }
    let line = |cells: [&str; 8]| {
        let mut line = String::new();
        for (index, cell) in cells.iter().enumerate() {
            if index + 1 == cells.len() {
                line.push_str(cell);
            } else {
                line.push_str(&format!("{cell:<width$}  ", width = widths[index]));
            }
        }
        format!("{}\n", line.trim_end())
    };
    let mut out = line(header);
    for ((row, info), probe) in rows.iter().zip(sessions).zip(probes) {
        out.push_str(&line(row.each_ref().map(String::as_str)));
        if !info.log_file.is_empty() {
            out.push_str(&format!("  log: {}\n", info.log_file));
        }
        if let Some(output) = &info.output {
            out.push_str(&format!("  build: {output} (not dist/)\n"));
        }
        if probe.presented == Some(false) {
            out.push_str(&format!(
                "  warning: {}\n",
                lingxia_control_protocol::dev_session::UNPRESENTED_NOTE
            ));
        }
        if !cli_current(info) {
            out.push_str(&format!(
                "  note: {} was rebuilt after this session started; restart it to pick up CLI changes\n",
                info.executable
            ));
        }
    }
    if let Some(state_home) = lingxia_control_protocol::dev_session::broker::state_home_display() {
        out.push_str(&format!("\nstate home: {state_home}\n"));
    }
    if let Some(broker) = lingxia_control_protocol::dev_session::broker::broker_endpoint_display() {
        out.push_str(&format!("broker:     {broker}\n"));
    }
    out.push_str(
        "\nSelect one with --session NAME|TARGET|TARGET@<dir>|#; name a session with \
         `lingxia dev --name NAME`.\n",
    );
    out
}

/// Whether the session's `lingxia dev` still runs the binary at its path: one rebuilt after the
/// session started serves the old CLI code until the session restarts.
fn cli_current(info: &project::SessionInfo) -> bool {
    let modified = std::fs::metadata(&info.executable)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok());
    match modified {
        Some(modified) if info.started_at > 0 => {
            modified.as_millis() <= u128::from(info.started_at)
        }
        _ => true,
    }
}

/// `0.19.0/p2 view 6/3f2a…`: the host runtime's LingXia version, dev protocol and View contract.
fn host_label(probe: &project::SessionProbe) -> String {
    match &probe.runtime_build {
        Some(build) => match &build.view {
            Some(view) => format!("{}/p{} view {view}", build.version, build.protocol),
            None => format!("{}/p{}", build.version, build.protocol),
        },
        None => "-".to_string(),
    }
}

fn format_started(started_at: u64) -> String {
    let secs = (started_at / 1000) as i64;
    let nsecs = ((started_at % 1000) * 1_000_000) as u32;
    match Local.timestamp_opt(secs, nsecs).single() {
        Some(dt) => {
            let dt: DateTime<Local> = dt;
            dt.format("%Y-%m-%d %H:%M:%S").to_string()
        }
        None => started_at.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(id: &str, name: Option<&str>) -> project::SessionInfo {
        serde_json::from_value(json!({
            "session_id": id,
            "project_root": "/work/app",
            "content": { "kind": "host", "path": "/work/app" },
            "target": "macos",
            "pid": 7,
            "started_at": 0,
            "ws_url": "ws://127.0.0.1:1",
            "log_file": format!("/work/app/.lingxia/logs/{id}.jsonl"),
            "output": format!("/work/app/.lingxia/dev/sessions/{id}"),
            "name": name,
        }))
        .unwrap()
    }

    fn probe(state: project::SessionState) -> project::SessionProbe {
        project::SessionProbe {
            state,
            runtime_build: None,
            presented: None,
        }
    }

    #[test]
    fn no_session_says_how_to_start_one() {
        assert_eq!(
            render(&[], &[]),
            "No running app session. Start one with `lingxia dev`.\n"
        );
        assert_eq!(to_json(&[], &[]), json!({ "sessions": [] }));
    }

    #[test]
    fn a_session_ready_without_its_home_on_screen_says_so() {
        let mut unpresented = probe(project::SessionState::Ready);
        unpresented.presented = Some(false);
        let table = render(&[session("aaa111", None)], &[unpresented]);
        assert!(
            table.contains(&format!(
                "  warning: {}",
                lingxia_control_protocol::dev_session::UNPRESENTED_NOTE
            )),
            "{table}"
        );
        let mut presented = probe(project::SessionState::Ready);
        presented.presented = Some(true);
        assert!(!render(&[session("aaa111", None)], &[presented]).contains("warning:"));
    }

    #[test]
    fn the_table_shows_state_target_name_project_and_log() {
        let sessions = [session("aaa111", Some("ci")), session("bbb222", None)];
        let probes = [
            probe(project::SessionState::Ready),
            probe(project::SessionState::Starting),
        ];
        let table = render(&sessions, &probes);
        let lines: Vec<&str> = table.lines().collect();
        assert!(
            lines[0].starts_with("#  ID      NAME  TARGET  STATE"),
            "{table}"
        );
        assert!(
            lines[1].starts_with("1  aaa111  ci    macos   ready"),
            "{table}"
        );
        assert!(lines[1].ends_with("/work/app"), "{table}");
        assert_eq!(lines[2], "  log: /work/app/.lingxia/logs/aaa111.jsonl");
        assert_eq!(
            lines[3],
            "  build: /work/app/.lingxia/dev/sessions/aaa111 (not dist/)"
        );
        assert!(
            lines[4].starts_with("2  bbb222  -     macos   starting"),
            "{table}"
        );
        assert_eq!(lines[5], "  log: /work/app/.lingxia/logs/bbb222.jsonl");
    }

    #[test]
    fn json_carries_what_scripts_need() {
        let value = to_json(
            &[session("aaa111", Some("ci"))],
            &[probe(project::SessionState::Ready)],
        );
        let entry = &value["sessions"][0];
        for key in [
            "ordinal",
            "session_id",
            "name",
            "pid",
            "target",
            "context_root",
            "content",
            "started_at",
            "ws_url",
            "log_file",
            "output",
            "cli_build",
            "host_build",
            "state",
        ] {
            assert!(entry.get(key).is_some(), "{key} missing: {entry}");
        }
        assert_eq!(entry["state"], "ready");
        assert_eq!(entry["name"], "ci");
    }

    #[test]
    fn a_session_whose_cli_was_rebuilt_since_says_to_restart_it() {
        let dir = tempfile::tempdir().unwrap();
        let binary = dir.path().join("lingxia");
        std::fs::write(&binary, "").unwrap();
        let built = std::fs::metadata(&binary)
            .unwrap()
            .modified()
            .unwrap()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        let mut old = session("aaa111", None);
        old.executable = binary.display().to_string();
        old.started_at = built - 60_000;
        let mut current = session("bbb222", None);
        current.executable = binary.display().to_string();
        current.started_at = built + 1_000;
        let probes = [
            probe(project::SessionState::Ready),
            probe(project::SessionState::Ready),
        ];
        let sessions = [old, current];
        let table = render(&sessions, &probes);
        let lines: Vec<&str> = table.lines().collect();
        assert_eq!(
            lines[4],
            format!(
                "  note: {} was rebuilt after this session started; restart it to pick up CLI changes",
                binary.display()
            ),
            "{table}"
        );
        assert!(lines[5].starts_with("2  bbb222"), "{table}");
        let value = to_json(&sessions, &probes);
        assert_eq!(value["sessions"][0]["cli_current"], false);
        assert_eq!(value["sessions"][1]["cli_current"], true);
    }

    #[test]
    fn the_host_build_names_its_view_wire() {
        use lingxia_control_protocol::dev_session::{PeerBuild, ViewWire};
        let mut ready = probe(project::SessionState::Ready);
        ready.runtime_build = Some(PeerBuild {
            version: "0.30.0".into(),
            protocol: 2,
            view: Some(ViewWire {
                view_abi: 1,
                contract: "a1b2".into(),
            }),
        });
        assert_eq!(host_label(&ready), "0.30.0/p2 view 1/a1b2");
        let value = to_json(&[session("aaa111", None)], std::slice::from_ref(&ready));
        assert_eq!(
            value["sessions"][0]["host_build"]["view"],
            json!({"viewAbi": 1, "contract": "a1b2"})
        );
    }

    #[test]
    fn a_ready_session_with_both_doctors_is_ready() {
        let info = session("aaa111", Some("ci"));
        let report = check_report(
            Ok((&info, project::SessionState::Ready)),
            Ok(json!({ "platform": "macos" })),
            Ok(json!({
                "backend": "runner",
                "capabilities": { "page_input": { "supported": true, "tier": "native" } },
            })),
        );
        assert_eq!(report["ready"], true);
        assert_eq!(report["session"]["id"], "aaa111");
        assert_eq!(report["host"]["platform"], "macos");
        assert_eq!(
            render_check(&report),
            "session  ok   aaa111 macos ready\n\
             host     ok   macos\n\
             app      ok   runner backend; page input yes (native)\n\
             ready\n"
        );
    }

    #[test]
    fn a_session_that_is_not_ready_or_absent_fails_the_check() {
        let info = session("aaa111", None);
        let skipped = || Err("not probed: the session is starting".to_string());
        let report = check_report(
            Ok((&info, project::SessionState::Starting)),
            skipped(),
            skipped(),
        );
        assert_eq!(report["ready"], false);
        assert!(render_check(&report).ends_with("not ready: session\n"));

        let info = session("aaa111", None);
        let report = check_report(
            Ok((&info, project::SessionState::Ready)),
            Ok(json!({ "platform": "ios" })),
            Err("timed out".to_string()),
        );
        assert_eq!(report["ready"], false);
        assert!(render_check(&report).ends_with("not ready: app\n"));

        let report = check_report(
            Err("No running app session for this project.".to_string()),
            Err(String::new()),
            Err(String::new()),
        );
        assert_eq!(report["ready"], false);
        assert_eq!(report["session"], Value::Null);
        assert_eq!(report["checks"].as_array().unwrap().len(), 1);
    }
}
