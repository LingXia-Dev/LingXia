use anyhow::Result;
use clap::{Parser, Subcommand, error::ErrorKind};

mod appicon;
mod binding;
mod build_prepare;
mod cli_config;
mod commands;
mod compat;
mod config;
mod dist_manifest;
mod embedded_js_digest;
// `gen` is a reserved keyword in Rust 2024 — escape it so the module name
// stays aligned with the user-facing `lingxia gen …` subcommand.
mod r#gen;
mod github;
#[path = "assets.rs"]
mod host_assets;
mod host_identity;
mod host_migration;
mod http_client;
mod i18n;
mod lxapp;
mod native_features;
mod npm;
mod path_completion;
mod permission_cache;
mod pin;
mod platform;
mod product_i18n;
mod resolver;
mod runner_cache;
mod runtime;
mod sdk_cache;
mod sdk_text;
mod splash;
mod state_root;
mod theme;
mod update;
mod versions;
mod wallet;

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
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

/// Common build options shared between Build and Dev commands.
#[derive(clap::Args, Clone)]
struct BuildOptions {
    /// Release build (debug is the default)
    #[arg(long)]
    release: bool,

    /// LxApp progress output mode
    #[arg(long, value_parser = ["task", "plain"])]
    progress: Option<String>,

    /// Host deployment environment (`dev` | `prod`). Independent from
    /// `--release` (compiler profile) and from `--channel` (lxapp publish line).
    /// `build`/`dev` default to `dev`; `package` defaults to `prod`.
    #[arg(long = "env", value_parser = ["dev", "prod"])]
    env_version: Option<String>,

    /// Extra Cargo feature(s) for the native Rust library. Can be repeated or
    /// comma-separated; also reads LINGXIA_NATIVE_FEATURES.
    #[arg(
        long = "native-feature",
        alias = "native-features",
        value_delimiter = ',',
        env = "LINGXIA_NATIVE_FEATURES"
    )]
    native_features: Vec<String>,

    /// Build with an optional private provider crate (e.g. `cloud`). Repeatable
    /// or comma-separated; also reads LINGXIA_WITH_PROVIDERS. The provider crate
    /// is injected only for this build, never committed. See --provider-path.
    #[arg(
        long = "with-provider",
        value_delimiter = ',',
        env = "LINGXIA_WITH_PROVIDERS"
    )]
    with_provider: Vec<String>,

    /// Local checkout path for the provider crate (used with --with-provider).
    /// Falls back to LINGXIA_PROVIDER_<NAME>_PATH / _GIT env when omitted.
    #[arg(long = "provider-path")]
    provider_path: Option<String>,
}

/// Platform-specific target overrides for distributable builds.
#[derive(clap::Args, Clone)]
struct PlatformBuildOptions {
    /// Android ABIs (comma-separated). Default: arm64-v8a. Use `all` for arm32 + arm64.
    #[arg(
        long = "android-abis",
        value_delimiter = ',',
        long_help = "Android ABIs (comma-separated).\n\nDefault: arm64-v8a.\nUse `--android-abis all` to build both arm32 and arm64.\n\nSupported values:\n  - all\n  - arm64-v8a\n  - armeabi-v7a"
    )]
    android_abis: Vec<String>,

    /// macOS architecture: arm64, x86_64, or universal. Packaging defaults to
    /// `macos.arch` (arm64); other builds to the host architecture
    #[arg(long, value_parser = ["arm64", "x86_64", "universal"])]
    macos_arch: Option<String>,
}

#[derive(clap::Args, Clone)]
struct DevOptions {
    /// LxApp directory or http(s) URL to launch in the local desktop Runner.
    /// Defaults to the current directory.
    #[arg(value_name = "TARGET")]
    target: Option<String>,

    #[command(flatten)]
    build_options: BuildOptions,

    /// Target platform (android, ios, macos, harmony, windows), or `runner`
    /// for an lxapp in the desktop Runner. Auto-detected if not specified.
    #[arg(short = 'p', long)]
    platform: Option<String>,

    /// Device ID (required if multiple devices connected)
    #[arg(short = 'd', long)]
    device: Option<String>,

    /// Reinstall app by uninstalling existing one first (best effort)
    #[arg(long)]
    reinstall: bool,

    /// Run the host app already installed on the phone: no native build or install. The
    /// lxapps still build from this tree and the app reloads them when it connects. Refused
    /// when the app is not installed, or its View cannot render the lxapps' GPU pages
    #[arg(long)]
    installed: bool,

    /// With `--installed`, and implying it: do not launch the app either. The session waits
    /// for the app to connect when someone opens it
    #[arg(long)]
    no_launch: bool,

    /// Hide the desktop Runner window; only for an http(s) URL TARGET
    #[arg(long)]
    headless: bool,

    /// Return once the session is ready and leave it running (scripts, CI).
    /// A ready session of this project started the same way (target,
    /// --release, --env, --device, --mock, --name) is reused. If a new one
    /// fails or is not ready in time, what it started is stopped and the
    /// command fails with the end of its log
    #[arg(long)]
    background: bool,

    /// With --background: print the ready session as JSON
    #[arg(long, requires = "background")]
    json: bool,

    /// With --background: start a new session even when a matching one is ready
    #[arg(long, requires = "background")]
    fresh: bool,

    /// Name the session: `lxdev --session NAME` and `lingxia dev stop NAME`
    /// select it by name, and printed hints use it
    #[arg(long, value_name = "NAME")]
    name: Option<String>,

    /// Answer every call with mocks (`all`) or the real backend (`none`)
    /// for this session, from its first request, over mocks/config.json
    #[arg(long, value_name = "all|none", value_parser = ["all", "none"])]
    mock: Option<String>,

    #[command(subcommand)]
    action: Option<DevAction>,
}

#[derive(Subcommand, Clone)]
enum DevAction {
    /// End a session (a no-op when none is running)
    Stop {
        /// Which session: its name (`lingxia dev --name`, from any
        /// directory), or one of this project's by target (macos, android, …),
        /// TARGET@<project-dir>, or id prefix. Omit it when only one is running
        session: Option<String>,
    },
    /// Develop this lxapp on a device whose host app is already installed.
    ///
    /// Run it in an lxapp directory (`lxapp.json`, no `lingxia.yaml`). The
    /// session builds the lxapp, opens it once, and rebuilds and reloads it
    /// on save until this command exits. Nothing is built, installed, or
    /// launched for the host.
    #[command(after_help = "Examples:\n  \
        lingxia dev listen -p ios --port 39231   be the session the app dials\n  \
        lingxia dev listen                       join a running host session")]
    Listen {
        /// Target platform (android, ios, macos, harmony, windows). Auto-detected if omitted.
        #[arg(short = 'p', long)]
        platform: Option<String>,
        /// Device ID (required if multiple devices connected)
        #[arg(short = 'd', long)]
        device: Option<String>,
        /// Release build of the lxapp (debug is the default)
        #[arg(long)]
        release: bool,
        /// Name the session: `lxdev --session NAME` and `lingxia dev stop NAME` select it by name
        #[arg(long, value_name = "NAME")]
        name: Option<String>,
        /// The port on the host app's dev tab. This command is then the
        /// session that app dials; `-p` says how it gets here. Omit it to
        /// attach to a `lingxia dev` session that is already running.
        #[arg(long)]
        port: Option<u16>,
        /// Running host session to attach to, when more than one is running
        /// (without `--port`). A name, target, TARGET@<project-dir>,
        /// ordinal, or id prefix.
        #[arg(long)]
        session: Option<String>,
        /// Build and watch the lxapp without opening it or bringing the app
        /// forward. Saves rebuild it; open it from the app.
        #[arg(long)]
        no_open: bool,
    },
}

#[derive(Subcommand)]
enum SkillAction {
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
enum DeviceAction {
    /// List connected devices
    List {
        /// Target platform (android, ios, harmony, windows). Auto-detected if not specified.
        #[arg(short = 'p', long)]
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
        #[arg(short = 'p', long)]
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
        #[arg(short = 'p', long)]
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
        #[arg(short = 'p', long)]
        platform: Option<String>,

        /// Restart the app by terminating an existing instance before launch (best effort)
        #[arg(long)]
        restart: bool,
    },
}

#[derive(Subcommand)]
enum TemplateAction {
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
enum Commands {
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
            long_help = "Platforms to build (comma-separated).\n\nSupported values:\n  - android\n  - ios\n  - macos (aliases: mac, osx, macosx)\n  - harmony (alias: harmonyos)\n  - windows"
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
            long_help = "Platforms to package (comma-separated).\n\nSupported values:\n  - android\n  - ios\n  - macos (aliases: mac, osx, macosx)\n  - harmony (alias: harmonyos)\n  - windows"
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
        dir: Option<std::path::PathBuf>,

        /// Machine-readable JSON output
        #[arg(long)]
        json: bool,
    },

    /// An lxapp's message catalogues
    I18n {
        #[command(subcommand)]
        command: I18nCommand,
    },

    /// An lxapp's theme: start one, check its contrast, preview it, write its tokens
    Theme {
        #[command(subcommand)]
        command: theme::ThemeCommand,
    },

    /// Remove generated build artifacts
    Clean,

    /// Generate or update app icons
    Icon {
        /// Path to app icon (PNG, recommended 1024x1024)
        icon_path: String,

        /// Target platform (if not specified, use all platforms from config)
        #[arg(short = 'p', long)]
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
        #[arg(short = 'p', long, value_delimiter = ',')]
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
    },

    /// Write the files a build derives, without building (`.lingxia/types` for a fresh checkout or CI)
    Gen {
        #[command(subcommand)]
        command: GenCommand,
    },
}

#[derive(clap::Args)]
struct PublishArgs {
    /// Bearer token for authentication. Falls back to
    /// `LINGXIA_PUBLISH_TOKEN`, then the LingXia credential wallet.
    #[arg(long)]
    token: Option<String>,

    /// Host package from `lingxia package` (Android APK, macOS/Windows update
    /// zip), or the `dist/<platform>` directory it wrote. Omit to build and
    /// publish the lxapp or lxplugin in this directory.
    package: Option<String>,

    /// Resolve and verify the host package, print its path, upload nothing
    #[arg(long)]
    dry_run: bool,

    /// Upload server URL. Defaults to the server saved by
    /// `lingxia account login lingxia --server`
    #[arg(long)]
    lingxia_server: Option<String>,

    /// Env for the publish token and server default: `dev` | `prod`.
    /// Defaults to `dev` for lxapp/lxplugin; a host package publishes to the
    /// env it was built for.
    #[arg(long = "env", value_parser = ["dev", "prod"])]
    env: Option<String>,

    /// Lxapp publish channel: `release` | `draft`.
    /// Defaults to `release`, independent of `--env`.
    #[arg(long = "channel", value_parser = ["release", "draft"])]
    channel: Option<String>,

    /// LxApp progress output mode
    #[arg(long, value_parser = ["task", "plain"])]
    progress: Option<String>,

    /// Ed25519 seed for prod update signatures (base64url, no padding).
    /// Also reads `LINGXIA_UPDATE_SIGNING_KEY`. Prefer the environment variable.
    #[arg(long, env = "LINGXIA_UPDATE_SIGNING_KEY", hide_env_values = true)]
    update_signing_key: Option<String>,
}

#[derive(Subcommand)]
enum I18nCommand {
    /// Declare a language and start its empty catalogue; `lingxia dev` shows the
    /// source text for each key until it is translated, and `lingxia check` lists what is left
    Add {
        /// The BCP 47 tag, e.g. `ar-EG`
        tag: String,
        /// The lxapp directory (default: the current one)
        dir: Option<std::path::PathBuf>,
    },
}

#[derive(Subcommand)]
enum GenCommand {
    // `i18n` and `icons` build the framework's own SDK resources; CI and the
    // Runner scripts call them, an lxapp never does.
    /// Generate the framework's i18n resources
    #[command(hide = true)]
    I18n(r#gen::i18n::I18nConfig),
    /// Convert the framework's icons to platform resources
    #[command(hide = true)]
    Icons(r#gen::icons::IconsConfig),
    /// Write what a build writes under .lingxia: an lxapp's page types, a host's lingxia.yaml schema
    Types(r#gen::types::TypesConfig),
}

#[derive(Subcommand)]
enum AccountAction {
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
        #[arg(short = 'p', long, value_parser = ["ios", "macos", "harmony", "googleplay", "xiaomi", "oppo", "honor", "msstore", "windows"])]
        platform: String,
    },
    /// List an account's resources: teams, certificates, App IDs, devices, profiles
    List {
        #[command(subcommand)]
        provider: commands::ds::DsPlatform,
    },
}

#[derive(Subcommand)]
enum AuthLoginProvider {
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
    Msstore {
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
enum AuthLogoutProvider {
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
    Msstore {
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

fn main() -> Result<()> {
    // clap's derived command tree alone overflows Windows' 1 MiB main-thread
    // stack in a debug build.
    const CLI_STACK_BYTES: usize = 8 * 1024 * 1024;
    let worker = std::thread::Builder::new()
        .name("cli".to_string())
        .stack_size(CLI_STACK_BYTES)
        .spawn(run)
        .map_err(|err| anyhow::anyhow!("spawn the command-line thread: {err}"))?;
    match worker.join() {
        Ok(result) => result,
        Err(panic) => std::panic::resume_unwind(panic),
    }
}

/// A renamed command names its replacement instead of running: there are no aliases.
fn moved_command(args: &[String]) -> Option<String> {
    let at = args.iter().skip(1).position(|arg| !arg.starts_with('-'))? + 1;
    let (was, now) = match args[at].as_str() {
        "auth" => ("auth", "account"),
        "ds" => ("ds", "account list"),
        _ => return None,
    };
    let rest = args[at + 1..].join(" ");
    Some(format!(
        "`lingxia {was}` is now `lingxia {now}`: lingxia {}",
        format!("{now} {rest}").trim_end()
    ))
}

fn run() -> Result<()> {
    let raw_args: Vec<String> = std::env::args().collect();
    let cli = match Cli::try_parse_from(&raw_args) {
        Ok(cli) => cli,
        Err(err) => {
            if let Some(hint) = moved_command(&raw_args) {
                eprintln!("error: {hint}");
                std::process::exit(2);
            }
            err.print()?;
            let exit_code = match err.kind() {
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => 0,
                _ => 2,
            };
            std::process::exit(exit_code);
        }
    };

    // Skipped for `upgrade`, which does this deliberately and with the user's
    // arguments: running both would download twice and race on the binary. Also
    // skipped for the internal helpers the CLI starts on its own -- each does
    // the one job it was started for, and a detached worker must never replace
    // the binary out from under the command that spawned it. JSON commands
    // must not emit updater output before their machine-readable result.
    // `gen` runs inside builds too (an SDK built from source calls it), where
    // replacing the binary or rewriting a project's skill mid-build is wrong.
    let is_gen = matches!(cli.command, Commands::Gen { .. });
    let replaced = !is_gen
        && !raw_args.iter().any(|arg| {
            matches!(
                arg.as_str(),
                "upgrade" | "__sync-skill" | "__refresh-templates" | "--json"
            )
        })
        && update::maybe_auto_update();

    // Every run reconciles the installed skill with the one this binary
    // carries, so the two cannot drift. `upgrade` and `__sync-skill` do it
    // themselves: one hands the job to the binary it just installed, the other
    // is that job.
    if !matches!(
        cli.command,
        Commands::SyncSkill { .. }
            | Commands::Skill { .. }
            | Commands::RefreshTemplates { .. }
            | Commands::Upgrade { .. }
            | Commands::Gen { .. }
    ) {
        // The new binary already wrote its skill; this one would roll it back.
        if !replaced {
            pin::sync_project_skill_if_pinned();
            // `dev` starts the developer's loop, so it installs what dependencies newly offer.
            commands::package_skills::sync_for_run(matches!(cli.command, Commands::Dev { .. }));
        }
        // Templates come from git, so this only reads state and hands any
        // fetching to a detached worker.
        commands::template_provider::refresh_due_in_background();
    }

    match cli.command {
        Commands::Api { query, json } => commands::api::execute(&query, json)?,
        Commands::Version { verbose, json } => {
            commands::version::execute(verbose, json);
        }
        Commands::New {
            name,
            project_type,
            platform,
            package_id,
            languages,
            main,
            control,
            framework,
            no_app_service,
            icon,
            template,
            yes,
            no_git,
            template_args,
        } => {
            commands::new::execute(
                name,
                project_type,
                platform,
                package_id,
                languages,
                main,
                control,
                framework,
                no_app_service,
                icon,
                template,
                template_args,
                yes,
                no_git,
            )?;
        }
        Commands::Skill {
            action: SkillAction::Install { force },
        } => commands::skill::install(&std::env::current_dir()?, force)?,
        Commands::Ui { action } => commands::ui::execute(action)?,
        Commands::Template { action } => match action {
            TemplateAction::Add { source } => {
                commands::template_provider::execute_add(&source)?;
            }
            TemplateAction::List => commands::template_provider::execute_list()?,
            TemplateAction::Update { name } => {
                commands::template_provider::execute_update(name.as_deref())?;
            }
            TemplateAction::Remove { name } => {
                commands::template_provider::execute_remove(&name)?;
            }
        },
        Commands::Icon {
            icon_path,
            platform,
            background_color,
            legacy,
            foreground,
            output,
            size,
            preview,
            yes,
        } => {
            commands::icon::execute(
                icon_path,
                platform,
                background_color,
                legacy,
                foreground,
                output,
                size,
                preview,
                yes,
            )?;
        }
        Commands::Build {
            build_options,
            platform_options,
            platform,
            all_platforms,
            ipa,
            dmg,
            dist,
            msix,
            self_signed,
            native_only,
            no_typecheck,
        } => {
            if no_typecheck {
                lxapp::skip_typecheck();
            }
            commands::build::execute(commands::build::BuildExecuteOptions {
                release: build_options.release,
                android_abis: platform_options.android_abis,
                macos_arch: platform_options.macos_arch,
                progress: build_options.progress,
                platforms: platform,
                all_platforms,
                ipa,
                dmg,
                android_dist: dist,
                msix: msix || self_signed,
                self_signed,
                package: false,
                windows_formats: Vec::new(),
                native_only,
                env_version: build_options.env_version,
                extra_native_features: build_options.native_features,
                with_provider: build_options.with_provider,
                provider_path: build_options.provider_path,
            })?;
        }
        Commands::Check { dir, json } => {
            let dir = match dir {
                Some(dir) => dir,
                None => std::env::current_dir()?,
            };
            let host_problems = match config::LingXiaConfig::load(&dir) {
                Ok(host) => platform::ios::check_host(&dir, &host),
                Err(_) => Vec::new(),
            };
            let hosted = dir.join("lxapp");
            let dir = if !dir.join("lxapp.json").is_file() && hosted.join("lxapp.json").is_file() {
                hosted
            } else {
                dir
            };
            if json {
                match lxapp::check_in_dir(&dir, host_problems, true) {
                    Ok(()) => {
                        println!("{}", serde_json::json!({ "ok": true, "problems": [] }));
                    }
                    Err(err) => {
                        let problems: Vec<serde_json::Value> = format!("{err:#}")
                            .split("\n\n")
                            .map(str::trim)
                            .filter(|block| !block.is_empty())
                            .map(|block| {
                                let mut lines = block.lines();
                                let first = lines.next().unwrap_or("");
                                let mut hints = Vec::new();
                                let mut details = Vec::new();
                                for line in lines {
                                    if let Some(hint) = line.trim().strip_prefix("hint:") {
                                        hints.push(hint.trim().to_string());
                                    } else {
                                        details.push(line.to_string());
                                    }
                                }
                                serde_json::json!({
                                    "message": first,
                                    "details": details,
                                    "hints": hints,
                                })
                            })
                            .collect();
                        println!(
                            "{}",
                            serde_json::json!({ "ok": false, "problems": problems })
                        );
                        std::process::exit(1);
                    }
                }
            } else {
                lxapp::check_in_dir(&dir, host_problems, false)?;
            }
        }
        Commands::I18n {
            command: I18nCommand::Add { tag, dir },
        } => {
            let dir = match dir {
                Some(dir) => dir,
                None => std::env::current_dir()?,
            };
            let hosted = dir.join("lxapp");
            let dir = if !dir.join("lxapp.json").is_file() && hosted.join("lxapp.json").is_file() {
                hosted
            } else {
                dir
            };
            lxapp::add_language(&dir, &tag)?;
            println!(
                "Added {tag}: i18n/{tag}.json; `lingxia check` lists the keys left to translate."
            );
        }
        Commands::Clean => {
            commands::clean::execute()?;
        }
        Commands::Package {
            package_options,
            platform,
            all_platforms,
        } => {
            commands::package::execute(commands::package::PackageExecuteOptions {
                android_abis: package_options.android_abis,
                macos_arch: package_options.macos_arch,
                progress: package_options.progress,
                platforms: platform,
                all_platforms,
                env_version: package_options.env_version,
                extra_native_features: package_options.native_features,
                with_provider: package_options.with_provider,
                provider_path: package_options.provider_path,
                android_dist: package_options.dist,
                formats: package_options.formats,
                msix: false,
                self_signed: package_options.self_signed,
            })?;
        }
        Commands::Device { action } => match action {
            DeviceAction::List { platform, json } => {
                commands::device::list_devices(platform, json)?;
            }
            DeviceAction::Install {
                artifact,
                device,
                platform,
                reinstall,
                quiet,
            } => {
                commands::install::execute(artifact, device, platform, reinstall, quiet)?;
            }
            DeviceAction::Uninstall {
                bundle_id,
                device,
                platform,
            } => {
                commands::device::uninstall(bundle_id.as_deref(), device, platform)?;
            }
            DeviceAction::Launch {
                bundle_id,
                device,
                platform,
                restart,
            } => {
                commands::device::launch(bundle_id.as_deref(), device, platform, restart)?;
            }
        },
        Commands::Dev { dev_options } => {
            let (action, listen_platform, listen_device, listen_release, listen_name) =
                match dev_options.action {
                    Some(DevAction::Stop { session }) => (
                        Some(commands::dev::DevSessionAction::Stop { session }),
                        None,
                        None,
                        false,
                        None,
                    ),
                    Some(DevAction::Listen {
                        platform,
                        device,
                        release,
                        name,
                        port,
                        session,
                        no_open,
                    }) => (
                        Some(commands::dev::DevSessionAction::Listen {
                            port,
                            session,
                            open: !no_open,
                        }),
                        platform,
                        device,
                        release,
                        name,
                    ),
                    None => (None, None, None, false, None),
                };
            commands::dev::execute(commands::dev::DevExecuteOptions {
                target: dev_options.target,
                release: dev_options.build_options.release || listen_release,
                progress: dev_options.build_options.progress,
                device: listen_device.or(dev_options.device),
                platform_arg: listen_platform.or(dev_options.platform),
                reinstall: dev_options.reinstall,
                installed: (dev_options.installed || dev_options.no_launch).then_some(
                    commands::dev::InstalledHost {
                        launch: !dev_options.no_launch,
                    },
                ),
                env_version: dev_options.build_options.env_version,
                extra_native_features: dev_options.build_options.native_features,
                with_provider: dev_options.build_options.with_provider,
                provider_path: dev_options.build_options.provider_path,
                headless: dev_options.headless,
                background: dev_options.background,
                json: dev_options.json,
                fresh: dev_options.fresh,
                name: listen_name.or(dev_options.name),
                mock: dev_options
                    .mock
                    .as_deref()
                    .and_then(lingxia_control_protocol::mock::MockMode::parse),
                action,
            })?;
        }
        Commands::DevBroker => {
            use lingxia_control_protocol::dev_session::broker;
            broker::run_broker_as(Some(broker::BrokerBuild::current(env!(
                "CARGO_PKG_VERSION"
            ))))?;
        }
        #[cfg(target_os = "windows")]
        Commands::DevFocusWindow {
            executable,
            excluded_pids,
        } => {
            commands::dev::focus_windows_launch(std::path::Path::new(&executable), &excluded_pids)?;
        }
        Commands::Doctor {
            platform,
            project,
            json,
        } => {
            if project {
                if json {
                    let (ok, payload) = compat::project_report_json(&std::env::current_dir()?);
                    println!("{payload}");
                    if !ok {
                        std::process::exit(1);
                    }
                } else if !compat::print_project_report(&std::env::current_dir()?) {
                    std::process::exit(1);
                }
            } else {
                commands::doctor::execute(platform, json)?;
            }
        }
        Commands::SyncSkill { create } => {
            update::sync_installed_skill(create);
        }
        Commands::RefreshTemplates { slugs } => {
            commands::template_provider::refresh_now(&slugs);
        }
        Commands::Pin {
            reference,
            git,
            check,
            no_local,
        } => {
            let code = commands::pin::execute(commands::pin::PinArgs {
                reference,
                git,
                check,
                no_local,
            })?;
            if code != 0 {
                std::process::exit(code);
            }
        }
        Commands::Upgrade {
            check,
            version,
            yes,
            cli_only,
        } => {
            let code = commands::upgrade::execute(check, version, yes, cli_only)?;
            if code != 0 {
                std::process::exit(code);
            }
        }
        Commands::Account { action } => match action {
            AccountAction::Login { provider } => match *provider {
                AuthLoginProvider::Apple {
                    username,
                    password,
                    mode,
                    key_id,
                    issuer_id,
                    private_key_path,
                    team_id,
                    p12,
                    p12_password,
                    identity,
                    yes,
                } => {
                    commands::auth::apple_login(commands::auth::AppleLoginOptions {
                        username,
                        password,
                        mode,
                        key_id,
                        issuer_id,
                        private_key_path,
                        team_id,
                        p12,
                        p12_password,
                        identity,
                        yes,
                    })?;
                }
                AuthLoginProvider::Harmony {
                    mode,
                    client_id,
                    client_secret,
                    yes,
                } => {
                    commands::auth::harmony_login(commands::auth::HarmonyLoginOptions {
                        mode,
                        client_id,
                        client_secret,
                        yes,
                    })?;
                }
                AuthLoginProvider::Googleplay {
                    service_account_json,
                    yes,
                } => {
                    commands::auth::store_login(
                        "googleplay",
                        commands::auth::StoreLoginOptions {
                            service_account_json,
                            yes,
                            ..Default::default()
                        },
                    )?;
                }
                AuthLoginProvider::Xiaomi {
                    client_id,
                    client_secret,
                    yes,
                } => {
                    commands::auth::store_login(
                        "xiaomi",
                        commands::auth::StoreLoginOptions {
                            client_id,
                            client_secret,
                            yes,
                            ..Default::default()
                        },
                    )?;
                }
                AuthLoginProvider::Oppo {
                    client_id,
                    client_secret,
                    yes,
                } => {
                    commands::auth::store_login(
                        "oppo",
                        commands::auth::StoreLoginOptions {
                            client_id,
                            client_secret,
                            yes,
                            ..Default::default()
                        },
                    )?;
                }
                AuthLoginProvider::Honor {
                    client_id,
                    client_secret,
                    yes,
                } => {
                    commands::auth::store_login(
                        "honor",
                        commands::auth::StoreLoginOptions {
                            client_id,
                            client_secret,
                            yes,
                            ..Default::default()
                        },
                    )?;
                }
                AuthLoginProvider::Msstore {
                    tenant,
                    client_id,
                    client_secret,
                    seller_id,
                    yes,
                } => {
                    commands::auth::store_login(
                        "msstore",
                        commands::auth::StoreLoginOptions {
                            tenant,
                            client_id,
                            client_secret,
                            seller_id,
                            yes,
                            ..Default::default()
                        },
                    )?;
                }
                AuthLoginProvider::Lingxia { server, token, env } => {
                    commands::publish::publish_login(server, token, env)?;
                }
            },
            AccountAction::Logout { provider } => match provider {
                AuthLogoutProvider::Apple { team_id } => {
                    commands::auth::apple_logout(team_id)?;
                }
                AuthLogoutProvider::Harmony { client_id } => {
                    commands::auth::harmony_logout(client_id)?;
                }
                AuthLogoutProvider::Googleplay { identity } => {
                    commands::auth::store_logout("googleplay", identity)?;
                }
                AuthLogoutProvider::Xiaomi { identity } => {
                    commands::auth::store_logout("xiaomi", identity)?;
                }
                AuthLogoutProvider::Oppo { identity } => {
                    commands::auth::store_logout("oppo", identity)?;
                }
                AuthLogoutProvider::Honor { identity } => {
                    commands::auth::store_logout("honor", identity)?;
                }
                AuthLogoutProvider::Msstore { identity } => {
                    commands::auth::store_logout("msstore", identity)?;
                }
                AuthLogoutProvider::Lingxia { server, env } => {
                    commands::publish::publish_logout(server, env)?;
                }
            },
            AccountAction::Status { json } => {
                if !commands::auth::auth_status(json)? {
                    std::process::exit(1);
                }
            }
            AccountAction::Forget { platform } => {
                let channel = if platform == "windows" {
                    "msstore"
                } else {
                    platform.as_str()
                };
                commands::auth::auth_forget(channel)?;
            }
            AccountAction::List { provider } => commands::ds::execute(provider)?,
        },
        Commands::Store { action } => {
            commands::store::run(action)?;
        }
        Commands::Theme { command } => theme::run(command)?,
        Commands::Gen { command } => match command {
            GenCommand::I18n(config) => {
                r#gen::i18n::run(config)?;
            }
            GenCommand::Icons(config) => {
                r#gen::icons::run(config)?;
            }
            GenCommand::Types(config) => {
                r#gen::types::run(config)?;
            }
        },
        Commands::Publish { args } => {
            commands::publish::execute(commands::publish::PublishOptions {
                token: args.token,
                lingxia_server: args.lingxia_server,
                package: args.package,
                env: args.env,
                channel: args.channel,
                progress: args.progress,
                update_signing_key: args.update_signing_key,
                dry_run: args.dry_run,
            })?;
        }
    }

    Ok(())
}

#[cfg(test)]
mod cli_tests {
    use super::*;
    use clap::CommandFactory;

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
    fn dev_runner_environment_flags_are_removed() {
        assert!(Cli::try_parse_from(["lingxia", "dev", "--runner"]).is_err());
        assert!(Cli::try_parse_from(["lingxia", "dev", "--runner", "desktop-1440"]).is_err());
        assert!(Cli::try_parse_from(["lingxia", "dev", "--display-language", "zh-CN"]).is_err());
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
    fn account_runner_command_is_removed() {
        assert!(Cli::try_parse_from(["lingxia", "account", "runner"]).is_err());
        assert!(
            Cli::try_parse_from([
                "lingxia",
                "account",
                "runner",
                "set",
                "com.example.app",
                "--dev",
                "http://127.0.0.1:8787",
            ])
            .is_err()
        );
        assert!(Cli::try_parse_from(["lingxia", "runner"]).is_err());
    }

    #[test]
    fn one_lifecycle_dev_starts_and_stops_and_nothing_else_does() {
        // Removed without replacement: `lxdev` works on the running app.
        for argv in [
            vec!["lingxia", "test"],
            vec!["lingxia", "test", "--preset", "ci"],
            vec!["lingxia", "dev", "status", "--json"],
        ] {
            assert!(Cli::try_parse_from(&argv).is_err(), "{argv:?}");
        }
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
        use clap::CommandFactory;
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
            dev.find_subcommand("listen")
                .unwrap()
                .get_about()
                .unwrap()
                .to_string(),
            "Develop this lxapp on a device whose host app is already installed"
        );
        let names: Vec<&str> = dev.get_subcommands().map(|c| c.get_name()).collect();
        assert_eq!(names, ["stop", "listen"]);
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
    fn dev_lan_remote_control_is_removed() {
        assert!(Cli::try_parse_from(["lingxia", "dev", "--lan"]).is_err());
    }

    #[test]
    fn dev_listen_parses_platform_and_port() {
        let cli = Cli::try_parse_from([
            "lingxia",
            "dev",
            "listen",
            "-p",
            "android",
            "--port",
            "39447",
            "--release",
        ])
        .unwrap();
        let Commands::Dev { dev_options } = cli.command else {
            panic!("expected dev command");
        };
        assert!(Cli::try_parse_from(["lingxia", "dev", "--framework", "react"]).is_err());
        assert!(matches!(
            dev_options.action,
            Some(DevAction::Listen {
                ref platform,
                device: None,
                release: true,
                name: None,
                port: Some(39447),
                session: None,
                no_open: false,
            }) if platform.as_deref() == Some("android")
        ));
    }

    #[test]
    fn dev_stop_rejects_leaked_global_flags_and_dx_aliases_parse() {
        assert!(Cli::try_parse_from(["lingxia", "dev", "stop", "--background"]).is_err());
        assert!(Cli::try_parse_from(["lingxia", "dev", "stop", "--name", "demo"]).is_err());
        assert!(Cli::try_parse_from(["lingxia", "dev", "listen", "--background"]).is_err());
        assert!(Cli::try_parse_from(["lingxia", "account", "forget", "-p", "windows"]).is_ok());
        assert!(Cli::try_parse_from(["lingxia", "account", "list", "apple", "teams"]).is_ok());
        assert!(Cli::try_parse_from(["lingxia", "account", "list", "harmony", "profiles"]).is_ok());
        assert!(Cli::try_parse_from(["lingxia", "auth", "status"]).is_err());
        assert!(Cli::try_parse_from(["lingxia", "ds", "apple", "teams"]).is_err());
        let moved = |args: &[&str]| {
            moved_command(&args.iter().map(|arg| arg.to_string()).collect::<Vec<_>>())
        };
        assert_eq!(
            moved(&["lingxia", "auth", "status"]).as_deref(),
            Some("`lingxia auth` is now `lingxia account`: lingxia account status")
        );
        assert_eq!(
            moved(&["lingxia", "ds", "apple", "teams"]).as_deref(),
            Some("`lingxia ds` is now `lingxia account list`: lingxia account list apple teams")
        );
        assert_eq!(moved(&["lingxia", "account", "status"]), None);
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
    fn listen_no_open_parses() {
        let cli = Cli::try_parse_from(["lingxia", "dev", "listen", "--no-open"]).unwrap();
        let Commands::Dev { dev_options } = cli.command else {
            panic!("expected dev command");
        };
        assert!(matches!(
            dev_options.action,
            Some(DevAction::Listen { no_open: true, .. })
        ));
    }

    #[test]
    fn attach_listen_parses_session() {
        let cli =
            Cli::try_parse_from(["lingxia", "dev", "listen", "--session", "mark-win"]).unwrap();
        let Commands::Dev { dev_options } = cli.command else {
            panic!("expected dev command");
        };
        assert!(matches!(
            dev_options.action,
            Some(DevAction::Listen {
                port: None,
                session: Some(session),
                no_open: false,
                ..
            }) if session == "mark-win"
        ));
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
        ])
        .unwrap();
        let Commands::DevFocusWindow {
            executable,
            excluded_pids,
        } = cli.command
        else {
            panic!("expected dev-focus-window command");
        };
        assert_eq!(executable, r"C:\Apps\Demo.exe");
        assert_eq!(excluded_pids, "123,456");
    }
}
