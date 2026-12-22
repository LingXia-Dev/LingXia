use crate::cargo::cargo_version_line;
use crate::platform::doctor::command_version_line;
use sysinfo::System;

pub fn execute(verbose: bool, json: bool) {
    if json {
        println!("{}", render_json(verbose));
    } else {
        print!("{}", render(verbose));
    }
}

pub(crate) fn render_json(verbose: bool) -> String {
    if !verbose {
        return serde_json::json!({
            "version": env!("CARGO_PKG_VERSION"),
            "buildVersion": env!("LINGXIA_BUILD_VERSION"),
            "pinnedBy": pinned_by(),
        })
        .to_string();
    }
    let os = os_line();
    let rustc = command_version_line("rustc", &["--version"], false)
        .unwrap_or_else(|| "not found".to_string());
    let cargo = cargo_version_line().unwrap_or_else(|| "not found".to_string());
    serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"),
        "buildVersion": env!("LINGXIA_BUILD_VERSION"),
        "pinnedBy": pinned_by(),
        "commitHash": env!("LINGXIA_COMMIT_HASH"),
        "commitDate": env!("LINGXIA_COMMIT_DATE"),
        "commitDirty": !env!("LINGXIA_COMMIT_DIRTY").is_empty(),
        "host": env!("LINGXIA_BUILD_HOST"),
        "os": os,
        "rustc": rustc,
        "cargo": cargo,
        "sdk": env!("LINGXIA_SDK_VERSION"),
        "lingxiaCrate": env!("LINGXIA_RUST_CRATE_VERSION"),
        "runner": env!("CARGO_PKG_VERSION"),
        "bridge": env!("LINGXIA_BRIDGE_VERSION"),
        "rong": env!("LINGXIA_RONG_VERSION"),
        "skill": crate::commands::skill::install_summary(),
    })
    .to_string()
}

/// The `.lingxia-version` that chose this CLI, when one did.
fn pinned_by() -> Option<String> {
    std::env::var_os(crate::toolchain::PINNED_ENV).map(|file| file.to_string_lossy().into_owned())
}

pub(crate) fn render(verbose: bool) -> String {
    let mut output = format!("{}\n", version_line());
    if let Some(file) = pinned_by() {
        output.push_str(&format!("pinned by {file}\n"));
    }
    if !verbose {
        return output;
    }

    let os = os_line();
    let rustc = command_version_line("rustc", &["--version"], false)
        .unwrap_or_else(|| "not found".to_string());
    let cargo = cargo_version_line().unwrap_or_else(|| "not found".to_string());

    output.push_str(&format!("commit-hash: {}\n", env!("LINGXIA_COMMIT_HASH")));
    output.push_str(&format!("commit-date: {}\n", env!("LINGXIA_COMMIT_DATE")));
    output.push_str(&format!(
        "commit-dirty: {}\n",
        !env!("LINGXIA_COMMIT_DIRTY").is_empty()
    ));
    output.push_str(&format!("host: {}\n", env!("LINGXIA_BUILD_HOST")));
    output.push_str(&format!("os: {os}\n"));
    output.push_str(&format!("rustc: {rustc}\n"));
    output.push_str(&format!("cargo: {cargo}\n"));
    output.push_str(&format!("sdk: {}\n", env!("LINGXIA_SDK_VERSION")));
    output.push_str(&format!(
        "lingxia-crate: {}\n",
        env!("LINGXIA_RUST_CRATE_VERSION")
    ));
    output.push_str(&format!("runner: {}\n", env!("CARGO_PKG_VERSION")));
    output.push_str(&format!("bridge: {}\n", env!("LINGXIA_BRIDGE_VERSION")));
    output.push_str(&format!("rong: {}\n", env!("LINGXIA_RONG_VERSION")));
    // The agent skill has no version of its own -- it is whatever this binary
    // carries -- so what matters is whether the installed copy is still it.
    output.push_str(&format!(
        "skill: {}\n",
        crate::commands::skill::install_summary()
    ));
    output
}

fn version_line() -> String {
    format!("lingxia {}", env!("LINGXIA_BUILD_VERSION"))
}

fn os_line() -> String {
    let os = System::long_os_version()
        .or_else(|_| System::name())
        .unwrap_or_else(|_| "unknown".to_string());
    let bitness = if cfg!(target_pointer_width = "64") {
        "64-bit"
    } else if cfg!(target_pointer_width = "32") {
        "32-bit"
    } else {
        "unknown-bit"
    };
    format!("{os} [{bitness}]")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terse_version_matches_cargo_style() {
        assert_eq!(render(false), format!("{}\n", version_line()));
    }

    #[test]
    fn version_line_names_the_build_commit() {
        let line = version_line();
        assert!(line.starts_with(&format!("lingxia {}", env!("CARGO_PKG_VERSION"))));
        if env!("LINGXIA_COMMIT_HASH") != "unknown" {
            let short = &env!("LINGXIA_COMMIT_HASH")[..9];
            assert!(line.contains(&format!("({short}")), "{line}");
            assert_eq!(
                line.contains("-dirty"),
                !env!("LINGXIA_COMMIT_DIRTY").is_empty()
            );
        }
    }

    #[test]
    fn verbose_version_includes_build_and_component_metadata() {
        let output = render(true);
        assert!(output.starts_with(&format!("{}\n", version_line())));
        for expected in [
            "commit-hash:",
            "commit-date:",
            "host:",
            "os:",
            "rustc:",
            "cargo:",
            "sdk:",
            "lingxia-crate:",
            "runner:",
            "bridge:",
            "rong:",
            "skill:",
        ] {
            assert!(
                output.contains(expected),
                "missing {expected} in:\n{output}"
            );
        }
        for internal in ["release:", "types:", "resource-bundle:"] {
            assert!(
                !output.contains(internal),
                "unexpected {internal} in:\n{output}"
            );
        }
    }
}
