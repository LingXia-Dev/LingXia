//! Compatibility for the pieces a dev session combines. A newer CLI builds
//! and drives anything inside its window; git commits are not a gate.
//!
//! The window is `[BUILD_TARGET_FLOOR, tool line]`. A host project's SDK pins
//! must sit in that window and agree with each other. Each lxapp's
//! `minRuntime` must sit in the window and not above the host SDK, and its
//! installed `@lingxia/*` packages must be on that `minRuntime` line. A live
//! session peer must speak a dev protocol this tool still speaks.
//!
//! This module is pure. Reading a project from disk is the `project` feature
//! ([`project`]), which only the CLI binaries enable.

#[cfg(feature = "project")]
mod project;
#[cfg(feature = "project")]
pub use project::*;

/// Oldest host line this tool can still build. Raise it in the same change
/// that stops emitting output that line can read, and say so in the release
/// notes. Patch never matters.
pub const BUILD_TARGET_FLOOR: (u64, u64) = (0, 41);

/// Oldest [`super::DEV_SESSION_PROTOCOL_VERSION`] this build still speaks.
/// Raise it together with [`BUILD_TARGET_FLOOR`] when the dropped host line
/// was the last one on that protocol.
pub const MIN_DEV_SESSION_PROTOCOL_VERSION: u32 = 2;

/// Whether a peer `hello` version is one this build still speaks.
pub fn speaks_dev_protocol(version: u32) -> bool {
    (MIN_DEV_SESSION_PROTOCOL_VERSION..=super::DEV_SESSION_PROTOCOL_VERSION).contains(&version)
}

/// The project file naming the CLI line (`0.33`) or release (`0.33.2`) it builds with.
pub const CLI_PIN_FILE: &str = ".lingxia-version";
/// Set on a `lingxia` or `lxdev` started for a project's pin, to the pin file: it runs as it is.
pub const PINNED_CLI_ENV: &str = "LINGXIA_CLI_PINNED";

/// The protocol versions this build speaks, for messages: `2` or `2..=3`.
pub fn protocol_span() -> String {
    if MIN_DEV_SESSION_PROTOCOL_VERSION == super::DEV_SESSION_PROTOCOL_VERSION {
        super::DEV_SESSION_PROTOCOL_VERSION.to_string()
    } else {
        format!(
            "{}..={}",
            MIN_DEV_SESSION_PROTOCOL_VERSION,
            super::DEV_SESSION_PROTOCOL_VERSION
        )
    }
}

/// A `major.minor` release line.
pub type Line = (u64, u64);

/// One versioned piece of the session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Component {
    /// `CLI`, `Runner`, `host`, or a package name.
    pub name: String,
    pub version: String,
    /// Commit the piece was built from, when it says.
    pub commit: Option<String>,
}

impl Component {
    pub fn new(name: impl Into<String>, version: impl Into<String>) -> Self {
        let version = version.into();
        let (version, commit) = split_build(&version);
        Self {
            name: name.into(),
            version,
            commit,
        }
    }

    pub fn with_commit(mut self, commit: Option<&str>) -> Self {
        if let Some(commit) = commit.map(str::trim).filter(|commit| is_commit(commit)) {
            self.commit = Some(commit.to_string());
        }
        self
    }

    pub fn label(&self) -> String {
        match &self.commit {
            Some(commit) => format!("{} {} ({})", self.name, self.version, short(commit)),
            None => format!("{} {}", self.name, self.version),
        }
    }
}

/// `0.19.0+abc1234` → (`0.19.0`, `abc1234`); a build stamp such as
/// `0.19.0 (abc1234 2026-09-25)` → (`0.19.0`, `abc1234`).
fn split_build(raw: &str) -> (String, Option<String>) {
    let raw = raw.trim();
    if let Some((version, rest)) = raw.split_once(" (") {
        let commit = rest
            .trim_end_matches(')')
            .split_whitespace()
            .next()
            .map(|commit| commit.trim_end_matches("-dirty"))
            .filter(|commit| is_commit(commit))
            .map(str::to_string);
        return (version.to_string(), commit);
    }
    if let Some((version, build)) = raw.split_once('+') {
        let commit = build
            .split('.')
            .find(|part| is_commit(part))
            .map(str::to_string);
        return (version.to_string(), commit);
    }
    (raw.to_string(), None)
}

fn is_commit(value: &str) -> bool {
    (7..=40).contains(&value.len()) && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn short(commit: &str) -> &str {
    &commit[..commit.len().min(9)]
}

/// `major.minor` of a version or a lower-bound Cargo/npm requirement, if it
/// parses. Leading `~`, `^`, `=`, `>`, and `v` are ignored; an upper bound
/// (`<0.27`) names no line and does not parse.
pub fn line(version: &str) -> Option<(u64, u64)> {
    let version = version
        .trim()
        .trim_start_matches(['^', '~', '=', '>', 'v', 'V']);
    let mut parts = version.split(['.', '-', '+']);
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    Some((major, minor))
}

/// `major.minor` of an exact `major.minor.patch` version, as `minRuntime`
/// requires: no range marker, no prerelease/build suffix, no extra dot parts.
pub fn patch_line(version: &str) -> Option<(u64, u64)> {
    let mut parts = version.trim().split('.');
    let component = |raw: &str| {
        let value = raw.parse::<u32>().ok()?;
        (value.to_string() == raw).then_some(u64::from(value))
    };
    let major = component(parts.next()?)?;
    let minor = component(parts.next()?)?;
    component(parts.next()?)?;
    parts.next().is_none().then_some((major, minor))
}

/// What a compatibility check found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skew {
    /// One line: what disagrees, and the fix.
    pub message: String,
}

impl std::fmt::Display for Skew {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Skew {}

/// One host SDK pin read from the project (`native/Cargo.toml (lingxia)`, …).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SdkPin {
    pub source: String,
    pub spec: String,
}

/// An lxapp this tool is about to build or load.
#[derive(Debug, Clone)]
pub struct LxappCheck<'a> {
    /// Path or app id, shown in the error.
    pub name: &'a str,
    pub min_runtime: &'a str,
    pub packages: &'a [Component],
    /// The installed Liuli packages that peer on the View.
    pub liuli: &'a [String],
    pub manager: PackageManager,
}

/// The single major.minor the pins name, with the first pin's text for
/// messages. `Ok(None)` when none of them is a version (path dependencies).
/// Different lines are an error.
pub fn agreed_host_line(pins: &[SdkPin]) -> Result<Option<(Line, &str)>, Skew> {
    let parsed: Vec<_> = pins
        .iter()
        .filter_map(|pin| line(&pin.spec).map(|parsed| (pin, parsed)))
        .collect();
    let Some((first_pin, first)) = parsed.first() else {
        return Ok(None);
    };
    if parsed.iter().any(|(_, parsed)| parsed != first) {
        let listed = parsed
            .iter()
            .map(|(pin, _)| format!("{} {}", pin.source, pin.spec))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(Skew {
            message: format!(
                "host SDK pins differ: {listed} — align them or run `lingxia upgrade`"
            ),
        });
    }
    Ok(Some((*first, first_pin.spec.as_str())))
}

/// `target` must lie in `[floor, tool]`. `what` is "host SDK" or an lxapp's
/// `minRuntime`; `version` is the text to print.
pub fn check_target_line(
    floor: (u64, u64),
    tool: (u64, u64),
    target: (u64, u64),
    what: &str,
    version: &str,
) -> Result<(), Skew> {
    if target > tool {
        return Err(Skew {
            message: format!(
                "{what} {version} is newer than this CLI ({}.{}); run `lingxia upgrade`",
                tool.0, tool.1
            ),
        });
    }
    if target < floor {
        return Err(Skew {
            message: format!(
                "{what} {version} is older than this CLI supports (>= {}.{}). \
                 To keep targeting {}.{}, run `lingxia upgrade --version {}.{}.0`; \
                 to move the project onto this CLI, run `lingxia upgrade`",
                floor.0, floor.1, target.0, target.1, target.0, target.1
            ),
        });
    }
    Ok(())
}

/// `minRuntime` against the tool window and the host line, then the lxapp's
/// packages against that `minRuntime` line. A different commit on the same
/// line is fine.
pub fn check_lxapp(
    floor: (u64, u64),
    tool: (u64, u64),
    host_line: Option<(u64, u64)>,
    lxapp: &LxappCheck<'_>,
) -> Result<(), Skew> {
    let Some(target) = patch_line(lxapp.min_runtime) else {
        return Err(Skew {
            message: format!(
                "{} minRuntime must be major.minor.patch, got \"{}\"",
                lxapp.name, lxapp.min_runtime
            ),
        });
    };
    check_target_line(
        floor,
        tool,
        target,
        &format!("{} minRuntime", lxapp.name),
        lxapp.min_runtime,
    )?;
    if let Some(host) = host_line
        && target > host
    {
        return Err(Skew {
            message: format!(
                "{} minRuntime {} is newer than the host SDK {}.{}; \
                 run `lingxia upgrade` to move the host, or lower this lxapp",
                lxapp.name, lxapp.min_runtime, host.0, host.1
            ),
        });
    }
    let ceiling = host_line.map_or(tool, |host| host.min(tool));
    check_packages(lxapp, target, ceiling)
}

/// A live Runner or host must speak a protocol this tool still speaks.
/// `protocol` is `None` when the peer never reported one.
pub fn check_session(tool: &str, peer: &str, protocol: Option<u32>) -> Result<(), Skew> {
    let Some(protocol) = protocol else {
        return Err(Skew {
            message: format!(
                "{peer} did not report a dev protocol — restart the session with this CLI \
                 (`lingxia dev`)"
            ),
        });
    };
    if speaks_dev_protocol(protocol) {
        return Ok(());
    }
    let spoken = protocol_span();
    let fix = if protocol > super::DEV_SESSION_PROTOCOL_VERSION {
        "run `lingxia upgrade`"
    } else {
        "restart the session with this CLI (`lingxia dev`)"
    };
    Err(Skew {
        message: format!(
            "{peer} speaks dev protocol {protocol}; this {tool} speaks {spoken} — {fix}"
        ),
    })
}

/// Packages newer than `minRuntime` may call APIs a `minRuntime` host lacks;
/// older ones miss what that line's build output expects.
/// `ceiling` is the highest `minRuntime` the host and this tool accept.
fn check_packages(lxapp: &LxappCheck<'_>, target: Line, ceiling: Line) -> Result<(), Skew> {
    let LxappCheck {
        name,
        min_runtime,
        packages,
        liuli,
        manager,
    } = *lxapp;
    let (view, others): (Vec<_>, Vec<_>) = packages
        .iter()
        .filter(|package| line(&package.version).is_some_and(|parsed| parsed != target))
        .partition(|package| package.name == VIEW_PACKAGE);
    let off: Vec<&Component> = view.into_iter().chain(others).collect();
    if off.is_empty() {
        return Ok(());
    }
    let names: Vec<_> = off.iter().map(|package| package.name.as_str()).collect();
    let installed: Vec<_> = off.iter().map(|package| package.label()).collect();
    let install = install_command(manager, target, &names, liuli);
    let lines: Vec<_> = off.iter().filter_map(|p| line(&p.version)).collect();
    let (oldest, newest) = (lines.iter().min(), lines.iter().max());
    let fix = match (oldest, newest) {
        (Some(oldest), Some(newest)) if *oldest > target && *newest <= ceiling => format!(
            "To keep supporting {}.{} apps, run there: {install}. \
             To require {}.{} apps, set minRuntime to {}.{}.0.",
            target.0, target.1, newest.0, newest.1, newest.0, newest.1
        ),
        _ => format!("Run there: {install}"),
    };
    Err(Skew {
        message: format!(
            "{name}: {} {} installed, but minRuntime is {min_runtime}. {fix}",
            installed.join(", "),
            if off.len() == 1 { "is" } else { "are" },
        ),
    })
}

pub const VIEW_PACKAGE: &str = "@lingxia/view";

/// The Liuli line whose peer ranges admit each View line of the build window.
const LIULI_LINES: &[(Line, Line)] = &[((0, 41), (0, 2))];

/// The npm range of the Liuli packages made for View `view`.
pub fn liuli_range(view: Line) -> Option<String> {
    let (_, (major, minor)) = LIULI_LINES.iter().find(|(line, _)| *line == view)?;
    Some(format!("~{major}.{minor}.0"))
}

/// What `package.json` names for `@lingxia/view` on `target`. npm has no 0.41.
pub fn view_spec(target: Line) -> String {
    match target {
        (0, 41) => view_tarball_on(target),
        (major, minor) => format!("~{major}.{minor}.0"),
    }
}

/// The copy of `@lingxia/view` on the release of SDK `version`.
pub fn view_tarball(version: &str) -> String {
    format!(
        "https://github.com/LingXia-Dev/LingXia/releases/download/lingxia-sdk-v{version}/lingxia-view-{version}.tgz"
    )
}

/// The copy for `line`: this tool's own SDK on its line, else the first of the line.
pub fn view_tarball_on(target: Line) -> String {
    let own = env!("CARGO_PKG_VERSION");
    if line(own) == Some(target) {
        view_tarball(own)
    } else {
        view_tarball(&format!("{}.{}.0", target.0, target.1))
    }
}

/// What installs a project's packages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageManager {
    Npm,
    Pnpm,
}

impl PackageManager {
    /// The command that installs what `package.json` names.
    pub fn install(self) -> &'static str {
        match self {
            Self::Npm => "npm install",
            Self::Pnpm => "pnpm install",
        }
    }

    /// The command that takes the packages to install.
    pub fn add(self) -> &'static str {
        match self {
            Self::Npm => "npm install",
            Self::Pnpm => "pnpm add",
        }
    }
}

/// The command that puts `packages` on `target`. With the View it names every Liuli package the
/// project has: npm refuses a View outside the range of one it leaves alone.
pub fn install_command(
    manager: PackageManager,
    target: Line,
    packages: &[&str],
    liuli: &[String],
) -> String {
    let mut specs: Vec<String> = packages
        .iter()
        .map(|name| match view_spec(target) {
            url if *name == VIEW_PACKAGE && url.starts_with("https:") => url,
            _ => format!("{name}@~{}.{}.0", target.0, target.1),
        })
        .collect();
    if packages.contains(&VIEW_PACKAGE)
        && let Some(range) = liuli_range(target)
    {
        specs.extend(liuli.iter().map(|name| format!("{name}@{range}")));
    }
    format!("{} {}", manager.add(), specs.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FLOOR: (u64, u64) = (0, 25);
    const TOOL: (u64, u64) = (0, 26);

    fn lxapp<'a>(name: &'a str, min_runtime: &'a str, packages: &'a [Component]) -> LxappCheck<'a> {
        LxappCheck {
            name,
            min_runtime,
            packages,
            liuli: &[],
            manager: PackageManager::Npm,
        }
    }

    #[test]
    fn versions_and_requirements_parse() {
        assert_eq!(line("0.18.3"), Some((0, 18)));
        assert_eq!(line("v1.2.0-beta.1"), Some((1, 2)));
        assert_eq!(line("~0.25.2"), Some((0, 25)));
        assert_eq!(line("^0.25.0"), Some((0, 25)));
        assert_eq!(line(">=0.25.0"), Some((0, 25)));
        assert_eq!(line("<0.27"), None);
        assert_eq!(line("x"), None);
        let stamped = Component::new("CLI", "0.18.0 (ae2f993ab 2026-09-20)");
        assert_eq!(stamped.version, "0.18.0");
        assert_eq!(stamped.commit.as_deref(), Some("ae2f993ab"));
        let packed = Component::new("@lingxia/test", "0.18.0+ae2f993");
        assert_eq!(packed.commit.as_deref(), Some("ae2f993"));
    }

    #[test]
    fn an_older_lxapp_inside_the_window_builds() {
        let packages = [Component::new("@lingxia/webview", "0.25.4")];
        assert!(check_lxapp(FLOOR, TOOL, None, &lxapp("app", "0.25.0", &packages)).is_ok());
        // Same line, another commit: not a gate.
        let local = [Component::new("@lingxia/webview", "0.25.0").with_commit(Some("1234567"))];
        assert!(check_lxapp(FLOOR, TOOL, None, &lxapp("app", "0.25.0", &local)).is_ok());
    }

    #[test]
    fn min_runtime_must_be_exact_major_minor_patch() {
        for min_runtime in [
            "0.25",
            "0.25.0-beta",
            "0.25.0.1",
            "v0.25.0",
            "0.025.0",
            "0.+25.0",
            "0.25.4294967296",
        ] {
            let err = check_lxapp(FLOOR, TOOL, None, &lxapp("app", min_runtime, &[]))
                .unwrap_err()
                .message;
            assert!(
                err.contains("must be major.minor.patch"),
                "{min_runtime:?}: {err}"
            );
        }
        assert!(check_lxapp(FLOOR, TOOL, None, &lxapp("app", "0.25.0", &[])).is_ok());
    }

    #[test]
    fn packages_must_match_min_runtime_not_the_tool() {
        let behind = [Component::new("@lingxia/webview", "0.24.2")];
        let err = check_lxapp(FLOOR, TOOL, None, &lxapp("app", "0.25.0", &behind))
            .unwrap_err()
            .message;
        assert!(
            err.contains("npm install @lingxia/webview@~0.25.0"),
            "{err}"
        );
        let ahead = [Component::new("@lingxia/webview", "0.26.0")];
        let err = check_lxapp(FLOOR, TOOL, None, &lxapp("app", "0.25.0", &ahead))
            .unwrap_err()
            .message;
        assert!(
            err.contains("set minRuntime to 0.26.0")
                && err.contains("npm install @lingxia/webview@~0.25.0"),
            "{err}"
        );
        // A 0.25 host cannot take a 0.26 lxapp: only the install is offered.
        let err = check_lxapp(FLOOR, TOOL, Some((0, 25)), &lxapp("app", "0.25.0", &ahead))
            .unwrap_err()
            .message;
        assert!(!err.contains("set minRuntime"), "{err}");
        assert!(
            err.contains("npm install @lingxia/webview@~0.25.0"),
            "{err}"
        );
    }

    fn view_check(min_runtime: &str, versions: &[(&str, &str)]) -> String {
        let packages: Vec<_> = versions
            .iter()
            .map(|(name, version)| Component::new(*name, *version))
            .collect();
        let liuli = ["@liulidesign/charts", "@liulidesign/core"].map(String::from);
        let check = LxappCheck {
            liuli: &liuli,
            ..lxapp("app", min_runtime, &packages)
        };
        check_lxapp((0, 41), (0, 43), None, &check)
            .unwrap_err()
            .message
    }

    #[test]
    fn a_view_off_min_runtime_names_one_install_npm_can_resolve() {
        // Liuli peers on the View, and the View on @lingxia/test: they move in one command.
        assert_eq!(
            view_check(
                "0.41.0",
                &[("@lingxia/test", "0.42.0"), ("@lingxia/view", "0.42.1")]
            ),
            "app: @lingxia/view 0.42.1, @lingxia/test 0.42.0 are installed, but minRuntime is 0.41.0. \
             To keep supporting 0.41 apps, run there: npm install \
             VIEW @lingxia/test@~0.41.0 @liulidesign/charts@~0.2.0 @liulidesign/core@~0.2.0. \
             To require 0.42 apps, set minRuntime to 0.42.0."
                .replace("VIEW", &view_tarball_on((0, 41)))
        );
        let behind = view_check("0.42.0", &[("@lingxia/view", "0.41.0")]);
        assert!(
            behind.starts_with(
                "app: @lingxia/view 0.41.0 is installed, but minRuntime is 0.42.0. \
                 Run there: npm install @lingxia/view@~0.42.0"
            ),
            "{behind}"
        );
        // Other packages move without Liuli.
        let other = view_check("0.42.0", &[("@lingxia/logic", "0.41.0")]);
        assert!(
            other.ends_with("npm install @lingxia/logic@~0.42.0"),
            "{other}"
        );
    }

    #[test]
    fn a_pnpm_project_is_told_the_command_of_pnpm() {
        let packages = [Component::new("@lingxia/logic", "0.41.0")];
        let check = LxappCheck {
            manager: PackageManager::Pnpm,
            ..lxapp("app", "0.42.0", &packages)
        };
        let error = check_lxapp((0, 41), (0, 42), None, &check)
            .unwrap_err()
            .message;
        assert!(
            error.ends_with("Run there: pnpm add @lingxia/logic@~0.42.0"),
            "{error}"
        );
    }

    #[test]
    fn a_line_names_the_sdk_of_this_tool_or_its_first_release() {
        let own = env!("CARGO_PKG_VERSION");
        assert_eq!(view_tarball_on(line(own).unwrap()), view_tarball(own));
        assert_eq!(view_tarball_on((0, 9)), view_tarball("0.9.0"));
    }

    #[test]
    fn only_line_0_41_takes_the_view_from_the_sdk_release() {
        assert_eq!(view_spec((0, 41)), view_tarball_on((0, 41)));
        assert_eq!(view_spec((0, 42)), "~0.42.0");
        assert_eq!(view_spec((1, 0)), "~1.0.0");
    }

    #[test]
    fn a_line_outside_the_window_names_the_fix() {
        let err = check_lxapp(FLOOR, TOOL, None, &lxapp("app", "0.24.0", &[]))
            .unwrap_err()
            .message;
        assert!(err.contains("lingxia upgrade --version 0.24.0"), "{err}");
        let err = check_lxapp(FLOOR, TOOL, None, &lxapp("app", "0.27.0", &[]))
            .unwrap_err()
            .message;
        assert!(err.contains("newer than this CLI (0.26)"), "{err}");
    }

    #[test]
    fn a_host_loads_an_older_lxapp_and_refuses_a_newer_one() {
        let packages = [Component::new("@lingxia/webview", "0.25.1")];
        assert!(
            check_lxapp(
                FLOOR,
                TOOL,
                Some((0, 26)),
                &lxapp("lxapp", "0.25.0", &packages)
            )
            .is_ok()
        );
        let err = check_lxapp(FLOOR, TOOL, Some((0, 25)), &lxapp("lxapp", "0.26.0", &[]))
            .unwrap_err()
            .message;
        assert!(err.contains("newer than the host SDK 0.25"), "{err}");
    }

    #[test]
    fn host_pins_agree_or_are_named() {
        let pins = [
            SdkPin {
                source: "native/Cargo.toml (lingxia)".into(),
                spec: "~0.25.2".into(),
            },
            SdkPin {
                source: "android/app/build.gradle.kts".into(),
                spec: "0.25.0".into(),
            },
        ];
        assert_eq!(agreed_host_line(&pins).unwrap(), Some(((0, 25), "~0.25.2")));
        assert_eq!(agreed_host_line(&[]).unwrap(), None);
        let mixed = [
            pins[0].clone(),
            SdkPin {
                source: "windows/Cargo.toml (lingxia-windows-sdk)".into(),
                spec: "~0.26.0".into(),
            },
        ];
        let err = agreed_host_line(&mixed).unwrap_err().message;
        assert!(err.contains("host SDK pins differ"), "{err}");
        assert!(err.contains("0.26.0"), "{err}");
        let err = check_target_line(FLOOR, TOOL, (0, 24), "host SDK", "0.24.0")
            .unwrap_err()
            .message;
        assert!(err.contains("host SDK 0.24.0"), "{err}");
    }

    #[test]
    fn a_session_speaks_protocol_not_a_commit() {
        assert!(
            check_session(
                "lxdev",
                "Runner",
                Some(super::super::DEV_SESSION_PROTOCOL_VERSION)
            )
            .is_ok()
        );
        let missing = check_session("lxdev", "Runner", None).unwrap_err().message;
        assert!(
            missing.contains("did not report a dev protocol"),
            "{missing}"
        );
        let newer = check_session("lxdev", "host", Some(99))
            .unwrap_err()
            .message;
        assert!(newer.contains("lingxia upgrade"), "{newer}");
        let older = check_session("CLI", "host", Some(1)).unwrap_err().message;
        assert!(older.contains("lingxia dev"), "{older}");
    }
}
