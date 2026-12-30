#![cfg(windows)]

use std::time::Duration;

use lingxia::testing::{TestChannel, TestHost};
use serde_json::{Value, json};
use tokio::time::{sleep, timeout};

type Channel = TestChannel<Value, Value>;

fn host() -> TestHost {
    lingxia::test_host!(lingxia_program).named_for("app.lingxia.program")
}

fn powershell(script: &str) -> Value {
    let root = std::env::var("SystemRoot").unwrap();
    json!({
        "program": {"name": "tool"},
        "programPath": format!(r"{root}\System32\WindowsPowerShell\v1.0\powershell.exe"),
        "args": ["-NoProfile", "-NonInteractive", "-Command", script],
        "cwd": std::env::temp_dir(),
    })
}

/// Starts a process of its own, prints its pid and waits on it.
const WITH_DESCENDANT: &str = "$p = Start-Process -PassThru -WindowStyle Hidden ping.exe \
     '-n','120','127.0.0.1'; [Console]::Out.WriteLine($p.Id); ";

async fn next(c: &mut Channel) -> Value {
    timeout(Duration::from_secs(40), c.recv())
        .await
        .unwrap()
        .expect("early close")
        .unwrap()
}

async fn start(host: &TestHost, input: Value) -> (Channel, u64) {
    let mut c: Channel = host.channel("program.run", input).unwrap();
    let message = next(&mut c).await;
    assert_eq!(message["type"], "started", "{message}");
    let pid = message["pid"].as_u64().unwrap();
    (c, pid)
}

async fn lines(c: &mut Channel, count: usize) -> Vec<String> {
    let mut lines = Vec::new();
    while lines.len() < count {
        let message = next(c).await;
        assert_eq!(message["type"], "output", "{message}");
        for event in message["events"].as_array().unwrap() {
            if event["kind"] == "line" {
                lines.push(event["line"].as_str().unwrap().to_owned());
            }
        }
    }
    lines
}

async fn exit_code(c: &mut Channel) -> Value {
    loop {
        let message = next(c).await;
        if message["type"] == "exit" {
            assert!(c.recv().await.is_none());
            return message["code"].clone();
        }
    }
}

fn alive(pid: u64) -> bool {
    let output = std::process::Command::new("tasklist.exe")
        .args(["/NH", "/FO", "CSV", "/FI", &format!("PID eq {pid}")])
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).contains(&format!("\"{pid}\""))
}

async fn gone(pid: u64) {
    timeout(Duration::from_secs(15), async {
        while alive(pid) {
            sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("process survived");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_batch_shim_gets_an_early_write_and_its_arguments() {
    let h = host();
    let dir = tempfile::tempdir().unwrap();
    let shim = dir.path().join("my tool.cmd");
    std::fs::write(
        &shim,
        "@echo off\r\nset /p a=\r\necho %a%\r\necho %1\r\nexit /b 7\r\n",
    )
    .unwrap();
    let mut c: Channel = h
        .channel(
            "program.run",
            json!({"program":{"name":"tool"},"programPath":shim,"args":["one & two"],
                "cwd":dir.path()}),
        )
        .unwrap();
    // One line: `set /p` takes all a pipe holds.
    c.send(json!({"type":"write","line":"hello"})).unwrap();
    assert_eq!(next(&mut c).await["type"], "started");
    assert_eq!(lines(&mut c, 2).await, ["hello", "\"one & two\""]);
    assert_eq!(exit_code(&mut c).await, 7);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_kill_closes_stdin_before_it_forces() {
    let h = host();
    let script = "[Console]::Out.WriteLine('ready'); [void][Console]::In.ReadToEnd(); exit 5";
    let (mut c, _) = start(&h, powershell(script)).await;
    assert_eq!(lines(&mut c, 1).await, ["ready"]);
    c.send(json!({"type":"kill","graceMs":20000})).unwrap();
    assert_eq!(exit_code(&mut c).await, 5);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_whole_tree_ends_with_a_kill_a_close_and_an_exit() {
    let h = host();
    for end in ["kill", "close", "exit"] {
        let rest = if end == "exit" {
            "exit 3"
        } else {
            "Start-Sleep 120"
        };
        let (mut c, leader) = start(&h, powershell(&format!("{WITH_DESCENDANT}{rest}"))).await;
        let child: u64 = lines(&mut c, 1).await[0].parse().unwrap();
        match end {
            "kill" => {
                assert!(alive(child));
                c.send(json!({"type":"kill","graceMs":100})).unwrap();
                exit_code(&mut c).await;
            }
            "close" => {
                assert!(alive(child));
                c.close();
            }
            _ => assert_eq!(exit_code(&mut c).await, 3),
        }
        gone(leader).await;
        gone(child).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_program_on_the_path_is_found_and_probed() {
    let status: Value = host()
        .call(
            "program.detect",
            json!({"refresh":true,"programs":[
                {"name":"cmd","versionArgs":["/c","ver"]},
                {"name":"acme-uninstalled-tool"}
            ]}),
        )
        .await
        .unwrap();
    assert_eq!(status[0]["found"], true, "{status}");
    assert!(
        status[0]["version"].as_str().unwrap().contains("Windows"),
        "{status}"
    );
    assert_eq!(status[1]["found"], false);
}
