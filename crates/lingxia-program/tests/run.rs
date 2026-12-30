#![cfg(any(
    target_os = "macos",
    all(target_os = "linux", not(target_env = "ohos"))
))]

use std::path::Path;
use std::time::Duration;

use lingxia::testing::{TestChannel, TestHost};
use serde_json::{Value, json};
use tokio::time::{sleep, timeout};

type Channel = TestChannel<Value, Value>;
const LINE: usize = 16 * 1024 * 1024;
const RUN: &str = "program.run";

fn host() -> TestHost {
    lingxia::test_host!(lingxia_program).named_for("app.lingxia.program")
}

fn shell(script: &str) -> Value {
    json!({"program":{"name":"tool"},"programPath":"/bin/sh","args":["-c",script],"cwd":"/"})
}

fn open(host: &TestHost, input: Value) -> Channel {
    host.channel(RUN, input).unwrap()
}

fn send(c: &Channel, data: Value) {
    c.send(data).unwrap()
}

async fn next(c: &mut Channel) -> Value {
    timeout(Duration::from_secs(15), c.recv())
        .await
        .unwrap()
        .expect("early close")
        .unwrap()
}

async fn started(c: &mut Channel) -> i32 {
    let message = next(c).await;
    assert_eq!(message["type"], "started");
    assert_eq!(message["path"], "/bin/sh");
    assert!(message["relay"].is_null());
    message["pid"].as_u64().unwrap() as i32
}

async fn exit(c: &mut Channel) -> Value {
    let msg = next(c).await;
    assert_eq!(msg["type"], "exit");
    assert!(c.recv().await.is_none());
    msg
}

async fn gone(pid: i32, orphan: bool) {
    timeout(Duration::from_secs(6), async {
        while unsafe { libc::kill(pid, 0) } == 0 {
            if orphan
                && cfg!(target_os = "linux")
                && std::fs::read_to_string(format!("/proc/{pid}/stat"))
                    .is_ok_and(|s| s.contains(") Z "))
            {
                break;
            }
            sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("process survived");
}

// All hosts in this binary share the eight slots. Serialize the scenarios.
static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
async fn bounded(future: impl Future<Output = ()>) {
    timeout(Duration::from_secs(180), async {
        let _guard = SERIAL.lock().await;
        timeout(Duration::from_secs(45), future).await.unwrap()
    })
    .await
    .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn host_access_and_discovery() {
    bounded(async {
        let other = lingxia::test_host!(lingxia_program);
        for route in ["program.directory", "program.detect"] {
            assert!(
                other
                    .call::<Value>(route, ())
                    .await
                    .unwrap_err()
                    .is("E_NOT_FOUND")
            );
        }
        assert!(
            other
                .channel::<Value, Value>(RUN, shell("exit"))
                .err()
                .unwrap()
                .is("E_NOT_FOUND")
        );
        let h = host();
        let path: String = h
            .call("program.directory", json!({"path":"/"}))
            .await
            .unwrap();
        assert_eq!(path, "/");
        let too_many: Vec<_> = (0..33)
            .map(|i| json!({"name":format!("tool{i}")}))
            .collect();
        for programs in [
            json!(too_many),
            json!(["tool"]),
            json!([{"name":"../tool"}]),
            json!([{"name":"tool"},{"name":"tool"}]),
        ] {
            assert!(
                h.call::<Value>("program.detect", json!({"programs":programs}))
                    .await
                    .unwrap_err()
                    .is("E_INVALID_ARG")
            );
        }
        let status: Value = h
            .call(
                "program.detect",
                json!({"refresh":true,"programs":[
                    {"name":"acme-uninstalled-tool","loginEnv":["HOME","ACME_UNSET_TEST_39262"]},
                    {"name":"sh","versionArgs":["-c","echo tool"],"dirs":["/bin"]}
                ]}),
            )
            .await
            .unwrap();
        for item in status.as_array().unwrap() {
            assert!(item.get("launcher").is_none());
            assert!(item.get("searched").is_none());
        }
        assert_eq!(status[0]["found"], false);
        assert_eq!(status[0]["name"], "acme-uninstalled-tool");
        let login = status[0].get("loginEnv").unwrap();
        assert!(login.is_null() || login == &json!(["HOME"]));
        assert_eq!(status[1]["name"], "sh");
        assert_eq!(status[1]["version"], "tool");
        let mut bad = shell("exit");
        bad["program"]["name"] = json!("..");
        let mut c = open(&h, bad);
        assert!(c.recv().await.unwrap().unwrap_err().is("E_INVALID_ARG"));
    })
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn opening_runs_and_echoes_early_writes_before_exit() {
    bounded(async {
        let h = host();
        let mut c = open(
            &h,
            shell(r#"read a; read b; printf '%s\r\n%s' "$a" "$b"; exit 7"#),
        );
        send(&c, json!({"type":"write","line":"a"}));
        send(&c, json!({"type":"write","id":2,"line":"b"}));
        started(&mut c).await;
        let mut lines = Vec::new();
        while lines.len() < 2 {
            let m = next(&mut c).await;
            assert_eq!(m["type"], "output");
            for e in m["events"].as_array().unwrap() {
                lines.push(e["line"].as_str().unwrap().to_owned())
            }
        }
        assert_eq!(lines, ["a", "b"]);
        assert_eq!(
            exit(&mut c).await,
            json!({"type":"exit","code":7,"signal":null})
        );
    })
    .await
}

const FLOOD: &str = "awk 'BEGIN { for(i=0;i<12000;i++) printf \"%01024d\\n\",i }'; touch done";

async fn fill_window(c: &mut Channel) -> (usize, u64) {
    let mut n = 0;
    let mut seq = 0;
    while n * (1024 + 64) < 4 * 1024 * 1024 {
        let m = next(c).await;
        assert_eq!(m["type"], "output");
        seq += 1;
        assert_eq!(m["seq"], seq);
        for e in m["events"].as_array().unwrap() {
            assert_eq!(e["line"], format!("{n:01024}"));
            n += 1;
        }
    }
    (n, seq)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_late_ack_unblocks_the_child_without_losing_lines() {
    bounded(async {
        let h = host();
        let root = tempfile::tempdir().unwrap();
        let mut input = shell(FLOOD);
        input["cwd"] = json!(root.path());
        let mut c = open(&h, input);
        started(&mut c).await;
        let (mut n, mut seq) = fill_window(&mut c).await;
        assert!(timeout(Duration::from_millis(300), c.recv()).await.is_err());
        assert!(!root.path().join("done").exists());
        while n < 12000 {
            send(&c, json!({"type":"ack","seq":seq}));
            let m = next(&mut c).await;
            seq += 1;
            assert_eq!(m["seq"], seq);
            for e in m["events"].as_array().unwrap() {
                assert_eq!(e["line"], format!("{n:01024}"));
                n += 1;
            }
        }
        assert_eq!(n, 12000);
        assert_eq!(exit(&mut c).await["code"], 0);
        assert!(root.path().join("done").exists());
    })
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn one_large_line_passes_and_exit_bypasses_the_window() {
    bounded(async {
        let h = host();
        let script = r#"
            for i in 2 1; do
                dd if=/dev/zero bs=1048576 count=16 2>/dev/null | tr '\000' x
                if [ $i = 2 ]; then printf x; fi
                echo
            done
            echo last
        "#;
        let mut c = open(&h, shell(script));
        started(&mut c).await;
        let dropped = next(&mut c).await;
        assert_eq!(
            dropped["events"][0],
            json!({"kind":"lineDropped","channel":null})
        );
        let m = next(&mut c).await;
        assert_eq!(m["events"][0]["line"].as_str().unwrap().len(), LINE);
        let mut events = Vec::new();
        while events.is_empty() {
            let m = next(&mut c).await;
            events.extend_from_slice(m["events"].as_array().unwrap());
        }
        assert_eq!(events, vec![json!({"kind":"line","line":"last"})]);
        assert_eq!(exit(&mut c).await["code"], 0);
    })
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn blocked_output_allows_stdin_and_kill_even_after_stdin_fills() {
    bounded(async {
        let h = host();
        let root = tempfile::tempdir().unwrap();
        let mut input = shell(&format!(
            "trap '' TERM; ({FLOOD}) & read line; echo \"$line\" > received; wait"
        ));
        input["cwd"] = json!(root.path());
        let mut c = open(&h, input);
        let pid = started(&mut c).await;
        let (_, seq) = fill_window(&mut c).await;
        send(&c, json!({"type":"write","id":0,"line":"received"}));
        let file = root.path().join("received");
        while std::fs::read_to_string(&file).unwrap_or_default() != "received\n" {
            sleep(Duration::from_millis(20)).await
        }
        for id in 1..=257 {
            let line = if id == 1 {
                "a".repeat(1024 * 1024)
            } else {
                String::new()
            };
            send(&c, json!({"type":"write","id":id,"line":line}));
        }
        let mut failed = std::collections::BTreeSet::new();
        let full = next(&mut c).await;
        assert_eq!(full["type"], "writeError");
        assert_eq!(full["message"], "write queue full");
        failed.insert(full["id"].as_f64().unwrap() as usize);
        send(&c, json!({"type":"ack","seq":seq}));
        loop {
            let m = next(&mut c).await;
            if m["type"] == "output" {
                break;
            }
            assert_eq!(m["type"], "writeError");
            assert!(failed.insert(m["id"].as_f64().unwrap() as usize));
        }
        send(&c, json!({"type":"kill","graceMs":60000}));
        send(&c, json!({"type":"kill","graceMs":0}));
        loop {
            let m = next(&mut c).await;
            match m["type"].as_str().unwrap() {
                "writeError" => {
                    assert!(failed.insert(m["id"].as_f64().unwrap() as usize));
                }
                "output" => {}
                "exit" => {
                    assert_eq!(m["signal"], "SIGKILL");
                    break;
                }
                _ => panic!("unexpected message"),
            }
        }
        assert_eq!(failed, (1..=257).collect());
        gone(pid, false).await;
    })
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn kill_cleans_the_group_even_if_only_the_descendant_ignores_term() {
    bounded(async {
        let h = host();
        let mut c = open(
            &h,
            shell("(trap '' TERM; echo ready; exec sleep 30) & echo $!; wait"),
        );
        let leader = started(&mut c).await;
        let mut child = None;
        let mut ready = false;
        while child.is_none() || !ready {
            let m = next(&mut c).await;
            for e in m["events"].as_array().unwrap() {
                match e["line"].as_str().unwrap() {
                    "ready" => ready = true,
                    text => child = Some(text.parse::<i32>().unwrap()),
                }
            }
        }
        send(&c, json!({"type":"kill","graceMs":100}));
        exit(&mut c).await;
        gone(leader, false).await;
        gone(child.unwrap(), true).await;
    })
    .await
}

async fn refusal(h: &TestHost, input: Value, code: &str) {
    let mut c = open(h, input);
    let m = next(&mut c).await;
    assert_eq!(m["type"], "startFailed");
    assert_eq!(m["code"], code);
    assert!(c.recv().await.is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn close_reaps_and_returns_the_slot_and_bad_messages_fail_after_cleanup() {
    bounded(async {
        let h = host();
        let mut live = Vec::new();
        for _ in 0..8 {
            let mut c = open(&h, shell("exec sleep 30"));
            let pid = started(&mut c).await;
            live.push((c, pid));
        }
        refusal(&h, shell("exit"), "TOO_MANY_PROCESSES").await;
        let (c, pid) = live.pop().unwrap();
        c.close();
        gone(pid, false).await;
        let (mut replacement, pid) = timeout(Duration::from_secs(3), async {
            loop {
                let mut c = open(&h, shell("exec sleep 30"));
                let message = next(&mut c).await;
                if message["type"] == "started" {
                    break (c, message["pid"].as_i64().unwrap() as i32);
                }
                assert_eq!(message["code"], "TOO_MANY_PROCESSES");
                sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        send(&replacement, json!({"type":"unknown"}));
        let err = replacement.recv().await.unwrap().unwrap_err();
        assert!(err.is("E_INVALID_ARG"));
        gone(pid, false).await;
        for (c, pid) in live {
            drop(c);
            gone(pid, false).await
        }
    })
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn files_are_private_to_the_run() {
    bounded(async {
        let h = host();
        let mut input = shell("echo \"$1\"; read done");
        input["args"]
            .as_array_mut()
            .unwrap()
            .extend([json!("tool"), json!("{files}/config")]);
        input["files"] = json!([{"name":"config","text":"hello"}]);
        let mut c = open(&h, input);
        started(&mut c).await;
        let m = next(&mut c).await;
        let path = Path::new(m["events"][0]["line"].as_str().unwrap());
        assert_eq!(std::fs::read_to_string(path).unwrap(), "hello");
        send(&c, json!({"type":"write","id":1,"line":"done"}));
        exit(&mut c).await;
        assert!(!path.exists());
    })
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stderr_never_waits_for_ack_and_retains_the_tail() {
    bounded(async {
        let h = host();
        let script = r#"
            dd if=/dev/zero bs=1048576 count=5 2>/dev/null | tr '\000' x
            echo
            read go
            awk 'BEGIN {for(i=0;i<30000;i++) print i; print "tail"}' >&2
        "#;
        let mut c = open(&h, shell(script));
        started(&mut c).await;
        let m = next(&mut c).await;
        assert_eq!(
            m["events"][0]["line"].as_str().unwrap().len(),
            5 * 1024 * 1024
        );
        send(&c, json!({"type":"write","id":1,"line":"go"}));
        let mut events = Vec::new();
        loop {
            let m = next(&mut c).await;
            if m["type"] == "exit" {
                break;
            }
            events.extend_from_slice(m["events"].as_array().unwrap());
        }
        assert_eq!(events[0]["kind"], "stderrDropped");
        assert!(events[0]["lines"].as_u64().unwrap() > 0);
        assert_eq!(events.last().unwrap()["text"], "tail");
    })
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn refusals_and_write_errors_are_typed() {
    bounded(async {
        let h = host();
        for (key, value, code) in [
            (
                "programPath",
                json!("/missing/acme/tool"),
                "PROGRAM_NOT_FOUND",
            ),
            ("cwd", json!("relative"), "CWD_INVALID"),
            ("env", json!({"bad=name":"x"}), "INVALID_INPUT"),
            ("files", json!([{"name":"../x","text":""}]), "INVALID_INPUT"),
            ("relay", json!(true), "RELAY_UNAVAILABLE"),
        ] {
            let mut input = shell("exit");
            input[key] = value;
            refusal(&h, input, code).await;
        }
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let bad = dir.path().join("bad");
        std::fs::write(&bad, "#!/missing/acme/interpreter\n").unwrap();
        std::fs::set_permissions(&bad, std::fs::Permissions::from_mode(0o700)).unwrap();
        let mut input = shell("exit");
        input["programPath"] = json!(bad);
        refusal(&h, input, "SPAWN_FAILED").await;
        let mut c = open(&h, shell("exec 0<&-; echo ready; exec sleep 30"));
        started(&mut c).await;
        assert_eq!(next(&mut c).await["events"][0]["line"], "ready");
        for data in [
            json!({"type":"write","id":1,"line":"a\nb"}),
            json!({"type":"write","id":2,"line":"x".repeat(LINE+1)}),
            json!({"type":"writeRelay","id":3,"channel":"missing","line":"x"}),
            json!({"type":"write","id":4,"line":"x"}),
            json!({"type":"write","line":"x"}),
            json!({"type":"writeRelay","channel":"missing","line":"x"}),
        ] {
            send(&c, data.clone());
            let err = next(&mut c).await;
            assert_eq!(err["type"], "writeError");
            match data.get("id") {
                Some(id) => assert_eq!(err["id"].as_f64(), id.as_f64()),
                None => assert_eq!(err.get("id"), Some(&Value::Null)),
            }
        }
        send(&c, json!({"type":"kill"}));
        exit(&mut c).await;
    })
    .await
}

/// A first start waits for the login shell. This one waits on `release`, so the test runs again in a
/// process of its own, with that shell in its environment.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancel_a_start_waiting_on_discovery() {
    const ROOT: &str = "LINGXIA_PROGRAM_TEST_ROOT";
    let Some(root) = std::env::var_os(ROOT) else {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let login = root.path().join("login");
        let wait = format!(
            "#!/bin/sh\ntouch \"${ROOT}/ready\"\nwhile [ ! -e \"${ROOT}/release\" ]; do sleep 0.05; done\n"
        );
        std::fs::write(&login, wait).unwrap();
        std::fs::set_permissions(&login, std::fs::Permissions::from_mode(0o755)).unwrap();
        let status = tokio::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "cancel_a_start_waiting_on_discovery"])
            .env(ROOT, root.path())
            .env("SHELL", login)
            .status();
        assert!(status.await.unwrap().success());
        return;
    };
    let root = std::path::PathBuf::from(root);
    bounded(async {
        let h = host();
        let mut input = shell("touch started");
        input["cwd"] = json!(root);
        let mut c = open(&h, input.clone());
        while !root.join("ready").exists() {
            sleep(Duration::from_millis(10)).await
        }
        send(&c, json!({"type":"write","id":1,"line":"queued"}));
        send(&c, json!({"type":"write","id":2,"line":"bad\nline"}));
        let validation = next(&mut c).await;
        assert_eq!(validation["type"], "writeError");
        assert_eq!(validation["id"].as_f64(), Some(2.));
        send(&c, json!({"type":"kill"}));
        let error = next(&mut c).await;
        assert_eq!(error["type"], "writeError");
        assert_eq!(error["id"].as_f64(), Some(1.));
        assert_eq!(next(&mut c).await["code"], "KILLED");
        assert!(c.recv().await.is_none());
        let mut closed = open(&h, input);
        send(&closed, json!({"type":"write","line":"bad\nline"}));
        assert_eq!(
            next(&mut closed).await,
            json!({"type":"writeError","id":null,"message":"invalid line"})
        );
        closed.close();
        std::fs::write(root.join("release"), []).unwrap();
        let mut after = open(&h, shell("exit"));
        started(&mut after).await;
        exit(&mut after).await;
        assert!(!root.join("started").exists());
    })
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn close_drains_output_while_the_term_trap_runs() {
    bounded(async {
        let h = host();
        let root = tempfile::tempdir().unwrap();
        let script = r#"
            finish() {
                awk 'BEGIN { for(i=0;i<8192;i++) printf "%01024d\n",i }' || exit 1
                touch finished
                exit 0
            }
            trap finish TERM
            dd if=/dev/zero bs=1048576 count=5 2>/dev/null | tr '\000' x
            echo
            while :; do sleep 1; done
        "#;
        let mut input = shell(script);
        input["cwd"] = json!(root.path());
        let mut c = open(&h, input);
        let pid = started(&mut c).await;
        let msg = next(&mut c).await;
        assert_eq!(
            msg["events"][0]["line"].as_str().unwrap().len(),
            5 * 1024 * 1024
        );
        c.close();
        gone(pid, false).await;
        assert!(root.path().join("finished").exists());
    })
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn silent_children_exit_together_after_closing_their_pipes() {
    bounded(async {
        let h = host();
        let mut runs = Vec::new();
        for _ in 0..8 {
            let mut c = open(&h, shell("exec 1>&- 2>&-; read go; exit 17"));
            started(&mut c).await;
            runs.push(c);
        }
        for c in &runs {
            send(c, json!({"type":"write","id":1,"line":"go"}));
        }
        for c in &mut runs {
            assert_eq!(exit(c).await["code"], 17);
        }
    })
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_descendant_holding_stdout_cannot_hold_exit() {
    bounded(async {
        let h = host();
        let root = tempfile::tempdir().unwrap();
        let mut input = shell(
            r#"
            (
                trap '' HUP
                i=0
                while [ ! -f release ] && [ "$i" -lt 100 ]; do
                    sleep 0.1
                    i=$((i+1))
                done
                touch finished
            ) &
            printf last
            exit 23
        "#,
        );
        input["cwd"] = json!(root.path());
        let mut c = open(&h, input);
        started(&mut c).await;
        let end = timeout(Duration::from_secs(3), async {
            assert_eq!(next(&mut c).await["events"][0]["line"], "last");
            exit(&mut c).await
        })
        .await;
        std::fs::write(root.path().join("release"), []).unwrap();
        assert_eq!(end.unwrap()["code"], 23);
        while !root.path().join("finished").exists() {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
}
