use crate::commands;
use crate::r#gen;
use crate::platform::detector::platform_value_parser;
use crate::theme;
use clap::{Parser, Subcommand};
use std::ffi::OsString;
use std::fmt;
use std::path::PathBuf;
use std::sync::OnceLock;

/// Typed exit-code carrier that unwinds the CLI worker thread cleanly (running all RAII `Drop`
/// guards) without printing an extra `Error:` banner when diagnostics/JSON were already emitted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SilentExit(pub i32);

impl fmt::Display for SilentExit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "process exited with status {}", self.0)
    }
}

impl std::error::Error for SilentExit {}

#[derive(Parser)]
#[command(name = "lingxia", version = env!("LINGXIA_BUILD_VERSION"))]
#[command(about = "LingXia CLI - Build cross-platform apps with ease", long_about = None)]
#[command(after_help = "Command groups:\n  \
                  Lifecycle:            new, dev, build, package, publish, check, gen, clean\n  \
                  Authoring & lookups:  api, ui, theme, i18n, icon, template\n  \
                  Devices (host):       device <list|install|uninstall|launch>\n  \
                  Release & accounts:   account, store\n  \
                  Toolchain:            doctor, pin, upgrade, skill, version\n\n\
                  Run the app with `lingxia dev`; work on the running app (logs, UI, tests, \
                  mocks) with `lxdev`.")]
pub(crate) struct Cli {
    /// Run as if lingxia was started in <DIR>
    #[arg(short = 'C', long = "cwd", global = true, value_name = "DIR")]
    pub cwd: Option<PathBuf>,

    #[command(subcommand)]
    pub command: Commands,
}

static ARGS: OnceLock<Vec<String>> = OnceLock::new();

/// Keeps this run's arguments, `-C` already applied and removed, for children that re-run it.
pub(crate) fn record_args(args: Vec<String>) -> Vec<String> {
    ARGS.get_or_init(|| args).clone()
}

/// This run's arguments without the program name. A child started from the directory `-C`
/// chose must not apply it a second time.
pub(crate) fn args_os() -> Vec<OsString> {
    match ARGS.get() {
        Some(args) => args.iter().skip(1).map(OsString::from).collect(),
        None => std::env::args_os().skip(1).collect(),
    }
}

/// Strip `-C <DIR>` / `--cwd <DIR>` / `--cwd=<DIR>` arguments (before `--`) when delegating to a
/// pinned CLI after changing the working directory, so older pinned CLIs without `-C` still work.
pub(crate) fn strip_cwd_args(raw_args: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(raw_args.len());
    let mut iter = raw_args.iter().enumerate();
    while let Some((idx, arg)) = iter.next() {
        if idx == 0 {
            out.push(arg.clone());
            continue;
        }
        if arg == "--" {
            out.push(arg.clone());
            for (_, rest) in iter {
                out.push(rest.clone());
            }
            break;
        }
        if arg == "-C" || arg == "--cwd" {
            let _ = iter.next();
            continue;
        }
        if arg.starts_with("-C") && arg.len() > 2 {
            continue;
        }
        if arg.starts_with("--cwd=") {
            continue;
        }
        out.push(arg.clone());
    }
    out
}

/// Best-effort extraction of `-C` / `--cwd` from raw arguments when clap could not parse a
/// subcommand (for example, a command known only to a newer `.lingxia-version` pinned CLI).
pub(crate) fn peek_cwd_arg(raw_args: &[String]) -> Option<(PathBuf, Vec<String>)> {
    let mut found: Option<PathBuf> = None;
    let mut iter = raw_args.iter().skip(1);
    while let Some(arg) = iter.next() {
        if arg == "--" {
            break;
        }
        if arg == "-C" || arg == "--cwd" {
            if let Some(val) = iter.next() {
                found = Some(PathBuf::from(val));
            }
            continue;
        }
        if let Some(val) = arg.strip_prefix("-C")
            && !val.is_empty()
        {
            found = Some(PathBuf::from(val));
            continue;
        }
        if let Some(val) = arg.strip_prefix("--cwd=") {
            found = Some(PathBuf::from(val));
            continue;
        }
    }
    found.map(|dir| (dir, strip_cwd_args(raw_args)))
}

/// Common build options shared between Build and Dev commands.
#[derive(clap::Args, Clone)]
pub(crate) struct BuildOptions {
    /// Release build (debug is the default)
    #[arg(long)]
    pub release: bool,

    /// LxApp progress output mode
    #[arg(long, value_parser = ["task", "plain"])]
    pub progress: Option<String>,

    /// Host deployment environment (`dev` | `prod`). Independent from
    /// `--release` (compiler profile) and from `--channel` (lxapp publish line).
    /// `build`/`dev` default to `dev`; `package` defaults to `prod`.
    #[arg(long = "env", value_parser = ["dev", "prod"])]
    pub env_version: Option<String>,

    /// Extra Cargo feature(s) for the native Rust library. Can be repeated or
    /// comma-separated; also reads LINGXIA_NATIVE_FEATURES.
    #[arg(
        long = "native-feature",
        value_delimiter = ',',
        env = "LINGXIA_NATIVE_FEATURES"
    )]
    pub native_features: Vec<String>,

    /// Build with an optional private provider crate (e.g. `cloud`). Repeatable
    /// or comma-separated; also reads LINGXIA_WITH_PROVIDERS. The provider crate
    /// is injected only for this build, never committed. See --provider-path.
    #[arg(
        long = "with-provider",
        value_delimiter = ',',
        env = "LINGXIA_WITH_PROVIDERS"
    )]
    pub with_provider: Vec<String>,

    /// Local checkout path for the provider crate (used with --with-provider).
    /// Falls back to LINGXIA_PROVIDER_<NAME>_PATH / _GIT env when omitted.
    #[arg(long = "provider-path")]
    pub provider_path: Option<String>,
}

/// Platform-specific target overrides for distributable builds.
#[derive(clap::Args, Clone)]
pub(crate) struct PlatformBuildOptions {
    /// Android ABIs (comma-separated). Default: arm64-v8a. Use `all` for arm32 + arm64.
    #[arg(
        long = "android-abis",
        value_delimiter = ',',
        long_help = "Android ABIs (comma-separated).\n\nDefault: arm64-v8a.\nUse `--android-abis all` to build both arm32 and arm64.\n\nSupported values:\n  - all\n  - arm64-v8a\n  - armeabi-v7a"
    )]
    pub android_abis: Vec<String>,

    /// macOS architecture: arm64, x86_64, or universal. Packaging defaults to
    /// `macos.arch` (arm64); other builds to the host architecture
    #[arg(long, value_parser = ["arm64", "x86_64", "universal"])]
    pub macos_arch: Option<String>,
}

#[derive(clap::Args, Clone)]
pub(crate) struct DevOptions {
    /// LxApp directory or http(s) URL to launch in the local desktop Runner.
    /// Defaults to the current directory.
    #[arg(value_name = "TARGET")]
    pub target: Option<String>,

    #[command(flatten)]
    pub build_options: BuildOptions,

    /// Target platform (android, ios, macos, harmony, windows), or `runner`
    /// for an lxapp in the desktop Runner. Auto-detected if not specified.
    #[arg(short = 'p', long)]
    pub platform: Option<String>,

    /// Device ID (required if multiple devices connected)
    #[arg(short = 'd', long)]
    pub device: Option<String>,

    /// Reinstall app by uninstalling existing one first (best effort)
    #[arg(long)]
    pub reinstall: bool,

    /// Build a portable mobile dev host (android, ios, harmony) with dev-bridge
    /// pairing and no baked address; install it on a device, then run `lingxia dev -p <platform>`.
    #[arg(
        long,
        conflicts_with_all = ["no_build", "no_launch", "background", "headless", "reinstall", "host_theme"]
    )]
    pub build_only: bool,

    /// In a host app directory (`lingxia.yaml`), skip native build/install and push
    /// all bundles to an already-installed mobile dev host.
    #[arg(long)]
    pub no_build: bool,

    /// With `--no-build`: do not launch the app automatically; wait for someone to open it
    #[arg(long, requires = "no_build")]
    pub no_launch: bool,

    /// Attach a standalone lxapp (`lxapp.json`) to an already-running host dev session
    #[arg(long, value_name = "SESSION")]
    pub session: Option<String>,

    /// Build and watch a standalone lxapp without opening it automatically on the device
    #[arg(long)]
    pub no_open: bool,

    /// Hide the desktop Runner window; only for an http(s) URL TARGET
    #[arg(long)]
    pub headless: bool,

    /// Return once the session is ready and leave it running (scripts, CI).
    /// A ready session of this project started the same way (target,
    /// --release, --env, --device, --mock, --host-theme, --name) is reused. If a new one
    /// fails or is not ready in time, what it started is stopped and the
    /// command fails with the end of its log
    #[arg(long)]
    pub background: bool,

    /// With --background: print the ready session as JSON
    #[arg(long, requires = "background")]
    pub json: bool,

    /// With --background: start a new session even when a matching one is ready
    #[arg(long, requires = "background")]
    pub fresh: bool,

    /// Name the session: `lxdev --session NAME` and `lingxia dev stop NAME`
    /// select it by name, and printed hints use it
    #[arg(long, value_name = "NAME")]
    pub name: Option<String>,

    /// Answer every call with mocks (`all`) or the real backend (`none`)
    /// for this session, from its first request, over mocks/config.json
    #[arg(long, value_name = "all|none", value_parser = ["all", "none"])]
    pub mock: Option<String>,

    /// Run under this host theme, in place of the project's `themes/` or its
    /// template's; saving the file applies it
    #[arg(long, value_name = "FILE")]
    pub host_theme: Option<String>,

    #[command(subcommand)]
    pub action: Option<DevAction>,
}

#[derive(Subcommand, Clone)]
pub(crate) enum DevAction {
    /// End a session (a no-op when none is running)
    Stop {
        /// Which session: its name (`lingxia dev --name`, from any
        /// directory), or one of this project's by target (macos, android, …),
        /// TARGET@<project-dir>, or id prefix. Omit it when only one is running
        session: Option<String>,
    },
    /// Pair a mobile device wirelessly (enter the 6-digit PIN shown on the phone)
    Pair {
        /// Restrict pairing to a specific platform (android, ios, harmony)
        #[arg(short = 'p', long, value_parser = platform_value_parser())]
        platform: Option<String>,
    },
    /// List paired mobile dev devices, or revoke one with --unpair
    Devices {
        /// Revoke a paired device by device ID prefix or device name
        #[arg(long, value_name = "DEVICE")]
        unpair: Option<String>,
    },
}

#[derive(Subcommand)]
pub(crate) enum SkillAction {
    /// Write the skill to ~/.agents/skills/lingxia (linked from
    /// ~/.claude/skills/lingxia for Claude Code). A copy you linked or edited is kept.
    /// Inside a project, also install the skills your direct npm dependencies offer
    /// (package.json `lingxia.skill`); `new` and `dev` do the same.
    Install {
        /// Replace the installed copy even if you linked, edited or copied it in yourself
        #[arg(long)]
        force: bool,
    },
}

#[derive(Subcommand)]
pub(crate) enum DeviceAction {
    /// List connected devices
    List {
        /// Target platform (android, ios, harmony, windows). Auto-detected if not specified.
        #[arg(short = 'p', long, value_parser = platform_value_parser())]
        platform: Option<String>,

        /// Machine-readable JSON output
        #[arg(long)]
        json: bool,
    },
    /// Install the built app to a device
    Install {
        /// An .apk, .app, .ipa, or .hap, or a `lingxia package`
        /// dist/<platform> directory (default: the latest build)
        #[arg(short = 'a', long)]
        artifact: Option<String>,

        /// Device ID (required if multiple devices connected)
        #[arg(short = 'd', long)]
        device: Option<String>,

        /// Target platform (android, ios, harmony). Auto-detected if not specified.
        #[arg(short = 'p', long, value_parser = platform_value_parser())]
        platform: Option<String>,

        /// Reinstall app by uninstalling existing one first (best effort)
        #[arg(long)]
        reinstall: bool,

        /// Suppress progress UI output (useful for automation)
        #[arg(long)]
        quiet: bool,
    },
    /// Uninstall an app from a device
    Uninstall {
        /// Bundle ID / Package ID to uninstall. If omitted, LingXia will try to infer it from lingxia.yaml.
        bundle_id: Option<String>,

        /// Device ID (required if multiple devices connected)
        #[arg(short = 'd', long)]
        device: Option<String>,

        /// Target platform (android, ios, harmony). Auto-detected if not specified.
        #[arg(short = 'p', long, value_parser = platform_value_parser())]
        platform: Option<String>,
    },
    /// Launch an installed app on a device
    Launch {
        /// Bundle ID / Package ID to launch. If omitted, LingXia will try to infer it from lingxia.yaml.
        bundle_id: Option<String>,

        /// Device ID (required if multiple devices connected)
        #[arg(short = 'd', long)]
        device: Option<String>,

        /// Target platform (android, ios, harmony, windows). Auto-detected if not specified.
        #[arg(short = 'p', long, value_parser = platform_value_parser())]
        platform: Option<String>,

        /// Restart the app by terminating an existing instance before launch (best effort)
        #[arg(long)]
        restart: bool,
    },
}

#[derive(Subcommand)]
pub(crate) enum TemplateAction {
    /// Clone and install a Git-backed template provider
    Add {
        /// Git URL or local Git repository
        source: String,
    },
    /// List installed template providers
    List,
    /// Refresh one template provider, or all when omitted
    Update {
        /// Installed template name
        name: Option<String>,
    },
    /// Remove an installed template provider
    Remove {
        /// Installed template name
        name: String,
    },
}

#[derive(Subcommand)]
pub(crate) enum Commands {
    /// Create a new LingXia project
    New {
        /// Project name; `.` creates the project in the current directory
        name: Option<String>,

        /// Project type: native-app, lxapp, lxplugin
        #[arg(short = 't', long)]
        project_type: Option<String>,

        /// Target platforms (comma-separated): android, ios, macos, harmony, windows, all
        #[arg(short = 'p', long, value_delimiter = ',')]
        platform: Vec<String>,

        /// Package ID (e.g., com.example.app)
        #[arg(long)]
        package_id: Option<String>,

        /// Languages the product speaks, comma-separated, first = fallback (default en-US,zh-CN)
        #[arg(long, value_delimiter = ',')]
        languages: Vec<String>,

        /// Main experience for a native host: lxapp, terminal, browser
        #[arg(long, value_name = "SURFACE")]
        main: Option<String>,

        /// Host control implementation: lxapp, native
        #[arg(long, value_name = "MODE")]
        control: Option<String>,

        /// Page framework of the lxapp: gpu (default), react, html
        #[arg(long, value_parser = ["gpu", "react", "html"])]
        framework: Option<String>,

        /// Host app without the JS Logic runtime (`features.appService: false`)
        #[arg(long)]
        no_app_service: bool,

        /// Path to app icon (PNG, recommended 1024x1024)
        #[arg(long)]
        icon: Option<String>,

        /// Installed template provider name. Implies --project-type lxapp.
        #[arg(long, value_name = "NAME")]
        template: Option<String>,

        /// Skip confirmation prompt
        #[arg(short = 'y', long)]
        yes: bool,

        /// Do not initialize a Git repository or create the initial commit
        #[arg(long)]
        no_git: bool,

        /// Arguments passed unchanged to the template create lifecycle
        #[arg(last = true, value_name = "TEMPLATE_ARGS", allow_hyphen_values = true)]
        template_args: Vec<String>,
    },

    /// Manage Git-backed project template providers
    Template {
        #[command(subcommand)]
        action: TemplateAction,
    },

    /// Run the app and follow code changes (--background: return once the
    /// session is ready)
    #[command(after_long_help = "\
Examples:
  lingxia dev                          run the app here; Ctrl-C ends the session
  lingxia dev -p android               the host app on Android
  lingxia dev ../my-lxapp              an lxapp in the desktop Runner
  lingxia dev --background             scripts and CI: return once it is ready
  lingxia dev --background --mock all  the same, every call answered from mocks/
  lingxia dev stop                     end the session (nothing running is fine)

`lingxia dev` starts and stops the app session; `lxdev` works on the running
app (logs, UI automation, tests, mocks) and never starts one. There is one
session per project and target: starting another takes over the old one.
`lxdev status` lists the running sessions.")]
    Dev {
        #[command(flatten)]
        dev_options: DevOptions,
    },

    /// Build the project
    Build {
        #[command(flatten)]
        build_options: BuildOptions,

        #[command(flatten)]
        platform_options: PlatformBuildOptions,

        /// Platforms to build (comma-separated).
        #[arg(
            long,
            short = 'p',
            value_delimiter = ',',
            value_parser = platform_value_parser()
        )]
        platform: Vec<String>,

        /// Build all configured platforms (disabled by default)
        #[arg(long, conflicts_with = "platform")]
        all_platforms: bool,

        /// Sign and package iOS build as IPA
        #[arg(long)]
        ipa: bool,

        /// Package macOS build as DMG
        #[arg(long)]
        dmg: bool,

        /// Android distribution format: `sideload` (APK, default) or `play` (AAB for Google Play).
        #[arg(long, value_parser = ["sideload", "play"])]
        dist: Option<String>,

        /// Package Windows build as an (unsigned) MSIX installer
        #[arg(long)]
        msix: bool,

        /// Self-sign the Windows MSIX: generate/reuse a self-signed cert
        /// (subject = the package Publisher), sign with signtool, and trust it
        /// so the package installs locally. Implies --msix.
        #[arg(long)]
        self_signed: bool,

        /// Build only the native library, skipping platform packaging. Harmony
        /// stops after the .so (no ohpm/hvigor/.hap) — useful for CI to verify
        /// the cross-compile without the gated API-21 HarmonyOS SDK.
        #[arg(long)]
        native_only: bool,

        /// Skip the lxapp type-check (`tsc -b` at the lxapp root) a build runs
        #[arg(long)]
        no_typecheck: bool,
    },

    /// Package release artifacts for publishing or delivery
    Package {
        #[command(flatten)]
        package_options: commands::package::PackageOptions,

        /// Platforms to package (comma-separated).
        #[arg(
            long,
            short = 'p',
            value_delimiter = ',',
            value_parser = platform_value_parser()
        )]
        platform: Vec<String>,

        /// Package all configured platforms (disabled by default)
        #[arg(long, conflicts_with = "platform")]
        all_platforms: bool,
    },

    /// Publish a package to the LingXia server
    ///
    /// Without a package, builds and publishes the lxapp or lxplugin here.
    /// `lingxia publish <PACKAGE>` uploads a host package from anywhere; id,
    /// version, env, and platform come from the package. Tokens come from the
    /// wallet (`lingxia account login lingxia`), keyed by the server URL + env.
    Publish {
        #[command(flatten)]
        args: PublishArgs,
    },

    /// Report every problem in an lxapp without building it: type errors and
    /// everything a build refuses
    #[command(after_long_help = "\
Runs the project type-check (`tsc -b` at the lxapp root, after the generated
types), the tsconfig wiring check, and the build's own refusals (View authoring
problems, Logic page rules), and prints all of them; exits non-zero on any.
In a host project, it checks `lxapp/` and the host's platform wiring.")]
    Check {
        /// The lxapp directory (default: the current one)
        dir: Option<PathBuf>,

        /// Machine-readable JSON output
        #[arg(long)]
        json: bool,
    },

    /// An lxapp's message catalogues
    I18n {
        #[command(subcommand)]
        command: I18nCommand,
    },

    /// An lxapp's theme: start one, check its contrast, preview it
    Theme {
        #[command(subcommand)]
        command: theme::ThemeCommand,
    },

    /// Remove generated build artifacts (preserves node_modules unless --deps is passed)
    Clean {
        /// Also remove node_modules directories
        #[arg(long)]
        deps: bool,

        /// Remove shared CLI caches under ~/.lingxia/cache (preserves credentials and config)
        #[arg(long)]
        cache: bool,

        /// Machine-readable JSON output
        #[arg(long)]
        json: bool,
    },

    /// Generate or update app icons
    Icon {
        /// Path to app icon (PNG, recommended 1024x1024)
        icon_path: String,

        /// Target platform (if not specified, use all platforms from config)
        #[arg(short = 'p', long, value_parser = platform_value_parser())]
        platform: Option<String>,

        /// Background color for adaptive icons (hex, e.g., "#FFFFFF")
        #[arg(short = 'b', long)]
        background_color: Option<String>,

        /// Generate legacy icons for Android minSdk < 26
        #[arg(long)]
        legacy: bool,

        /// Transparent artwork for Android/Harmony layered foregrounds
        /// (defaults to the main icon, which embeds its own background)
        #[arg(long)]
        foreground: Option<String>,

        /// Standalone conversion: write the source icon to this path instead of
        /// into a project. The extension picks the format — `.ico` (multi-size
        /// Windows icon) or `.png`. Used to (re)generate committed design assets
        /// (e.g. the dev-runner icon, the appicon masters).
        #[arg(short = 'o', long)]
        output: Option<String>,

        /// Output size in px for `--output *.png` (default 1024). Ignored for `.ico`.
        #[arg(long)]
        size: Option<u32>,

        /// Preview only: analyze the source, render every platform treatment
        /// (masks, safe zones, small sizes) into icon-preview.html, and write
        /// nothing into the project.
        #[arg(long)]
        preview: bool,

        /// Write icons without interactive confirmation
        #[arg(short = 'y', long)]
        yes: bool,
    },

    /// Manage connected host devices (list, install, uninstall, launch)
    Device {
        #[command(subcommand)]
        action: DeviceAction,
    },

    /// Check development environment setup
    Doctor {
        /// Platforms to check (comma-separated). Defaults to configured platforms or all.
        #[arg(short = 'p', long, value_delimiter = ',', value_parser = platform_value_parser())]
        platform: Vec<String>,

        /// Check only that this CLI and the project's installed @lingxia/*
        /// packages share a version line (what `lingxia dev`/`build` and
        /// `lxdev test` refuse to start without)
        #[arg(long, conflicts_with = "platform")]
        project: bool,

        /// Machine-readable JSON output
        #[arg(long)]
        json: bool,
    },

    /// Developer accounts: log in once (commands pick the credentials), list their resources
    Account {
        #[command(subcommand)]
        action: AccountAction,
    },

    /// Submit installables to OS app stores (Microsoft Store, App Store, AppGallery)
    Store {
        #[command(subcommand)]
        action: commands::store::StoreAction,
    },

    /// Look up the Logic or View API: a member, element, prop, hook, error code, type, or words
    #[command(after_long_help = "\
Examples:
  lingxia api                        the Logic namespaces and the View API at a glance
  lingxia api lx.network             a namespace: its members with a summary
  lingxia api lx.network.download    a member: signature, docs, option and result
                                     types, platforms, permission, errors
  lingxia api definePage             a bare name or a type name (DownloadOptions)
  lingxia api textarea               a View element: its props, binding and styles
  lingxia api onReorder              a View prop: its type, elements and event
  lingxia api textarea.maxLength     one element's prop (or `textarea maxLength`)
  lingxia api useLocal               a View hook or function: signature and result type
  lingxia api VIEW_PROP              a View error code: when it is raised, the fix
  lingxia api cursor                 a style key and its classes (`class cursor`)
  lingxia api pick a file            words: the best matches in both APIs
  lingxia api lx.nav.go --json       the catalogue entries as JSON

Reads @lingxia/logic and @lingxia/view from the project's node_modules, else
the copies this CLI carries, and names the version it answered from. A web
global (fetch) says so. A miss exits 1 and names a name Logic lacks, or the
nearest names.")]
    Api {
        /// `lx.network.download`, `download`, `DownloadOptions`, `textarea`, `useLocal`, or words
        query: Vec<String>,

        /// Print the matching catalogue entries as JSON
        #[arg(long)]
        json: bool,
    },

    /// Find and read the UI parts your dependencies' catalogues declare, or write a whole page
    /// from a pattern
    #[command(
        after_long_help = "`search` and `info` read the catalogues of the project's direct npm \
dependencies that declare `lingxia.catalog` in their package.json; `patterns` and `scaffold` \
need none.\n\n\
Exit status: 0 found, 1 nothing matched, 2 no dependency declares a catalogue.\n\
Data goes to stdout; messages go to stderr."
    )]
    Ui {
        #[command(subcommand)]
        action: commands::ui::UiAction,
    },

    /// The agent skill this CLI carries
    Skill {
        #[command(subcommand)]
        action: SkillAction,
    },

    /// Update the CLI, and inside a project offer to upgrade pins and SDKs
    Upgrade {
        /// Report what is available and exit without installing anything
        #[arg(long)]
        check: bool,

        /// Install this CLI version instead of the newest one, downgrade included
        #[arg(long, value_name = "VERSION")]
        version: Option<String>,

        /// Upgrade project pins and SDKs without prompting
        #[arg(short = 'y', long)]
        yes: bool,
        /// Update only lingxia; skip lxdev, Runner, and project changes.
        #[arg(long)]
        cli_only: bool,
    },

    /// Record the LingXia source this project builds against (lingxia.lock):
    /// a release tag, a branch, or a commit of the official repo or a fork;
    /// or build a local checkout without touching the lock
    Pin {
        /// Tag, branch, or full commit (default: the lock's ref, else this
        /// CLI's release); or a path (./, ../, /, ~) to a local LingXia
        /// checkout, kept in the untracked .lingxia/source.local
        #[arg(value_name = "REF|PATH")]
        reference: Option<String>,
        /// Git URL of the LingXia source, e.g. a fork (default: the lock's,
        /// else the official repository)
        #[arg(long)]
        git: Option<String>,
        /// Change nothing; exit 1 when the project drifted from the lock
        #[arg(long, conflicts_with_all = ["reference", "git"])]
        check: bool,
        /// Stop building the local checkout; builds use the lock again
        #[arg(long, conflicts_with_all = ["reference", "git", "check"])]
        no_local: bool,
    },

    /// Show LingXia CLI version information
    Version {
        /// Print build, host, toolchain, and LingXia component versions
        #[arg(long)]
        verbose: bool,

        /// Machine-readable JSON output
        #[arg(long)]
        json: bool,
    },

    /// Print the directory of the CLI the current directory's .lingxia-version pins, installing
    /// it first; print nothing when this CLI is the one. `lxdev` asks before it delegates.
    #[command(name = "__pinned-cli", hide = true)]
    PinnedCli,

    /// Write this binary's agent skill over the installed copy. Run through a
    /// newly installed binary, the only process that carries the new skill.
    #[command(name = "__sync-skill", hide = true)]
    SyncSkill {
        /// Write a copy where none exists (`upgrade`); otherwise only an
        /// existing copy or skills root is reconciled (auto-update).
        #[arg(long)]
        create: bool,
    },

    /// Fetch the named templates. Started detached by any command that finds
    /// one due, so nobody waits for git. Name kept in step with
    /// `template_provider`.
    #[command(name = "__refresh-templates", hide = true)]
    RefreshTemplates { slugs: Vec<String> },

    /// Per-user dev-session broker (started on demand by `lingxia dev`/`lxdev`)
    #[command(hide = true, name = "dev-broker")]
    DevBroker,

    /// Activate a process window from the signed-in Windows desktop session.
    #[cfg(target_os = "windows")]
    #[command(hide = true, name = "dev-focus-window")]
    DevFocusWindow {
        executable: String,
        excluded_pids: String,
        /// The file the launch script records its progress in.
        state: String,
    },

    /// Write the files a build derives, without building (`.lingxia/types` for a fresh checkout or CI)
    Gen {
        #[command(subcommand)]
        command: GenCommand,
    },
}

#[derive(clap::Args)]
pub(crate) struct PublishArgs {
    /// Bearer token for authentication. Falls back to
    /// `LINGXIA_PUBLISH_TOKEN`, then the LingXia credential wallet.
    #[arg(long)]
    pub token: Option<String>,

    /// Host package from `lingxia package` (Android APK, macOS/Windows update
    /// zip), or the `dist/<platform>` directory it wrote. Omit to build and
    /// publish the lxapp or lxplugin in this directory.
    pub package: Option<String>,

    /// Resolve and verify the host package, print its path, upload nothing
    #[arg(long)]
    pub dry_run: bool,

    /// Upload server URL. Defaults to the server saved by
    /// `lingxia account login lingxia --server`
    #[arg(long)]
    pub lingxia_server: Option<String>,

    /// Env for the publish token and server default: `dev` | `prod`.
    /// Defaults to `dev` for lxapp/lxplugin; a host package publishes to the
    /// env it was built for.
    #[arg(long = "env", value_parser = ["dev", "prod"])]
    pub env: Option<String>,

    /// Lxapp publish channel: `release` | `draft`.
    /// Defaults to `release`, independent of `--env`.
    #[arg(long = "channel", value_parser = ["release", "draft"])]
    pub channel: Option<String>,

    /// LxApp progress output mode
    #[arg(long, value_parser = ["task", "plain"])]
    pub progress: Option<String>,

    /// Ed25519 seed for prod update signatures (base64url, no padding).
    /// Also reads `LINGXIA_UPDATE_SIGNING_KEY`. Prefer the environment variable.
    #[arg(long, env = "LINGXIA_UPDATE_SIGNING_KEY", hide_env_values = true)]
    pub update_signing_key: Option<String>,
}

#[derive(Subcommand)]
pub(crate) enum I18nCommand {
    /// Declare a language and start its empty catalogue; `lingxia dev` shows the
    /// source text for each key until it is translated, and `lingxia check` lists what is left
    Add {
        /// The BCP 47 tag, e.g. `ar-EG`
        tag: String,
        /// The lxapp directory (default: the current one)
        dir: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
pub(crate) enum GenCommand {
    // `i18n` and `icons` build the framework's own SDK resources; CI and the
    // Runner scripts call them, an lxapp never does.
    /// Generate the framework's i18n resources
    #[command(hide = true)]
    I18n(r#gen::i18n::I18nConfig),
    /// Convert the framework's icons to platform resources
    #[command(hide = true)]
    Icons(r#gen::icons::IconsConfig),
    /// Write what a build writes under .lingxia: an lxapp's theme tokens and page types, a host's lingxia.yaml schema
    Types(r#gen::types::TypesConfig),
}

#[derive(Subcommand)]
pub(crate) enum AccountAction {
    /// Add or refresh credentials for a provider
    Login {
        #[command(subcommand)]
        provider: Box<AuthLoginProvider>,
    },
    /// Remove stored credentials for a provider
    Logout {
        #[command(subcommand)]
        provider: AuthLogoutProvider,
    },
    /// Show credential status (project view inside a project)
    Status {
        /// Machine-readable output
        #[arg(long)]
        json: bool,
    },
    /// Drop this checkout's automatic credential selection for a channel
    Forget {
        /// Channel to re-resolve next time
        #[arg(short = 'p', long, value_enum)]
        platform: commands::store::StorePlatform,
    },
    /// List an account's resources: teams, certificates, App IDs, devices, profiles
    List {
        #[command(subcommand)]
        provider: commands::ds::DsPlatform,
    },
}

#[derive(Subcommand)]
pub(crate) enum AuthLoginProvider {
    /// Apple Developer credentials (ASC key, Apple ID, Developer ID cert, or
    /// App-specific password)
    Apple {
        /// Apple ID (email) for --mode password or app-password
        #[arg(short, long)]
        username: Option<String>,

        /// Apple ID password, or the App-specific password for --mode
        /// app-password (will prompt if not provided)
        #[arg(short, long)]
        password: Option<String>,

        /// Authentication mode
        #[arg(short = 'm', long, value_parser = ["key", "password", "developer-id", "app-password"])]
        mode: Option<String>,

        /// App Store Connect API Key ID (for --mode key)
        #[arg(long)]
        key_id: Option<String>,

        /// App Store Connect issuer ID (for --mode key)
        #[arg(long)]
        issuer_id: Option<String>,

        /// Path to App Store Connect private key (.p8) (for --mode key)
        #[arg(long)]
        private_key_path: Option<String>,

        /// Apple Developer Team ID
        #[arg(long)]
        team_id: Option<String>,

        /// Path to a Developer ID Application .p12 (for --mode developer-id)
        #[arg(long)]
        p12: Option<String>,

        /// Password of the .p12 (for --mode developer-id; prompts if omitted)
        #[arg(long)]
        p12_password: Option<String>,

        /// codesign identity name (for --mode developer-id; auto-detected if omitted)
        #[arg(long)]
        identity: Option<String>,

        /// Replace existing credentials without interactive confirmation
        #[arg(short = 'y', long)]
        yes: bool,
    },
    /// Harmony AGC Connect API credentials
    Harmony {
        /// Authentication mode: api
        #[arg(short = 'm', long, value_parser = ["api"])]
        mode: Option<String>,

        /// API mode client ID
        #[arg(long)]
        client_id: Option<String>,

        /// API mode client secret
        #[arg(long)]
        client_secret: Option<String>,

        /// Replace existing credentials without interactive confirmation
        #[arg(short = 'y', long)]
        yes: bool,
    },
    /// Google Play Developer API service account
    Googleplay {
        /// Path to the service-account JSON key file
        #[arg(long)]
        service_account_json: Option<String>,

        /// Replace existing credentials without interactive confirmation
        #[arg(short = 'y', long)]
        yes: bool,
    },
    /// Xiaomi GetApps open-platform credentials
    Xiaomi {
        #[arg(long)]
        client_id: Option<String>,
        #[arg(long)]
        client_secret: Option<String>,
        /// Replace existing credentials without interactive confirmation
        #[arg(short = 'y', long)]
        yes: bool,
    },
    /// OPPO open-platform credentials
    Oppo {
        #[arg(long)]
        client_id: Option<String>,
        #[arg(long)]
        client_secret: Option<String>,
        /// Replace existing credentials without interactive confirmation
        #[arg(short = 'y', long)]
        yes: bool,
    },
    /// Honor Developer open-platform credentials
    Honor {
        #[arg(long)]
        client_id: Option<String>,
        #[arg(long)]
        client_secret: Option<String>,
        /// Replace existing credentials without interactive confirmation
        #[arg(short = 'y', long)]
        yes: bool,
    },
    /// Microsoft Store (Partner Center) Azure AD credentials
    Windows {
        #[arg(long)]
        tenant: Option<String>,
        #[arg(long)]
        client_id: Option<String>,
        #[arg(long)]
        client_secret: Option<String>,
        #[arg(long)]
        seller_id: Option<String>,
        /// Replace existing credentials without interactive confirmation
        #[arg(short = 'y', long)]
        yes: bool,
    },
    /// LingXia service credentials (publish token keyed by server URL + env)
    Lingxia {
        /// Server URL (defaults to the project / machine-wide server for --env)
        #[arg(long)]
        server: Option<String>,

        /// Bearer token to save (prompted when omitted)
        #[arg(long)]
        token: Option<String>,

        /// Host env this token is for: `dev` | `prod`.
        #[arg(long = "env", value_parser = ["dev", "prod"])]
        env: Option<String>,
    },
}

#[derive(Subcommand)]
pub(crate) enum AuthLogoutProvider {
    /// Remove Apple credentials for one team
    Apple {
        /// Team ID to remove (prompted when several are stored)
        #[arg(long)]
        team_id: Option<String>,
    },
    /// Remove Harmony AGC credentials for one identity
    Harmony {
        /// AGC client ID to remove (prompted when several are stored)
        #[arg(long)]
        client_id: Option<String>,
    },
    /// Remove Google Play credentials
    Googleplay {
        /// Identity to remove (prompted when several are stored)
        #[arg(long)]
        identity: Option<String>,
    },
    /// Remove Xiaomi credentials
    Xiaomi {
        #[arg(long)]
        identity: Option<String>,
    },
    /// Remove OPPO credentials
    Oppo {
        #[arg(long)]
        identity: Option<String>,
    },
    /// Remove Honor credentials
    Honor {
        #[arg(long)]
        identity: Option<String>,
    },
    /// Remove Microsoft Store credentials
    Windows {
        #[arg(long)]
        identity: Option<String>,
    },
    /// Remove LingXia service credentials for a server + env
    Lingxia {
        /// Server URL (defaults to the project / machine-wide server for --env)
        #[arg(long)]
        server: Option<String>,

        /// Host env: `dev` | `prod`.
        #[arg(long = "env", value_parser = ["dev", "prod"])]
        env: Option<String>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn clap_command_tree_has_no_flag_conflicts() {
        Cli::command().debug_assert();
    }

    #[test]
    fn global_cwd_flag_parses_before_or_after_subcommands_without_conflicting_with_doctor_project()
    {
        let before = Cli::try_parse_from(["lingxia", "-C", "apps/demo", "build", "--release"])
            .expect("global -C before subcommand");
        assert_eq!(
            before.cwd.as_deref(),
            Some(std::path::Path::new("apps/demo"))
        );

        let after = Cli::try_parse_from(["lingxia", "doctor", "--project", "--cwd", "apps/demo"])
            .expect("global --cwd alongside doctor --project");
        assert_eq!(
            after.cwd.as_deref(),
            Some(std::path::Path::new("apps/demo"))
        );
        let Commands::Doctor { project, .. } = after.command else {
            panic!("expected doctor command");
        };
        assert!(project);

        // Arguments after `--` in `new` belong to template_args, not global `-C`.
        let templ = Cli::try_parse_from(["lingxia", "new", "demo", "--", "-C", "custom"]).unwrap();
        assert!(templ.cwd.is_none());
        let Commands::New { template_args, .. } = templ.command else {
            panic!("expected new command");
        };
        assert_eq!(template_args, vec!["-C", "custom"]);

        let raw = vec![
            "lingxia".to_string(),
            "-C".to_string(),
            "apps/demo".to_string(),
            "future-cmd".to_string(),
            "--flag".to_string(),
        ];
        let (dir, stripped) = peek_cwd_arg(&raw).expect("peek -C");
        assert_eq!(dir, PathBuf::from("apps/demo"));
        assert_eq!(stripped, vec!["lingxia", "future-cmd", "--flag"]);
    }

    #[test]
    fn every_cwd_spelling_is_stripped_but_nothing_after_double_dash() {
        let args = |list: &[&str]| list.iter().map(|arg| arg.to_string()).collect::<Vec<_>>();
        assert_eq!(
            strip_cwd_args(&args(&[
                "lingxia",
                "-Ca",
                "build",
                "--cwd=b",
                "--cwd",
                "c",
                "-C",
                "d",
                "--release",
                "--",
                "-C",
                "kept",
            ])),
            args(&["lingxia", "build", "--release", "--", "-C", "kept"])
        );
    }

    #[test]
    fn lingxia_credentials_are_named_for_the_provider_not_the_publish_action() {
        let cli = Cli::try_parse_from([
            "lingxia",
            "account",
            "login",
            "lingxia",
            "--server",
            "https://api.lingxia.app",
            "--token",
            "token",
            "--env",
            "prod",
        ])
        .unwrap();
        let Commands::Account {
            action: AccountAction::Login {
                provider: login_provider,
            },
        } = cli.command
        else {
            panic!("expected LingXia credential login");
        };
        assert!(matches!(*login_provider, AuthLoginProvider::Lingxia { .. }));

        assert!(Cli::try_parse_from(["lingxia", "account", "logout", "lingxia"]).is_ok());
        assert!(Cli::try_parse_from(["lingxia", "account", "login", "publish"]).is_err());
        assert!(Cli::try_parse_from(["lingxia", "account", "logout", "publish"]).is_err());
    }

    #[test]
    fn publish_accepts_update_signing_key() {
        let cli = Cli::try_parse_from([
            "lingxia",
            "publish",
            "--update-signing-key",
            "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc",
        ])
        .unwrap();
        let Commands::Publish { args } = cli.command else {
            panic!("expected publish");
        };
        assert_eq!(
            args.update_signing_key.as_deref(),
            Some("BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc")
        );
        assert!(
            Cli::try_parse_from([
                "lingxia",
                "publish",
                "--update-signing-key-file",
                "/tmp/update.key",
            ])
            .is_err()
        );
    }

    #[test]
    fn publish_help_does_not_print_the_signing_key() {
        let mut cmd = Cli::command();
        let publish = cmd.find_subcommand_mut("publish").unwrap();
        let key = publish
            .get_arguments()
            .find(|arg| arg.get_id() == "update_signing_key")
            .unwrap();
        assert_eq!(
            key.get_env().and_then(|env| env.to_str()),
            Some("LINGXIA_UPDATE_SIGNING_KEY")
        );
        assert!(key.is_hide_env_values_set());
    }

    #[test]
    fn new_accepts_git_opt_out() {
        let cli = Cli::try_parse_from(["lingxia", "new", "demo", "--no-git"]).unwrap();
        let Commands::New { no_git, .. } = cli.command else {
            panic!("expected new command");
        };
        assert!(no_git);
    }

    #[test]
    fn new_accepts_native_main_and_control() {
        let cli = Cli::try_parse_from([
            "lingxia",
            "new",
            "demo",
            "--main",
            "terminal",
            "--control",
            "native",
        ])
        .unwrap();
        let Commands::New { main, control, .. } = cli.command else {
            panic!("expected new command");
        };
        assert_eq!(main.as_deref(), Some("terminal"));
        assert_eq!(control.as_deref(), Some("native"));
    }

    #[test]
    fn new_takes_the_framework_and_app_service_without_prompts() {
        let cli = Cli::try_parse_from([
            "lingxia",
            "new",
            "demo",
            "--framework",
            "react",
            "--no-app-service",
        ])
        .unwrap();
        let Commands::New {
            framework,
            no_app_service,
            ..
        } = cli.command
        else {
            panic!("expected new command");
        };
        assert_eq!(framework.as_deref(), Some("react"));
        assert!(no_app_service);
        assert!(Cli::try_parse_from(["lingxia", "new", "demo", "--framework", "vue"]).is_err());
    }

    #[test]
    fn dev_background_bootstrap_remains_available() {
        let cli = Cli::try_parse_from(["lingxia", "dev", "--background"]).unwrap();
        let Commands::Dev { dev_options } = cli.command else {
            panic!("expected dev command");
        };
        assert!(dev_options.background);
    }

    #[test]
    fn dev_accepts_lxapp_path_or_web_url_target() {
        for target in ["../my-lxapp", "http://127.0.0.1:5173"] {
            let cli = Cli::try_parse_from(["lingxia", "dev", target]).unwrap();
            let Commands::Dev { dev_options } = cli.command else {
                panic!("expected dev command");
            };
            assert_eq!(dev_options.target.as_deref(), Some(target));
            assert!(dev_options.action.is_none());
        }
    }

    #[test]
    fn dev_web_target_accepts_headless_mode() {
        let cli = Cli::try_parse_from([
            "lingxia",
            "dev",
            "http://127.0.0.1:5173",
            "--headless",
            "--background",
        ])
        .unwrap();
        let Commands::Dev { dev_options } = cli.command else {
            panic!("expected dev command");
        };
        assert!(dev_options.headless);
        assert!(dev_options.background);
    }

    #[test]
    fn one_lifecycle_dev_starts_and_stops_and_nothing_else_does() {
        // `status` is no action: it reads as a TARGET directory like any other.
        let cli = Cli::try_parse_from(["lingxia", "dev", "status"]).unwrap();
        let Commands::Dev { dev_options } = cli.command else {
            panic!("expected dev command");
        };
        assert!(dev_options.action.is_none());
        assert_eq!(dev_options.target.as_deref(), Some("status"));
        let cli = Cli::try_parse_from(["lingxia", "dev", "--background", "--json"]).unwrap();
        let Commands::Dev { dev_options } = cli.command else {
            panic!("expected dev command");
        };
        assert!(dev_options.background && dev_options.json);
        // `--json` describes the ready session, so only with `--background`.
        assert!(Cli::try_parse_from(["lingxia", "dev", "--json"]).is_err());
        assert!(Cli::try_parse_from(["lingxia", "dev", "--fresh"]).is_err());
        let cli = Cli::try_parse_from(["lingxia", "dev", "--background", "--fresh"]).unwrap();
        let Commands::Dev { dev_options } = cli.command else {
            panic!("expected dev command");
        };
        assert!(dev_options.fresh);
        let cli = Cli::try_parse_from(["lingxia", "dev", "stop"]).unwrap();
        let Commands::Dev { dev_options } = cli.command else {
            panic!("expected dev command");
        };
        assert!(matches!(
            dev_options.action,
            Some(DevAction::Stop { session: None })
        ));
    }

    #[test]
    fn help_says_what_each_lifecycle_command_gives() {
        let cli = Cli::command();
        let dev = cli.find_subcommand("dev").unwrap();
        assert_eq!(
            dev.get_about().unwrap().to_string(),
            "Run the app and follow code changes (--background: return once the session is ready)"
        );
        assert_eq!(
            dev.find_subcommand("stop")
                .unwrap()
                .get_about()
                .unwrap()
                .to_string(),
            "End a session (a no-op when none is running)"
        );
        assert_eq!(
            dev.find_subcommand("pair")
                .unwrap()
                .get_about()
                .unwrap()
                .to_string(),
            "Pair a mobile device wirelessly (enter the 6-digit PIN shown on the phone)"
        );
        assert_eq!(
            dev.find_subcommand("devices")
                .unwrap()
                .get_about()
                .unwrap()
                .to_string(),
            "List paired mobile dev devices, or revoke one with --unpair"
        );
        let names: Vec<&str> = dev.get_subcommands().map(|c| c.get_name()).collect();
        assert_eq!(names, ["stop", "pair", "devices"]);
        let mut help = Vec::new();
        Cli::command().write_help(&mut help).unwrap();
        let help = String::from_utf8(help).unwrap();
        assert!(help.contains("with `lxdev`"), "{help}");
        // The story reads start to finish: create, run, ship.
        let visible: Vec<&str> = cli
            .get_subcommands()
            .filter(|c| !c.is_hide_set())
            .map(|c| c.get_name())
            .collect();
        assert_eq!(
            &visible[..6],
            ["new", "template", "dev", "build", "package", "publish"]
        );
    }

    #[test]
    fn dev_accepts_a_session_name_and_doctor_a_project_check() {
        let cli =
            Cli::try_parse_from(["lingxia", "dev", "--background", "--name", "demo"]).unwrap();
        let Commands::Dev { dev_options } = cli.command else {
            panic!("expected dev command");
        };
        assert_eq!(dev_options.name.as_deref(), Some("demo"));
        assert!(Cli::try_parse_from(["lingxia", "doctor", "--project"]).is_ok());
        assert!(Cli::try_parse_from(["lingxia", "doctor", "--project", "-p", "ios"]).is_err());
    }

    #[test]
    fn dev_pair_and_devices_parse() {
        let cli =
            Cli::try_parse_from(["lingxia", "dev", "-p", "android", "--no-build", "--release"])
                .unwrap();
        let Commands::Dev { dev_options } = cli.command else {
            panic!("expected dev command");
        };
        assert_eq!(dev_options.platform.as_deref(), Some("android"));
        assert!(dev_options.no_build);
        assert!(dev_options.build_options.release);
        assert!(Cli::try_parse_from(["lingxia", "dev", "--installed"]).is_err());
        assert!(Cli::try_parse_from(["lingxia", "dev", "--pair"]).is_err());
        assert!(Cli::try_parse_from(["lingxia", "dev", "listen", "--port", "39000"]).is_err());
        let pair_cmd = Cli::try_parse_from(["lingxia", "dev", "pair", "-p", "harmony"]).unwrap();
        let Commands::Dev { dev_options } = pair_cmd.command else {
            panic!("expected dev command");
        };
        assert!(matches!(
            dev_options.action,
            Some(DevAction::Pair { platform: Some(ref p) }) if p == "harmony"
        ));
        let dev_list =
            Cli::try_parse_from(["lingxia", "dev", "devices", "--unpair", "Pixel"]).unwrap();
        let Commands::Dev { dev_options } = dev_list.command else {
            panic!("expected dev command");
        };
        assert!(matches!(
            dev_options.action,
            Some(DevAction::Devices { unpair: Some(ref s) }) if s == "Pixel"
        ));
    }

    #[test]
    fn dev_stop_rejects_leaked_global_flags_and_account_commands_parse() {
        assert!(Cli::try_parse_from(["lingxia", "dev", "stop", "--background"]).is_err());
        assert!(Cli::try_parse_from(["lingxia", "dev", "stop", "--name", "demo"]).is_err());
        assert!(Cli::try_parse_from(["lingxia", "account", "forget", "-p", "windows"]).is_ok());
        assert!(Cli::try_parse_from(["lingxia", "account", "list", "apple", "teams"]).is_ok());
        assert!(Cli::try_parse_from(["lingxia", "account", "list", "harmony", "profiles"]).is_ok());
        assert!(
            Cli::try_parse_from([
                "lingxia",
                "icon",
                "a.png",
                "--preview",
                "-o",
                "out.ico",
                "-y"
            ])
            .is_ok()
        );
        assert!(Cli::try_parse_from(["lingxia", "icon", "a.png", "--check"]).is_err());
        assert!(Cli::try_parse_from(["lingxia", "device", "list", "--json"]).is_ok());
        assert!(Cli::try_parse_from(["lingxia", "device", "install", "-p", "ios"]).is_ok());
        assert!(Cli::try_parse_from(["lingxia", "device", "uninstall", "-p", "android"]).is_ok());
        assert!(Cli::try_parse_from(["lingxia", "device", "launch", "--restart"]).is_ok());
        assert!(Cli::try_parse_from(["lingxia", "devices"]).is_err());
        assert!(Cli::try_parse_from(["lingxia", "install"]).is_err());
        assert!(Cli::try_parse_from(["lingxia", "uninstall"]).is_err());
        assert!(Cli::try_parse_from(["lingxia", "launch"]).is_err());
        assert!(Cli::try_parse_from(["lingxia", "package", "-p", "windows", "--msix"]).is_err());
        assert!(Cli::try_parse_from(["lingxia", "doctor", "--json"]).is_ok());
        assert!(Cli::try_parse_from(["lingxia", "doctor", "--project", "--json"]).is_ok());
        assert!(Cli::try_parse_from(["lingxia", "check", "--json"]).is_ok());
        assert!(Cli::try_parse_from(["lingxia", "version", "--verbose", "--json"]).is_ok());

        // Every visible subcommand must appear in the after_help command groups.
        let cmd = Cli::command();
        let after = cmd.get_after_help().unwrap().to_string();
        for sub in cmd.get_subcommands().filter(|c| !c.is_hide_set()) {
            let name = sub.get_name();
            assert!(
                after.contains(name),
                "visible command `{name}` missing from after_help groups:\n{after}"
            );
        }
    }

    #[test]
    fn dev_session_and_no_open_parse() {
        let cli =
            Cli::try_parse_from(["lingxia", "dev", "--session", "mark-win", "--no-open"]).unwrap();
        let Commands::Dev { dev_options } = cli.command else {
            panic!("expected dev command");
        };
        assert_eq!(dev_options.session.as_deref(), Some("mark-win"));
        assert!(dev_options.no_open);
    }

    #[test]
    fn dev_stop_has_one_guaranteed_mode() {
        let cli = Cli::try_parse_from(["lingxia", "dev", "stop", "windows"]).unwrap();
        let Commands::Dev { dev_options } = cli.command else {
            panic!("expected dev command");
        };
        let Some(DevAction::Stop { session }) = dev_options.action else {
            panic!("expected stop action");
        };
        assert_eq!(session.as_deref(), Some("windows"));
        assert!(Cli::try_parse_from(["lingxia", "dev", "stop", "--force"]).is_err());
    }

    #[test]
    fn build_accepts_platform_specific_target_options() {
        let cli = Cli::try_parse_from([
            "lingxia",
            "build",
            "--platform",
            "android,macos",
            "--android-abis",
            "all",
            "--macos-arch",
            "arm64",
        ])
        .unwrap();
        let Commands::Build {
            platform_options, ..
        } = cli.command
        else {
            panic!("expected build command");
        };
        assert_eq!(platform_options.android_abis, vec!["all"]);
        assert_eq!(platform_options.macos_arch.as_deref(), Some("arm64"));
    }

    #[test]
    fn dev_does_not_accept_distribution_target_options() {
        assert!(Cli::try_parse_from(["lingxia", "dev", "--android-abis", "all"]).is_err());
        assert!(Cli::try_parse_from(["lingxia", "dev", "--macos-arch", "arm64"]).is_err());
    }

    #[test]
    fn package_accepts_multiple_windows_formats() {
        use crate::platform::windows::distribution::WindowsPackageFormat::*;
        let cli = Cli::try_parse_from([
            "lingxia",
            "package",
            "-p",
            "windows",
            "--format",
            "nsis,portable",
            "--format",
            "zip",
        ])
        .unwrap();
        let Commands::Package {
            package_options, ..
        } = cli.command
        else {
            panic!("expected package");
        };
        assert_eq!(package_options.formats, [Nsis, Portable, Zip]);
        assert!(Cli::try_parse_from(["lingxia", "package", "--format", "exe"]).is_err());
    }

    #[test]
    fn version_command_accepts_verbose_flag() {
        let cli = Cli::try_parse_from(["lingxia", "version", "--verbose"]).unwrap();
        let Commands::Version { verbose, .. } = cli.command else {
            panic!("expected version command");
        };
        assert!(verbose);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn internal_focus_command_accepts_launch_identity() {
        let cli = Cli::try_parse_from([
            "lingxia",
            "dev-focus-window",
            r"C:\Apps\Demo.exe",
            "123,456",
            r"C:\state\launch-1.state",
        ])
        .unwrap();
        let Commands::DevFocusWindow {
            executable,
            excluded_pids,
            state,
        } = cli.command
        else {
            panic!("expected dev-focus-window command");
        };
        assert_eq!(executable, r"C:\Apps\Demo.exe");
        assert_eq!(excluded_pids, "123,456");
        assert_eq!(state, r"C:\state\launch-1.state");
    }
}
