// `dirs::home_dir` follows `HOME` only on Unix; elsewhere these tests would
// touch the real home directory.
#![cfg(unix)]

use std::process::Command;

#[test]
fn commands_leave_a_home_without_agent_tooling_alone() {
    let temp = tempfile::TempDir::new().unwrap();
    let home = temp.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    for args in [&["version"][..], &["account", "status", "--json"][..]] {
        let output = Command::new(env!("CARGO_BIN_EXE_lingxia"))
            .args(args)
            .env("HOME", &home)
            .env("LINGXIA_HOME", temp.path().join("state"))
            .current_dir(temp.path())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(!String::from_utf8_lossy(&output.stderr).contains("agent skill"));
    }
    assert!(!home.join(".agents").exists());
    assert!(!home.join(".claude").exists());
}

#[test]
fn skill_install_links_claude_to_the_shared_copy_and_leaves_the_project_alone() {
    const MARKER: &str = "<!-- lingxia skill: AGENTS.md pointer -->";
    let temp = tempfile::TempDir::new().unwrap();
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    std::fs::create_dir_all(home.join(".claude")).unwrap();
    std::fs::create_dir_all(&project).unwrap();
    let pointer = format!("# AGENTS\n\n{MARKER}\nmine\n{MARKER}\n");
    std::fs::write(project.join("AGENTS.md"), &pointer).unwrap();

    let install = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_lingxia"))
            .args(args)
            .env("HOME", &home)
            .env("LINGXIA_HOME", temp.path().join("state"))
            .current_dir(&project)
            .output()
            .unwrap()
    };
    let canonical = home.join(".agents/skills/lingxia");
    let claude = home.join(".claude/skills/lingxia");
    let linked = || {
        std::fs::symlink_metadata(&claude).is_ok_and(|metadata| metadata.file_type().is_symlink())
            && std::fs::canonicalize(&claude).unwrap() == std::fs::canonicalize(&canonical).unwrap()
    };

    let output = install(&["skill", "install"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(canonical.join("SKILL.md").is_file());
    assert!(linked(), "Claude Code finds the skill");
    assert_eq!(
        std::fs::read_to_string(project.join("AGENTS.md")).unwrap(),
        pointer
    );

    let again = install(&["skill", "install"]);
    assert!(again.status.success());
    assert!(String::from_utf8_lossy(&again.stdout).contains("is current"));
    assert!(linked());

    // A normal command from a dev build (this test binary) syncs nothing.
    std::fs::remove_dir_all(&canonical).unwrap();
    let synced = install(&["account", "status", "--json"]);
    assert!(
        synced.status.success(),
        "{}",
        String::from_utf8_lossy(&synced.stderr)
    );
    serde_json::from_slice::<serde_json::Value>(&synced.stdout)
        .expect("a command must not pollute JSON output");
    assert!(!canonical.exists());
}

#[test]
fn checking_inside_an_lxapp_names_the_host_theme_from_here() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let app = root.join("home");
    std::fs::create_dir(&app).unwrap();
    std::fs::create_dir(root.join("themes")).unwrap();
    std::fs::write(root.join("lingxia.yaml"), "theme: ocean\n").unwrap();
    std::fs::write(root.join("themes/ocean.json"), "{}").unwrap();
    std::fs::write(app.join("lxapp.json"), r#"{"appId":"home"}"#).unwrap();
    std::fs::write(app.join("theme.json"), "{}").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_lingxia"))
        .args(["theme", "check"])
        .current_dir(&app)
        .env("HOME", root)
        .env("LINGXIA_HOME", root.join("state"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("theme.json replaces ../themes/ocean.json"),
        "{stdout}"
    );
}
