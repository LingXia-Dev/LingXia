//! `lxdev test <entry>` — bundle a JS/TS test, run it in the selected live
//! session in an isolated automation runtime, stream console output, download
//! artifacts, and report one terminal summary.

use crate::client::CommandError;
use crate::client::{CommandTimeout, execute_command, execute_command_until};
use crate::project::SessionInfo;
use crate::test_bundle::{MappedPosition, Purpose, TestBundle, bundle_test_files};
use crate::test_secrets::{ArgSources, RunSecrets, SECRET_ARGS_KEY};
use crate::test_select::Selection;
use anyhow::{Context, Result, anyhow, bail};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use clap::Args;
use lingxia_control_protocol::{dev_session::session_test::*, methods};
use owo_colors::OwoColorize;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::json;
use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const POLL_INTERVAL: Duration = Duration::from_millis(250);
/// After a cancel is sent, wait this long for the terminal state.
const CANCEL_GRACE: Duration = Duration::from_secs(10);
const WATCHDOG_GRACE: Duration = Duration::from_secs(5);
const DEFAULT_CASE_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_ARTIFACT_BYTES: usize = 16 * 1024 * 1024;
const MAX_ARTIFACT_BASE64_BYTES: usize = MAX_ARTIFACT_BYTES.div_ceil(3) * 4;

pub use lingxia_control_protocol::dev_session::select::NO_SESSION_HINT;

/// What `lxdev test` says when no session answers: the one command that starts one and tests.
pub const TEST_NO_SESSION_HINT: &str = "No running app session for this project. Start one and \
                                        run the specs: `lingxia dev --background && lxdev test \
                                        <paths>`.";

pub(crate) const TEST_LONG_ABOUT: &str = "\
Run the project's tests/*.test.ts in the app started with `lingxia dev`.

With no path, the run is lxdev.json `test.entry`, else `tests/`. Test files
import `test` from @lingxia/test. `LXDEV_ARG_<KEY>` and `LXDEV_SECRET_<KEY>`
add --arg / --secret-arg values.";

const TEST_AFTER_HELP: &str = "\
Examples:
  lxdev test                        everything
  lxdev test tests/cart.test.ts     one file; several paths allowed
  lxdev test tests/cart.test.ts:42  the one test at (or enclosing) line 42
  lxdev test --grep \"empty cart\"    by title (or --id ID)
  lxdev test --last-failed          what failed last time
  lxdev test --changed              only tests the uncommitted work can affect
  lxdev test --changed-since main   ... or everything since branching from main
  lxdev test --preset ci            arguments from lxdev.json (test.presets)
  lxdev test list                   list tests without running them
  lxdev test presets                the presets in lxdev.json
  lxdev test args --preset ci       the arguments a run would use
  lxdev test cancel                 release a run left by a dead client
  lxdev test report --failures      show the last run's failures again

In scripts and CI: `lingxia dev --background` before, `lingxia dev stop` after.

Exit codes:
  0    every selected test passed and the run finished its own work
  1    a test failed or timed out, the run was incomplete, it could not run,
       or saving its profile, recording or reports failed (a run error).
       A test that never settles times out, is abandoned and the run goes
       on; it stops (the rest not run) only when that test left work the
       run cannot take back, or the app could not be recovered
  2    invalid arguments
  130  interrupted (Ctrl-C)";

/// `lxdev test --format`.
#[derive(clap::ValueEnum, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OutputFormat {
    /// Live progress and a summary on stderr
    #[default]
    Text,
    /// One final JSON object on stdout
    Json,
    /// Versioned JSONL events, then a final result, on stdout
    Jsonl,
}

impl OutputFormat {
    fn name(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Json => "json",
            Self::Jsonl => "jsonl",
        }
    }
}

#[derive(Args)]
// A preset's arguments come first: the command line may repeat a flag of
// it, and the last one wins.
#[command(args_override_self = true)]
#[command(args_conflicts_with_subcommands = true, subcommand_negates_reqs = true)]
#[command(after_long_help = TEST_AFTER_HELP)]
pub struct TestOptions {
    #[command(subcommand)]
    pub command: Option<TestCommand>,

    /// Test files and directories of `*.test.ts`; `FILE:LINE` runs the test
    /// at that line. Default: lxdev.json `test.entry`, else `tests/`
    #[arg(value_name = "PATH[:LINE]", value_parser = crate::test_select::parse_test_path, help_heading = "Selection")]
    pub paths: Vec<crate::test_select::TestPath>,

    /// Evaluate this module before any test file, whatever the selection
    /// (repeatable): setup that shared tests read at import. Default: lxdev.json `test.setup`
    #[arg(long = "setup", value_name = "MODULE", help_heading = "Selection")]
    pub setup: Vec<PathBuf>,

    /// Run only tests whose title or id matches this regex
    #[arg(long, value_name = "PATTERN", help_heading = "Selection")]
    pub grep: Option<String>,

    /// Select an exact stable test id (repeatable: runs each one)
    #[arg(long = "id", value_name = "ID", value_parser = crate::test_select::parse_test_id, help_heading = "Selection")]
    id: Vec<String>,

    /// Run only tests whose tags match (repeatable: every --tag must hold).
    /// `a,b` is a or b; `!a` is without a. An untagged test fails `--tag a`
    /// and passes `--tag '!a'`
    #[arg(long = "tag", value_name = "EXPR", value_parser = crate::test_contract::parse_tag_expr, help_heading = "Selection")]
    tags: Vec<String>,

    /// Rerun the failed tests of an earlier run: its report.json or run
    /// directory. Without a value, the last run (`latest` in the results
    /// root). Its --preset and --profile (with --profile-save) carry over
    /// unless given; with nothing failed, nothing runs
    #[arg(long, value_name = "REPORT", num_args = 0..=1, default_missing_value = LATEST, help_heading = "Selection")]
    last_failed: Option<PathBuf>,

    /// Run only the tests the uncommitted work (staged, unstaged,
    /// untracked) can affect: whose test files import a changed file or
    /// name a page with one. A project-wide or unattributable change runs
    /// everything
    #[arg(long, help_heading = "Selection")]
    pub changed: bool,

    /// --changed, against REF's merge base with HEAD instead: everything
    /// since branching from REF, uncommitted work included
    #[arg(
        long,
        value_name = "REF",
        conflicts_with = "changed",
        help_heading = "Selection"
    )]
    pub changed_since: Option<String>,

    /// Partition stable test ids across independent sessions (INDEX/TOTAL)
    #[arg(long, help_heading = "Selection")]
    shard: Option<String>,

    /// Retry failed tests (requires a test.reset hook for their file)
    #[arg(long, default_value_t = 0, value_parser = clap::value_parser!(u8).range(0..=10), help_heading = "Execution")]
    retries: u8,

    /// Run every selected test N times (1-100) to expose flakiness
    #[arg(long, value_name = "N", default_value_t = 1, value_parser = clap::value_parser!(u8).range(1..=100), help_heading = "Execution")]
    repeat_each: u8,

    /// Run the selected tests in a random order to expose order dependence.
    /// Prints the seed; pass `--shuffle=SEED` to reproduce an order
    #[arg(long, value_name = "SEED", num_args = 0..=1, default_missing_value = "random", value_parser = parse_shuffle, help_heading = "Execution")]
    shuffle: Option<ShuffleSeed>,

    /// Whole-run budget in seconds. Default: scaled to the selection,
    /// max(300, planned tests × 30), up to the 3600s runtime ceiling
    #[arg(long, value_parser = parse_timeout_secs, help_heading = "Execution")]
    timeout_secs: Option<u64>,

    /// Fail if any test.only is registered
    #[arg(long, help_heading = "Execution")]
    pub forbid_only: bool,

    /// Allow a selection with no matching tests
    #[arg(long, help_heading = "Execution")]
    pass_with_no_tests: bool,

    /// The app's display language for the run: a tag such as zh-CN, or
    /// `auto`. The user's own preference is never changed, even by a run cut
    /// off mid-way; a spec can still switch for itself
    #[arg(long = "language", value_name = "TAG", default_value = DEFAULT_LOCALE, help_heading = "Execution")]
    locale: String,

    /// Mocks for this run: `all` or `none` over the session's selection, or
    /// `session` for that one, `lxdev mock` changes included. Default:
    /// lxdev.json's `test.mock`, else `session`
    #[arg(long, value_name = "all|none|session", value_parser = ["all", "none", "session"], help_heading = "Execution")]
    mock: Option<String>,

    /// Cancel an automation run left by a dead client, then start this one.
    /// `lxdev test cancel` releases the run and does not start another
    #[arg(long, help_heading = "Execution")]
    cancel_active: bool,

    /// Key=value string exposed as test.args (repeatable). Keys named like
    /// credentials (password, secret, token, api key) show as `***` in the
    /// report's arg list
    #[arg(long = "arg", value_name = "KEY=VALUE", value_parser = parse_key_value, help_heading = "Inputs")]
    args: Vec<(String, String)>,

    /// Like `--arg`, for a secret: its value is replaced by `***` wherever
    /// it would appear in reports, events and attachments
    #[arg(long = "secret-arg", value_name = "KEY=VALUE", value_parser = parse_key_value, help_heading = "Inputs")]
    secret_args: Vec<(String, String)>,

    /// Read secret args from a dotenv file (KEY=VALUE lines; keep it out of
    /// git, e.g. `.env.test`). Each is redacted like `--secret-arg`, which
    /// wins over it
    #[arg(long, value_name = "PATH", help_heading = "Inputs")]
    secrets_file: Option<PathBuf>,

    /// Put this preset's arguments from lxdev.json (`test.presets`) in the
    /// project root before the command line's: repeatable flags add up, a
    /// flag given on the command line wins. `lxdev test presets` lists them;
    /// `lxdev test args` prints the arguments that would run
    #[arg(long, value_name = "NAME", help_heading = "Inputs")]
    pub preset: Option<String>,

    #[command(flatten)]
    state: crate::test_state::StateOptions,

    /// Check Logic fetch responses against this OpenAPI 3.0/3.1 document
    /// (JSON or YAML, repeatable): a routed response that breaks it fails its
    /// test, a server response is a warning. Enables `toMatchSchema`
    #[arg(long = "openapi", value_name = "SPEC", help_heading = "Contract")]
    openapi: Vec<PathBuf>,

    /// Summarize which ids of this list (JSON or YAML) the tests' `covers`
    /// reach, which have no test, and which `covers` ids it lacks
    #[arg(long, value_name = "FILE", help_heading = "Contract")]
    covers_manifest: Option<PathBuf>,

    /// Results root: each run is DIR/<run-id>/, and DIR/latest points at the
    /// last one. Default: lxdev.json's `test.outputRoot`, else test-results
    /// beside lxdev.json, else ./test-results
    #[arg(long, value_name = "DIR", help_heading = "Output")]
    pub output_root: Option<PathBuf>,

    /// This run's own directory, with no <run-id> inside it — a fixed path
    /// in CI. `latest` in the results root still points at it
    #[arg(long, value_name = "PATH", help_heading = "Output")]
    output_dir: Option<PathBuf>,

    /// Output: `text` (live progress), `json` (one final object) or `jsonl`
    /// (streamed events and a final result)
    #[arg(long, value_enum, value_name = "FORMAT", help_heading = "Output")]
    format: Option<OutputFormat>,

    /// Indent `--format json`
    #[arg(long, requires = "format", help_heading = "Output")]
    pub pretty: bool,

    /// Include steps, console messages and individual artifact transfers
    #[arg(long, help_heading = "Output")]
    verbose: bool,

    /// Record each test's real Logic fetch traffic into DIR/<test id>.json,
    /// a scenario file `t.scenario.use()` and `lxdev mock use`
    /// can replay. Credentials and secret values are redacted
    #[arg(long, value_name = "DIR", help_heading = "Output")]
    record_network: Option<PathBuf>,

    #[command(flatten)]
    visual: crate::test_visual::VisualArgs,
}

/// `lxdev test <subcommand>`.
#[derive(clap::Subcommand)]
pub enum TestCommand {
    /// List the selected tests (file:line, id, title, tags) without running
    /// them. Without a session, read them from the source
    List(Box<ListOptions>),
    /// List the presets in lxdev.json
    Presets(MachineOutput),
    /// Print the effective arguments and exit
    Args(ArgsOptions),
    /// Cancel an automation run left by a dead client
    Cancel(MachineOutput),
    /// Print an earlier run's summary, failures and Rerun lines again
    Report(ReportOptions),
}

/// Flags `lxdev test list` shares with a run: what to list, and how to print it.
#[derive(Args)]
#[command(args_override_self = true)]
pub struct ListOptions {
    /// Test files and directories of `*.test.ts`; `FILE:LINE` lists the test
    /// at that line. Default: lxdev.json `test.entry`, else `tests/`
    #[arg(value_name = "PATH[:LINE]", value_parser = crate::test_select::parse_test_path)]
    pub paths: Vec<crate::test_select::TestPath>,

    /// Evaluate this module before any test file, whatever the selection
    /// (repeatable): setup that shared tests read at import. Default: lxdev.json `test.setup`
    #[arg(long = "setup", value_name = "MODULE")]
    pub setup: Vec<PathBuf>,

    /// List only tests whose title or id matches this regex
    #[arg(long, value_name = "PATTERN")]
    pub grep: Option<String>,

    /// Select an exact stable test id (repeatable: lists each one)
    #[arg(long = "id", value_name = "ID")]
    pub id: Vec<String>,

    /// List only tests whose tags match (repeatable: every --tag must hold).
    /// `a,b` is a or b; `!a` is without a
    #[arg(long = "tag", value_name = "EXPR", value_parser = crate::test_contract::parse_tag_expr)]
    pub tags: Vec<String>,

    /// The failed tests of an earlier run: its report.json or run directory.
    /// Without a value, the last run
    #[arg(long, value_name = "REPORT", num_args = 0..=1, default_missing_value = LATEST)]
    pub last_failed: Option<PathBuf>,

    /// Only the tests the uncommitted work can affect
    #[arg(long)]
    pub changed: bool,

    /// Only the tests the changes since branching from REF can affect
    #[arg(long, value_name = "REF", conflicts_with = "changed")]
    pub changed_since: Option<String>,

    /// Partition stable test ids across independent sessions (INDEX/TOTAL)
    #[arg(long)]
    pub shard: Option<String>,

    /// Fail if any test.only is registered
    #[arg(long)]
    pub forbid_only: bool,

    /// Cancel an automation run left by a dead client, then list
    #[arg(long)]
    pub cancel_active: bool,

    /// Key=value string exposed as test.args (repeatable)
    #[arg(long = "arg", value_name = "KEY=VALUE", value_parser = parse_key_value)]
    pub args: Vec<(String, String)>,

    /// Like `--arg`, for a secret
    #[arg(long = "secret-arg", value_name = "KEY=VALUE", value_parser = parse_key_value)]
    pub secret_args: Vec<(String, String)>,

    /// Read secret args from a dotenv file
    #[arg(long, value_name = "PATH")]
    pub secrets_file: Option<PathBuf>,

    /// Apply this preset's selection from lxdev.json before these flags
    #[arg(long, value_name = "NAME")]
    pub preset: Option<String>,

    /// Read the tests from the source without asking a session (computed
    /// values marked `~`). The default when no session is running
    #[arg(long, conflicts_with = "cancel_active")]
    pub offline: bool,

    /// Results root `latest` is in, for `--last-failed` (default: as for a run)
    #[arg(long, value_name = "DIR")]
    pub output_root: Option<PathBuf>,

    /// `text` or `json`
    #[arg(long, value_enum, value_name = "FORMAT")]
    pub format: Option<OutputFormat>,

    /// Indent `--format json`
    #[arg(long, requires = "format")]
    pub pretty: bool,
}

/// `--format` / `--pretty` for a command that only prints.
#[derive(Args, Clone, Default)]
pub struct MachineOutput {
    /// `text` or `json`
    #[arg(long, value_enum, value_name = "FORMAT")]
    pub format: Option<OutputFormat>,

    /// Indent `--format json`
    #[arg(long, requires = "format")]
    pub pretty: bool,
}

impl MachineOutput {
    pub fn prepare(&self) -> Result<OutputFormat> {
        check_pretty(self.format, self.pretty)?;
        Ok(self.format.unwrap_or(OutputFormat::Text))
    }
}

/// `--pretty` indents the one JSON result; it means nothing for the other
/// formats.
fn check_pretty(format: Option<OutputFormat>, pretty: bool) -> Result<()> {
    let format = format.unwrap_or(OutputFormat::Text);
    if pretty && format != OutputFormat::Json {
        bail!(
            "--pretty indents --format json; it does not apply to --format {}",
            format.name()
        );
    }
    Ok(())
}

/// `lxdev test args`: the run's own flags, printed rather than executed.
/// Preset expansion has already spliced lxdev.json in front of them.
#[derive(Args)]
pub struct ArgsOptions {
    /// The same flags and paths as `lxdev test`
    #[arg(
        trailing_var_arg = true,
        allow_hyphen_values = true,
        value_name = "ARG"
    )]
    pub tokens: Vec<std::ffi::OsString>,
}

#[derive(Args)]
pub struct ReportOptions {
    /// A run directory, its report.json, or `latest`
    #[arg(default_value = LATEST)]
    pub run: PathBuf,

    /// The results root `latest` is in (default: as for `lxdev test`)
    #[arg(long, value_name = "DIR")]
    pub output_root: Option<PathBuf>,

    /// Only the failed tests
    #[arg(long)]
    pub failures: bool,

    /// `text`, `json` (report.json, or its failed cases with --failures) or
    /// `junit` (the run's junit.xml)
    #[arg(long, value_enum, default_value_t = ReportFormat::Text)]
    pub format: ReportFormat,
}

#[derive(clap::ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportFormat {
    Text,
    Json,
    Junit,
}

/// The pointer to the last run, and the value that means it.
pub const LATEST: &str = "latest";

impl TestOptions {
    /// What the run answers with instead of the session's selection.
    fn own_mocks(&self) -> Option<&str> {
        self.mock.as_deref().filter(|mode| *mode != "session")
    }

    /// The bundle's entries: the `--setup` modules, then the selected files. A setup module
    /// evaluates before any test file's imports, so a spec selected alone sees the same setup.
    pub fn bundle_entries(
        &self,
        selection: &crate::test_select::Selection,
    ) -> Result<Vec<PathBuf>> {
        let cwd = std::env::current_dir()?;
        setup_first(&self.setup, &selection.files, &cwd)
    }

    /// The output format (`text` unless `--format` says otherwise).
    pub fn output(&self) -> OutputFormat {
        self.format.unwrap_or(OutputFormat::Text)
    }

    /// Whether the output is for a machine (no live text on stderr).
    pub fn machine(&self) -> bool {
        self.output() != OutputFormat::Text
    }

    /// Where runs go and `latest` is: `--output-root`, else the project's.
    pub fn results_root(&self) -> Result<PathBuf> {
        match &self.output_root {
            Some(root) => Ok(root.clone()),
            None => Ok(crate::test_preset::results_root(&std::env::current_dir()?)),
        }
    }

    pub fn secrets_file(&self) -> Option<&Path> {
        self.secrets_file.as_deref()
    }

    /// The settings of this run a `--last-failed` rerun of it carries over:
    /// the preset and the app-data profile. A profile PATH is made absolute,
    /// so the rerun may start elsewhere.
    fn run_settings(&self) -> serde_json::Value {
        let profile = self.state.profile.as_ref().map(|profile| {
            let path = Path::new(profile);
            if crate::test_state::names_a_path(profile) && path.is_relative() {
                std::env::current_dir()
                    .map(|cwd| cwd.join(path).to_string_lossy().into_owned())
                    .unwrap_or_else(|_| profile.clone())
            } else {
                profile.clone()
            }
        });
        json!({
            "preset": self.preset,
            "profile": profile,
            "profile_save": self.state.profile_save.map(|when| match when {
                crate::test_state::SaveOn::Pass => "pass",
                crate::test_state::SaveOn::Always => "always",
            }),
        })
    }

    pub fn check_output(&self) -> Result<()> {
        check_pretty(self.format, self.pretty)
    }
}

/// The ceiling is the automation runtime's own run budget
/// (`MAX_TIMEOUT_MS`), not a CLI preference, so say what to do instead of
/// only naming the range: a suite too big for one budget is what `--shard`
/// is for.
const MAX_TIMEOUT_SECS: u64 = 3600;
/// The default run budget: this floor, or this much per planned test
/// execution when that is more. Only the runtime knows the selection, so it
/// applies the scaling; the host deadline is then the runtime ceiling.
const DEFAULT_MIN_BUDGET_SECS: u64 = 300;
const DEFAULT_BUDGET_PER_SPEC_SECS: u64 = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShuffleSeed {
    Random,
    Seed(u32),
}

fn parse_shuffle(raw: &str) -> Result<ShuffleSeed, String> {
    if raw == "random" {
        return Ok(ShuffleSeed::Random);
    }
    raw.parse::<u32>()
        .map(ShuffleSeed::Seed)
        .map_err(|_| format!("`{raw}` is not a shuffle seed (0-{})", u32::MAX))
}

impl ShuffleSeed {
    fn resolve(self) -> u32 {
        match self {
            Self::Seed(seed) => seed,
            Self::Random => {
                let nanos = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |elapsed| elapsed.as_nanos());
                ((nanos as u64 ^ ((std::process::id() as u64) << 17)) % u64::from(u32::MAX)) as u32
            }
        }
    }
}

/// The host deadline for a run: an explicit budget, or the runtime ceiling
/// when the runtime scales the default itself.
fn host_budget_secs(options: &TestOptions) -> u64 {
    options.timeout_secs.unwrap_or(MAX_TIMEOUT_SECS)
}

fn parse_timeout_secs(raw: &str) -> Result<u64, String> {
    let secs: u64 = raw
        .parse()
        .map_err(|_| format!("`{raw}` is not a whole number of seconds"))?;
    if secs == 0 {
        return Err("a run needs at least 1 second".to_string());
    }
    if secs > MAX_TIMEOUT_SECS {
        return Err(format!(
            "{secs}s exceeds the {MAX_TIMEOUT_SECS}s run budget the automation runtime allows. \
             Split the suite across sessions with `--shard INDEX/TOTAL`, or run fewer files per \
             invocation."
        ));
    }
    Ok(secs)
}

fn parse_key_value(raw: &str) -> Result<(String, String), String> {
    match raw.split_once('=') {
        Some((key, value)) if !key.is_empty() => Ok((key.to_string(), value.to_string())),
        _ => Err(format!("expected KEY=VALUE, got {raw:?}")),
    }
}

fn execute_typed<A, R>(ws_url: &str, handler: &str, args: &A) -> Result<R>
where
    A: Serialize,
    R: DeserializeOwned,
{
    let args = serde_json::to_value(args).context("failed to encode devtool command args")?;
    let response = execute_command(ws_url, handler, Some(args))?
        .ok_or_else(|| anyhow!("{handler} returned no data"))?;
    serde_json::from_value(response).with_context(|| format!("invalid {handler} response"))
}

/// Owns process exit: the run state is the exit code, not an `Err`.
pub fn execute(info: &SessionInfo, options: TestOptions, selection: Selection) -> Result<()> {
    execute_inner(info, options, selection).map_err(|err| {
        if looks_unreachable(&err) {
            anyhow!(TEST_NO_SESSION_HINT)
        } else {
            err
        }
    })
}

/// `lxdev test list` against a live session.
pub fn execute_list(
    info: &SessionInfo,
    options: &TestOptions,
    selection: &Selection,
) -> Result<()> {
    list(info, options, selection).map_err(|err| {
        if looks_unreachable(&err) {
            anyhow!(NO_SESSION_HINT)
        } else {
            err
        }
    })
}

impl ListOptions {
    /// The listing, as the run path's options, with the flags a list does not take left off.
    pub fn into_run(self: Box<Self>) -> TestOptions {
        TestOptions {
            command: None,
            paths: self.paths,
            setup: self.setup,
            grep: self.grep,
            id: self.id,
            tags: self.tags,
            last_failed: self.last_failed,
            changed: self.changed,
            changed_since: self.changed_since,
            shard: self.shard,
            retries: 0,
            repeat_each: 1,
            shuffle: None,
            timeout_secs: None,
            forbid_only: self.forbid_only,
            pass_with_no_tests: false,
            locale: DEFAULT_LOCALE.to_string(),
            mock: None,
            cancel_active: self.cancel_active,
            args: self.args,
            secret_args: self.secret_args,
            secrets_file: self.secrets_file,
            preset: self.preset,
            state: crate::test_state::StateOptions::default(),
            openapi: Vec::new(),
            covers_manifest: None,
            output_root: self.output_root,
            output_dir: None,
            format: self.format,
            pretty: self.pretty,
            verbose: false,
            record_network: None,
            visual: Default::default(),
        }
    }
}

pub fn looks_unreachable(err: &anyhow::Error) -> bool {
    if crate::project::is_no_session(err) {
        return true;
    }
    let text = format!("{err:#}").to_lowercase();
    text.contains("websocket")
        || text.contains("connection refused")
        || text.contains("failed to connect")
        || text.contains("os error 10061")
        || text.contains("10054")
        || text.contains("broken pipe")
}

fn execute_inner(info: &SessionInfo, options: TestOptions, selection: Selection) -> Result<()> {
    let machine = options.machine();
    options.check_output()?;
    let started_at = chrono::Utc::now().to_rfc3339();
    // A bad output path must fail before the run exists: afterwards the
    // Runner would keep it active with nobody polling.
    let results_root = options.results_root()?;
    ensure_writable_dir(options.output_dir.as_ref().unwrap_or(&results_root))?;
    if let Some(dir) = &options.record_network {
        ensure_writable_dir(dir)?;
    }
    if options.visual.visual.is_some() {
        options.visual.baseline_root()?;
    }
    let last_failed = options
        .last_failed
        .as_deref()
        .map(|run| resolve_report_path(run, &results_root))
        .transpose()?;
    let sources = ArgSources::gather(std::env::vars(), options.secrets_file.as_deref())?;
    check_versions(info, &selection.root)?;
    // Held until the run ends: a save during the run neither rebuilds the
    // app's output nor reloads the app under a spec.
    let watch_pause = WatchPause::acquire(&info.ws_url)?;
    let bundling = std::time::Instant::now();
    let bundle = bundle_test_files(
        &options.bundle_entries(&selection)?,
        &selection.identity,
        Purpose::Run,
    )?;
    if !machine {
        eprintln!(
            "{} bundled {} ({}) in {:.2}s",
            "test".cyan(),
            selection.shown.join(" "),
            human_bytes(bundle.code.len()),
            bundling.elapsed().as_secs_f64()
        );
    }

    let secrets = RunSecrets::with_sources(&options.args, &options.secret_args, sources);
    let args = secrets.spec_args();
    let mut control = run_control(&options, &info.target, &secrets)?;
    subject_control(&mut control, info, &selection.root);
    selection_controls(&mut control, &selection, last_failed.as_deref())?;
    let inputs = crate::test_contract::RunInputs::load(
        options.covers_manifest.as_deref(),
        &options.openapi,
    )?;
    inputs.add_controls(&mut control)?;
    // What reports show: file names, not the documents.
    let reported_control = crate::test_contract::reported_control(&control);
    // Isolation is settled (and a seed uploaded) before the run exists.
    let isolation =
        crate::test_state::prepare(&info.ws_url, &options.state, &selection.root, machine)?;
    if let Some(isolation) = &isolation {
        control.extend(isolation.control.iter().cloned());
    }

    let start_args = TestStartArgs {
        source: bundle.code.clone(),
        source_name: Some(bundle.bundle_name.clone()),
        timeout_ms: Some(host_budget_secs(&options) * 1000),
        args,
        control: control.clone(),
        profile: isolation
            .as_ref()
            .map(|isolation| isolation.profile.clone()),
    };
    let session = SessionRun::start(
        &info.ws_url,
        watch_pause,
        &start_args,
        options.cancel_active,
        machine,
    )
    .inspect_err(|_| {
        if let Some(isolation) = &isolation {
            isolation.discard_seed();
        }
    })?;
    let run_id = session.run().run_id().to_string();
    // Released after saving; any other way out discards the host's copy.
    let retained_profile = isolation
        .as_ref()
        .and_then(|isolation| isolation.retained(&run_id));
    if !machine {
        let budget = match options.timeout_secs {
            Some(secs) => format!("timeout {secs}s"),
            None => format!(
                "budget max({DEFAULT_MIN_BUDGET_SECS}s, {DEFAULT_BUDGET_PER_SPEC_SECS}s per test)"
            ),
        };
        eprintln!(
            "{} {} · run {} started ({budget})",
            "test".cyan(),
            info.target,
            run_id,
        );
        if let Some(seed) = control.get("shuffle") {
            eprintln!(
                "{} shuffled with seed {seed}; reproduce with --shuffle={seed}",
                "test".cyan()
            );
        }
        let mock = match options.own_mocks() {
            Some(mode) => Some(format!("mock: {mode} (lxdev test --mock)")),
            None => run_mock_line(&info.ws_url),
        };
        if let Some(line) = mock {
            eprintln!("{} {line}", "test".cyan());
        }
    }

    let output_dir = match &options.output_dir {
        Some(dir) => dir.clone(),
        None => results_root.join(&run_id),
    };

    std::fs::create_dir_all(&output_dir)
        .with_context(|| format!("failed to create {}", output_dir.display()))?;
    let polled = poll_until_terminal(
        info,
        session.run(),
        &output_dir,
        machine,
        options.verbose,
        options.output() == OutputFormat::Jsonl,
        session.interrupts(),
        Duration::from_secs(host_budget_secs(&options)),
        &secrets,
    );
    let interrupted = session.interrupted();
    // Cancel (once) unless the host already finished the run; the watcher
    // stays paused until the reports are written.
    let watch_pause = session.end_run();
    let mut outcome = polled?;
    if !options.pass_with_no_tests
        && let Some(result) = outcome.result.as_mut()
        && result.report.as_ref().is_some_and(|r| r.total == 0)
    {
        outcome.state = TestRunState::Failed;
        result.error = Some(TestRunError {
            name: "NoTestsMatched".into(),
            message:
                "No tests matched this selection; use --pass-with-no-tests only when intentional"
                    .into(),
            stack: None,
            causes: vec![],
            detail: Default::default(),
        });
    }

    // Run-level work first: whatever fails here belongs in every report, so
    // no report is written before it is done.
    if let Some(dir) = &options.record_network {
        match crate::test_network::save_recorded_scenarios(dir, &outcome.artifacts) {
            Ok(written) if !machine => eprintln!(
                "{} recorded {} network scenario(s) in {}",
                "test".cyan(),
                written.len(),
                dir.display()
            ),
            Ok(_) => {}
            Err(error) => outcome
                .run_errors
                .push(format!("--record-network: {error:#}")),
        }
    }
    let visual = options.visual.visual.and_then(|mode| {
        let run = crate::test_visual::Run {
            output_dir: &output_dir,
            target: &info.target,
            args: &options.visual,
            run_id: &run_id,
        };
        let sidecars = crate::test_visual::sidecars(&outcome.artifacts);
        match crate::test_visual::process(&run, &sidecars) {
            Ok(summary) => {
                outcome.run_errors.extend(summary.failures());
                Some((mode, summary))
            }
            Err(error) => {
                outcome.run_errors.push(format!("--visual: {error:#}"));
                None
            }
        }
    });
    if let Some(isolation) = &isolation
        && let Err(error) = isolation.finish(
            retained_profile,
            outcome.state,
            outcome.partial || !outcome.run_errors.is_empty(),
            machine,
        )
    {
        outcome
            .run_errors
            .push(format!("--profile-save: {error:#}"));
    }

    // Then every report, once. A report that cannot be written (a full disk)
    // still leaves the smallest one that says why.
    let finished = FinishedRun {
        output_dir: &output_dir,
        run_id: &run_id,
        started_at: &started_at,
        meta_args: secrets.meta_args(),
        control: &reported_control,
        framework: outcome
            .result
            .as_ref()
            .and_then(|r| r.report.as_ref())
            .map(|framework| report_value(framework, &bundle)),
        manifest: inputs.manifest_entries(),
    };
    if let Err(error) = write_reports(&finished, &mut outcome, write_file) {
        outcome
            .run_errors
            .push(format!("the reports could not be written: {error:#}"));
        if let Err(error) = write_minimal_report(&finished, &outcome, write_file) {
            eprintln!(
                "{} not even a minimal report.json could be written to {}: {error:#}",
                "error".red(),
                output_dir.display()
            );
        }
    }
    if let Some((mode, summary)) = &visual {
        if let Err(error) = crate::test_visual::write_report(&output_dir, summary, *mode) {
            eprintln!(
                "{} the visual report could not be written: {error:#}",
                "error".red()
            );
        }
        if !machine {
            crate::test_visual::print(summary, *mode, &output_dir);
        }
    }
    let rerun = Rerun::new(info, &selection, &options, &secrets);
    let reruns = record_rerun(
        &output_dir.join("report.json"),
        &rerun,
        &options.run_settings(),
    );
    // The run is over: saves made meanwhile rebuild once, now.
    drop(watch_pause);
    // Last, `latest` in the results root names the finished run wherever it
    // went.
    update_latest(&results_root, &output_dir);
    report(
        &outcome,
        &bundle,
        &run_id,
        &output_dir,
        &options,
        &rerun,
        &reruns,
    );
    if !machine && needs_recovery(&outcome, interrupted) {
        eprintln!(
            "{} the app under test may be in the background (screen locked?) or not running; \
             unlock the device or bring it to the foreground, else restart it with \
             `lxdev app restart`",
            "Recover:".yellow()
        );
    }
    std::process::exit(exit_code(&outcome, interrupted));
}

/// Writes one report file. Swappable so tests can fill the disk.
type WriteFile = fn(&Path, &[u8]) -> std::io::Result<()>;

fn write_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::write(path, bytes)
}

/// What the reports of a finished run are written from.
struct FinishedRun<'a> {
    output_dir: &'a Path,
    run_id: &'a str,
    started_at: &'a str,
    /// Masked `--arg` values.
    meta_args: HashMap<String, String>,
    control: &'a HashMap<String, String>,
    /// The framework's result, when the runtime returned one without
    /// sending its own report.json.
    framework: Option<serde_json::Value>,
    manifest: Option<&'a [crate::test_contract::ManifestEntry]>,
}

/// Write report.json, report.html and junit.xml from the finished outcome,
/// run-level errors included, and list them among the artifacts.
fn write_reports(run: &FinishedRun, outcome: &mut Outcome, write: WriteFile) -> Result<()> {
    let output_dir = run.output_dir;
    let has = |outcome: &Outcome, wanted: &str| {
        outcome.artifacts.iter().any(|(name, _, _)| name == wanted)
    };
    if !has(outcome, "report.json") {
        if let Some(mut value) = run.framework.clone() {
            value["schema_version"] = json!(1);
            value["partial"] = json!(outcome.partial);
            value["meta"] = json!({"started_at": run.started_at, "duration_ms": value["duration_ms"], "args": run.meta_args, "run": run.control});
            value["framework"] = json!({"name":"test framework", "version":"unknown"});
            if let Some(cases) = value["cases"].as_array_mut() {
                for case in cases {
                    if case.get("id").is_none() {
                        case["id"] = case["full_name"].clone();
                    }
                    if case.get("title").is_none() {
                        case["title"] = case["name"].clone();
                    }
                    for field in ["steps", "assertions", "attachments", "covers"] {
                        if case.get(field).is_none() {
                            case[field] = json!([]);
                        }
                    }
                }
            }
            let path = output_dir.join("report.json");
            write(&path, &serde_json::to_vec_pretty(&value)?)
                .with_context(|| format!("failed to write {}", path.display()))?;
        } else {
            outcome.partial = true;
            write_partial_report(
                output_dir,
                run.run_id,
                &run.meta_args,
                run.control,
                run.started_at,
                outcome
                    .result
                    .as_ref()
                    .map(|r| r.duration_ms)
                    .unwrap_or_default(),
                &outcome.streamed,
                write,
            )?;
        }
    }
    // A report page lxdev withheld for carrying a secret is missing here too.
    let run_error = outcome.result.as_ref().is_some_and(|r| r.error.is_some());
    if outcome.partial
        || run_error
        || !outcome.run_errors.is_empty()
        || !has(outcome, "report.html")
        || !has(outcome, "junit.xml")
    {
        complete_client_reports(output_dir, run.run_id, outcome, write)?;
        crate::test_contract::refresh_report_file(&output_dir.join("report.json"), run.manifest)?;
    }
    for name in ["report.json", "report.html", "junit.xml"] {
        let path = output_dir.join(name);
        if path.exists() && !has(outcome, name) {
            let bytes = std::fs::metadata(&path)?.len() as usize;
            outcome.artifacts.push((name.into(), path, bytes));
        }
    }
    Ok(())
}

/// The smallest report.json that still says what happened: the run, its
/// counts, and why the full reports are missing. No cases.
fn write_minimal_report(run: &FinishedRun, outcome: &Outcome, write: WriteFile) -> Result<()> {
    let count = |wanted: &str| {
        outcome
            .streamed
            .iter()
            .filter(|case| case.status.map(TestCaseStatus::as_str) == Some(wanted))
            .count()
    };
    let value = json!({
        "schema_version": 1,
        "partial": true,
        "run_id": run.run_id,
        "state": outcome.state.as_str(),
        "meta": { "started_at": run.started_at },
        "total": outcome.streamed.len(),
        "passed": count("passed"),
        "failed": count("failed"),
        "skipped": count("skipped"),
        "xfail": count("xfail"),
        "xpass": count("xpass"),
        "timeout": count("timeout"),
        "error": outcome.result.as_ref().and_then(|r| r.error.as_ref()),
        "run_errors": outcome.run_errors.iter().map(|message| json!({ "message": message })).collect::<Vec<_>>(),
        "cases": [],
    });
    let path = run.output_dir.join("report.json");
    write(&path, &serde_json::to_vec(&value)?)
        .with_context(|| format!("failed to write {}", path.display()))
}

/// How long a `lxdev test list` run may take: it only loads the tests.
const LIST_TIMEOUT: Duration = Duration::from_secs(60);

/// `lxdev test list`: the runtime loads the tests and selects them as for
/// a run, then returns the selection without running it. No results are
/// written and `latest` stays.
fn list(info: &SessionInfo, options: &TestOptions, selection: &Selection) -> Result<()> {
    let machine = options.machine();
    if options.output() == OutputFormat::Jsonl {
        return Err(crate::test_select::usage(
            "`lxdev test list` prints text or --format json",
        ));
    }
    let last_failed = options
        .last_failed
        .as_deref()
        .map(|run| resolve_report_path(run, &options.results_root()?))
        .transpose()?;
    check_versions(info, &selection.root)?;
    // Listing loads every module, so it holds the watcher like a run: a save
    // meanwhile must not reload the app under the modules' top-level code.
    let watch_pause = WatchPause::acquire(&info.ws_url)?;
    let bundle = bundle_test_files(
        &options.bundle_entries(selection)?,
        &selection.identity,
        Purpose::List,
    )?;
    let secrets = RunSecrets::with_sources(
        &options.args,
        &options.secret_args,
        ArgSources::gather(std::env::vars(), options.secrets_file.as_deref())?,
    );
    let mut control = run_control(options, &info.target, &secrets)?;
    subject_control(&mut control, info, &selection.root);
    selection_controls(&mut control, selection, last_failed.as_deref())?;
    let start_args = TestStartArgs {
        source: bundle.code.clone(),
        source_name: Some(bundle.bundle_name.clone()),
        timeout_ms: Some(LIST_TIMEOUT.as_millis() as u64),
        args: secrets.spec_args(),
        control,
        profile: None,
    };
    let session = SessionRun::start(
        &info.ws_url,
        watch_pause,
        &start_args,
        options.cancel_active,
        machine,
    )?;
    let run = session.run();
    let deadline = Instant::now() + LIST_TIMEOUT + WATCHDOG_GRACE;
    let mut after_seq = 0;
    let poll = loop {
        if session.interrupted() {
            // Stuck top-level code must not keep the session's run slot.
            run.cancel("client_interrupt");
            let ended = wait_until_terminal(&info.ws_url, run.run_id(), CANCEL_GRACE);
            drop(session);
            eprintln!(
                "{} interrupted; {}",
                "test".cyan(),
                if ended.is_some() {
                    "cancelled the listing"
                } else {
                    "asked the host to cancel the listing"
                }
            );
            std::process::exit(130);
        }
        let polled = execute_poll(
            &info.ws_url,
            &TestPollArgs {
                run_id: run.run_id().to_string(),
                after_seq,
            },
            poll_wait(Instant::now(), deadline),
            &|| session.interrupted(),
        );
        let poll = match polled {
            Ok(poll) => poll,
            Err(_) if session.interrupted() => continue,
            Err(error) => return Err(error),
        };
        after_seq = poll
            .events
            .iter()
            .map(|event| event.seq)
            .fold(after_seq, u64::max);
        if poll.state.is_terminal() {
            run.settled();
            break poll;
        }
        if Instant::now() >= deadline {
            bail!(
                "listing the tests took longer than {}s",
                LIST_TIMEOUT.as_secs()
            );
        }
        std::thread::sleep(POLL_INTERVAL);
    };
    let result = poll.result.unwrap_or(TestRunResult {
        duration_ms: 0,
        error: None,
        report: None,
    });
    if let Some(error) = &result.error {
        let stack = error
            .stack
            .as_deref()
            .map(|stack| format!("\n{}", bundle.remap_stack(stack).0))
            .unwrap_or_default();
        bail!("{}: {}{stack}", error.name, error.message);
    }
    let listed = result
        .report
        .as_ref()
        .and_then(|report| report.detail.get("listed"))
        .and_then(|listed| listed.as_array())
        .ok_or_else(|| {
            anyhow!(
                "the run returned no listing ({}); is @lingxia/test as new as lxdev?",
                poll.state.as_str()
            )
        })?;
    let cwd = std::env::current_dir()?;
    let specs: Vec<serde_json::Value> = listed
        .iter()
        .map(|spec| {
            let file = spec["file"].as_str().unwrap_or_default();
            let mut spec = spec.clone();
            spec["file"] = json!(crate::test_select::display_path(
                &selection.root.join(file),
                &cwd
            ));
            spec
        })
        .collect();
    if machine {
        let value = json!({ "schema_version": 1, "kind": "list", "specs": specs });
        let encoded = if options.pretty {
            serde_json::to_string_pretty(&value)
        } else {
            serde_json::to_string(&value)
        }?;
        println!("{encoded}");
        return Ok(());
    }
    print!("{}", crate::test_select::format_listing(&specs));
    match specs.len() {
        0 => eprintln!("{} no tests match this selection", "test".cyan()),
        1 => eprintln!("{} 1 test", "test".cyan()),
        n => eprintln!("{} {n} tests", "test".cyan()),
    }
    Ok(())
}

/// `lxdev test list` with no session running: bundle the files (which
/// runs the bundle-time checks), then list the test calls as the source
/// states them. Says so, because a computed title, id or tag, or a test
/// registered in a loop, is only known to a run.
pub fn list_offline(options: &TestOptions, selection: &Selection, asked: bool) -> Result<()> {
    options.check_output()?;
    let machine = options.machine();
    if options.output() == OutputFormat::Jsonl {
        return Err(crate::test_select::usage(
            "`lxdev test list` prints text or --format json",
        ));
    }
    let ids = options
        .last_failed
        .as_deref()
        .map(|run| resolve_report_path(run, &options.results_root()?))
        .transpose()?
        .map(|report| failed_ids(&report))
        .transpose()?;
    let ids = match (ids, options.id.len() > 1) {
        (Some(failed), true) => Some(
            failed
                .into_iter()
                .filter(|id| options.id.contains(id))
                .collect(),
        ),
        (None, true) => Some(options.id.clone()),
        (ids, false) => ids,
    };
    // Specs register from every module the entries import, not only the entries.
    let bundle = bundle_test_files(
        &options.bundle_entries(selection)?,
        &selection.identity,
        Purpose::List,
    )?;
    let filters = crate::test_offline::Filters::new(
        options.grep.as_deref(),
        match options.id.as_slice() {
            [id] => Some(id.as_str()),
            _ => None,
        },
        ids,
        &options.tags,
        options.shard.as_deref(),
        selection.locations.clone(),
        options.forbid_only,
    )?;
    let cwd = std::env::current_dir()?;
    let specs = crate::test_offline::list(&bundle.sources, &selection.root, &cwd, &filters)?;
    let inexact = specs.iter().filter(|spec| !spec.exact).count();
    if machine {
        let value = json!({
            "schema_version": 1,
            "kind": "list",
            "offline": true,
            "specs": specs.iter().map(crate::test_offline::to_json).collect::<Vec<_>>(),
        });
        let encoded = if options.pretty {
            serde_json::to_string_pretty(&value)
        } else {
            serde_json::to_string(&value)
        }?;
        println!("{encoded}");
        return Ok(());
    }
    let rows: Vec<serde_json::Value> = specs
        .iter()
        .map(crate::test_offline::to_listing_row)
        .collect();
    print!("{}", crate::test_select::format_listing(&rows));
    let count = match specs.len() {
        0 => "no tests match this selection".to_string(),
        1 => "1 test".to_string(),
        n => format!("{n} tests"),
    };
    eprintln!(
        "{} {count}, listed offline from the source{}",
        "test".cyan(),
        if asked {
            ""
        } else {
            " (no session is running)"
        }
    );
    if inexact > 0 {
        eprintln!(
            "{} {inexact} marked ~: a computed title, id or tag, or registered in a loop; a run \
             may list them differently. With `lingxia dev` running, `lxdev test list` is exact",
            "test".cyan()
        );
    }
    Ok(())
}

/// The process exit code of a finished run (see the `--help` table).
fn exit_code(outcome: &Outcome, interrupted: bool) -> i32 {
    match outcome.state {
        TestRunState::Passed if !outcome.partial && outcome.run_errors.is_empty() => 0,
        TestRunState::Cancelled if interrupted => 130,
        _ => 1,
    }
}

/// Whether the run ended in a way that can leave the app under test closed
/// or wedged: the runtime could not reopen it, or the run itself broke.
fn needs_recovery(outcome: &Outcome, interrupted: bool) -> bool {
    outcome.app_not_live
        || (!interrupted
            && matches!(
                outcome.state,
                TestRunState::TimedOut | TestRunState::InternalError
            ))
}

/// Refuse a session whose dev protocol this lxdev does not speak, and a
/// project outside the build window or inconsistent with itself. See
/// `lingxia doctor --project`.
pub(crate) fn check_versions(info: &SessionInfo, entry: &Path) -> Result<()> {
    use crate::project::SessionState;
    use lingxia_control_protocol::dev_session::compat;
    let name = if info.target == "lxapp" {
        "Runner"
    } else {
        "host"
    };
    let mut errors = Vec::new();
    let probe = crate::project::probe_session(info);
    let session = match probe.runtime_build {
        Some(build) => compat::check_session("lxdev", name, Some(build.protocol)),
        None if probe.state == SessionState::Ready => compat::check_session("lxdev", name, None),
        None => Ok(()),
    };
    if let Err(skew) = session {
        errors.push(skew.to_string());
    }
    if let Some(tool) = compat::line(env!("LXDEV_BUILD_VERSION")) {
        errors.extend(compat::project_errors(
            &compat::owning_project_root(entry),
            tool,
        ));
    }
    if errors.is_empty() {
        return Ok(());
    }
    Err(anyhow!("{}", errors.join("\n")))
}

/// Pauses the dev session's source watcher for this run (see
/// `session.watch.pause`). Every way out resumes it: the drop, the host
/// seeing the bound run end, and — for a client killed outright — the lease
/// lapsing.
struct WatchPause {
    ws_url: String,
    lease: String,
    held: bool,
}

/// Longer than one poll's wait, which is how the host renews a bound lease.
const WATCH_LEASE_TTL: Duration = Duration::from_secs(300);

impl WatchPause {
    /// A session that cannot pause its watcher fails the run: a save during
    /// it would rebuild and reload the app under a test.
    fn acquire(ws_url: &str) -> Result<Self> {
        let lease = format!(
            "lxdev-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or_default()
        );
        Self::pause(ws_url, &lease, None)
            .context("the dev session did not pause its source watcher for the run")?;
        Ok(Self {
            ws_url: ws_url.to_string(),
            lease,
            held: true,
        })
    }

    fn pause(ws_url: &str, lease: &str, run_id: Option<&str>) -> Result<()> {
        execute_command(
            ws_url,
            methods::session::watch::PAUSE,
            serde_json::to_value(lingxia_control_protocol::dev_session::WatchPauseArgs {
                lease: lease.to_string(),
                ttl_ms: WATCH_LEASE_TTL.as_millis() as u64,
                run_id: run_id.map(str::to_string),
            })
            .ok(),
        )
        .map(|_| ())
    }

    /// Tie the lease to the started run: its polls renew it, its end
    /// releases it.
    fn bind(&self, run_id: &str) {
        if self.held {
            // A failed renewal is not fatal: the lease still covers the
            // run until its TTL, and every poll renews it on the host.
            let _ = Self::pause(&self.ws_url, &self.lease, Some(run_id));
        }
    }

    fn lease(&self) -> &str {
        &self.lease
    }
}

impl Drop for WatchPause {
    fn drop(&mut self) {
        if std::mem::replace(&mut self.held, false) {
            resume_watch(&self.ws_url, &self.lease);
        }
    }
}

fn resume_watch(ws_url: &str, lease: &str) {
    let _ = execute_command(
        ws_url,
        methods::session::watch::RESUME,
        serde_json::to_value(lingxia_control_protocol::dev_session::WatchResumeArgs {
            lease: lease.to_string(),
        })
        .ok(),
    );
}

/// `meta.run_settings` of report.json: see `TestOptions::run_settings`.
pub const RUN_SETTINGS_KEY: &str = "run_settings";

/// `--last-failed` of a run in which nothing failed: say so and start no
/// run — `latest` keeps pointing at that run. `true` when that is the case.
pub fn nothing_to_rerun(options: &TestOptions) -> Result<bool> {
    let Some(last) = &options.last_failed else {
        return Ok(false);
    };
    let report = resolve_report_path(last, &options.results_root()?)?;
    if !failed_ids(&report)?.is_empty() {
        return Ok(false);
    }
    let run_dir = report.parent().unwrap_or(Path::new("."));
    if options.machine() {
        let envelope = json!({
            "schema_version": 1,
            "kind": "result",
            "state": "nothing_to_rerun",
            "partial": false,
            "previous_run": run_dir.display().to_string(),
        });
        println!("{envelope}");
    } else {
        eprintln!(
            "{} No failed tests in {}; nothing to rerun",
            "test".cyan(),
            run_dir.display()
        );
    }
    Ok(true)
}

/// `--changed` / `--changed-since`: narrow the selection and say why.
/// `true` when no test is affected, which is said instead and starts
/// nothing.
pub fn nothing_changed(
    options: &TestOptions,
    selection: &mut Selection,
    cwd: &Path,
) -> Result<bool> {
    if !options.changed && options.changed_since.is_none() {
        return Ok(false);
    }
    let found = crate::test_changed::narrow(
        selection,
        options.changed_since.as_deref(),
        &options.openapi,
    )?;
    let empty = found.is_empty();
    if options.machine() {
        if empty {
            let show = |files: &[PathBuf]| {
                files
                    .iter()
                    .map(|file| crate::test_select::display_path(file, cwd))
                    .collect::<Vec<_>>()
            };
            let envelope = json!({
                "schema_version": 1,
                "kind": "result",
                "state": "nothing_changed",
                "partial": false,
                "changed": show(&found.changes.files),
                "unaffected": show(&found.unaffected),
            });
            println!("{envelope}");
        }
    } else {
        eprintln!(
            "{} {}",
            "test".cyan(),
            crate::test_changed::describe(&found, cwd)
        );
        if empty {
            eprintln!("{} No test is affected; nothing to run", "test".cyan());
        }
    }
    Ok(empty)
}

/// `--last-failed` / `lxdev test report` input: `latest` (in `results_root`),
/// a run directory, or a report.json.
pub(crate) fn resolve_report_path(path: &Path, results_root: &Path) -> Result<PathBuf> {
    let run_dir = if path == Path::new(LATEST) {
        read_latest(results_root).ok_or_else(|| {
            anyhow!(
                "no previous run: {} does not exist yet (pass a report.json or run directory)",
                results_root.join(LATEST).display()
            )
        })?
    } else {
        path.to_path_buf()
    };
    let report = if run_dir.is_dir() {
        run_dir.join("report.json")
    } else {
        run_dir
    };
    if !report.is_file() {
        bail!("{} does not exist", report.display());
    }
    Ok(report)
}

/// The ids of the tests that failed in `report`.
pub(crate) fn failed_ids(report: &Path) -> Result<Vec<String>> {
    let previous: serde_json::Value = serde_json::from_slice(
        &std::fs::read(report).with_context(|| format!("cannot read {}", report.display()))?,
    )
    .with_context(|| format!("{} is not a report", report.display()))?;
    Ok(previous["cases"]
        .as_array()
        .ok_or_else(|| anyhow!("{} has no cases", report.display()))?
        .iter()
        .filter(|c| matches!(c["status"].as_str(), Some("failed" | "timeout" | "xpass")))
        .filter_map(|c| c["id"].as_str().map(str::to_string))
        .collect())
}

/// Point `<root>/latest` at `run_dir`: a symlink, or on Windows (where one
/// needs a privilege) a file holding the path. Not when the run went into
/// the root itself (`--output-dir` naming it), which would point at itself.
fn update_latest(root: &Path, run_dir: &Path) {
    let link = root.join(LATEST);
    let target = std::fs::canonicalize(run_dir).unwrap_or_else(|_| run_dir.to_path_buf());
    let _ = std::fs::create_dir_all(root);
    if std::fs::canonicalize(root).is_ok_and(|root| root == target) {
        return;
    }
    if let Ok(meta) = std::fs::symlink_metadata(&link) {
        if meta.is_dir() {
            // Somebody's real directory: leave it alone.
            return;
        }
        let _ = std::fs::remove_file(&link);
    }
    #[cfg(unix)]
    {
        let _ = std::os::unix::fs::symlink(&target, &link);
    }
    #[cfg(not(unix))]
    {
        let _ = std::fs::write(&link, target.to_string_lossy().as_bytes());
    }
}

/// The run directory `<root>/latest` points at.
fn read_latest(root: &Path) -> Option<PathBuf> {
    let link = root.join(LATEST);
    let meta = std::fs::symlink_metadata(&link).ok()?;
    if meta.file_type().is_symlink() || meta.is_dir() {
        return std::fs::canonicalize(&link).ok();
    }
    let text = std::fs::read_to_string(&link).ok()?;
    let path = PathBuf::from(text.trim());
    path.is_dir().then_some(path)
}

/// Specs find controls by their English names unless they pick a language.
const DEFAULT_LOCALE: &str = "en-US";

/// `control.app`: the lxapp whose tests these are, when the session runs it attached (`lingxia
/// dev listen`) or as its content. The run tests it, not whichever lxapp is in front.
fn subject_control(control: &mut HashMap<String, String>, info: &SessionInfo, root: &Path) {
    let app_id = lingxia_control_protocol::dev_session::select::lxapp_dir(info, root)
        .and_then(|dir| std::fs::read_to_string(dir.join("lxapp.json")).ok())
        .and_then(|manifest| serde_json::from_str::<serde_json::Value>(&manifest).ok())
        .and_then(|manifest| manifest["appId"].as_str().map(str::to_string));
    if let Some(app_id) = app_id {
        control.insert("app".to_string(), app_id);
    }
}

/// lxdev's run controls, sent apart from the test's args so a user `--arg`
/// can never steer the run.
fn run_control(
    options: &TestOptions,
    target: &str,
    secrets: &RunSecrets,
) -> Result<HashMap<String, String>> {
    let mut control = HashMap::new();
    control.insert("platform".to_string(), target.to_string());
    control.insert("retries".to_string(), options.retries.to_string());
    control.insert("locale".to_string(), options.locale.clone());
    if let Some(mock) = options.own_mocks() {
        control.insert("mock".to_string(), mock.to_string());
    }
    match options.timeout_secs {
        Some(secs) => {
            control.insert("budgetMs".to_string(), (secs * 1000).to_string());
        }
        None => {
            control.insert(
                "budgetPerSpecMs".to_string(),
                (DEFAULT_BUDGET_PER_SPEC_SECS * 1000).to_string(),
            );
            control.insert(
                "budgetMinMs".to_string(),
                (DEFAULT_MIN_BUDGET_SECS * 1000).to_string(),
            );
            control.insert(
                "budgetMaxMs".to_string(),
                (MAX_TIMEOUT_SECS * 1000).to_string(),
            );
        }
    }
    if let Some(shuffle) = options.shuffle {
        control.insert("shuffle".to_string(), shuffle.resolve().to_string());
    }
    if options.repeat_each > 1 {
        control.insert("repeatEach".to_string(), options.repeat_each.to_string());
    }
    if let Some(keys) = secrets.secret_keys_json() {
        control.insert(SECRET_ARGS_KEY.to_string(), keys);
    }
    if let Some(mode) = options.visual.control() {
        control.insert("visual".to_string(), mode.to_string());
    }
    if let Some(grep) = &options.grep {
        control.insert("grep".to_string(), grep.clone());
    }
    if let Some(shard) = &options.shard {
        control.insert("shard".to_string(), shard.clone());
    }
    if !options.tags.is_empty() {
        control.insert("tags".to_string(), serde_json::to_string(&options.tags)?);
    }
    if options.pass_with_no_tests {
        control.insert("passWithNoTests".to_string(), "1".to_string());
    }
    match options.id.as_slice() {
        [] => {}
        [id] => {
            control.insert("id".to_string(), id.clone());
        }
        ids => {
            control.insert("ids".to_string(), serde_json::to_string(ids)?);
        }
    }
    if options.forbid_only {
        control.insert("forbidOnly".to_string(), "1".to_string());
    }
    if options.record_network.is_some() {
        control.insert("recordNetwork".to_string(), "1".to_string());
    }
    Ok(control)
}

/// The controls that narrow a run beyond its flags: the `FILE:LINE` ranges,
/// and the ids `--last-failed` reruns.
fn selection_controls(
    control: &mut HashMap<String, String>,
    selection: &Selection,
    last_failed: Option<&Path>,
) -> Result<()> {
    if let Some(locations) = &selection.locations {
        control.insert("locations".to_string(), serde_json::to_string(locations)?);
    }
    if let Some(report) = last_failed {
        let mut ids = failed_ids(report)?;
        // Repeated `--id` narrows the rerun to those of them that failed.
        if let Some(wanted) = control.get("ids") {
            let wanted: Vec<String> = serde_json::from_str(wanted)?;
            ids.retain(|id| wanted.contains(id));
        }
        control.insert("ids".to_string(), serde_json::to_string(&ids)?);
    }
    Ok(())
}

/// A run polled this recently still has a client reading it.
const LIVE_CLIENT_WINDOW: Duration = Duration::from_secs(15);

/// The run holding the session, as the host describes it.
struct HeldRun {
    run_id: String,
    detail: TestActiveRun,
}

impl HeldRun {
    fn new(detail: TestActiveRun) -> Self {
        Self {
            run_id: detail.run_id.clone(),
            detail,
        }
    }

    fn describe(&self) -> String {
        let polled = match self.detail.since_last_poll_ms {
            Some(ms) => format!("last polled {} ago", human_age(ms)),
            None => "never polled".to_string(),
        };
        format!(
            "run {} (started {} ago, {polled})",
            self.run_id,
            human_age(self.detail.age_ms)
        )
    }

    /// A client is still polling it: cancelling would pull the run out from
    /// under a live `lxdev test`.
    fn owned_by_live_client(&self) -> bool {
        self.detail
            .since_last_poll_ms
            .is_some_and(|ms| Duration::from_millis(ms) < LIVE_CLIENT_WINDOW)
    }

    fn refuse_if_live(&self) -> Result<()> {
        if self.owned_by_live_client() {
            bail!(
                "{} is still being polled, so the `lxdev test` that started it is running. \
                 Stop that client instead (Ctrl-C cancels its run), or wait for it to finish.",
                self.describe()
            );
        }
        Ok(())
    }
}

fn human_age(ms: u64) -> String {
    let secs = ms / 1000;
    match secs {
        0..60 => format!("{secs}s"),
        60..3600 => format!("{}m {}s", secs / 60, secs % 60),
        _ => format!("{}h {}m", secs / 3600, (secs % 3600) / 60),
    }
}

/// The run a refused `session.test.start` names, from the error's data.
fn held_run(error: &anyhow::Error) -> Option<HeldRun> {
    let command = error.downcast_ref::<CommandError>()?;
    if command.code != RUN_IN_PROGRESS {
        return None;
    }
    serde_json::from_value::<TestActiveRun>(command.data.clone()?)
        .ok()
        .map(HeldRun::new)
}

/// The host refuses a second run while one is active, which is what keeps a
/// dead run's actions from landing in a live fixture. But a client that dies
/// mid-run leaves that run active with nobody polling it, and it then holds the
/// session for the rest of its own budget. Recover deliberately rather than
/// silently: name the stuck run, and cancel it only when asked to — and never
/// one a live client is still polling.
fn start_run(
    ws_url: &str,
    args: &TestStartArgs,
    cancel_active: bool,
    machine: bool,
) -> Result<TestStartResponse> {
    let first = execute_typed::<_, TestStartResponse>(ws_url, methods::session::test::START, args);
    let Err(error) = first else {
        return first;
    };
    let Some(held) = held_run(&error) else {
        return Err(error);
    };
    if !cancel_active {
        return Err(anyhow!(
            "{} holds this session. A run stays active until it ends or its budget expires, \
             so an earlier `lxdev test` whose client died can still hold it. Re-run with \
             `--cancel-active` to cancel it and start, or `lxdev test cancel` to only \
             release it.",
            held.describe()
        ));
    }
    held.refuse_if_live()?;
    if !machine {
        eprintln!(
            "{} cancelling abandoned {}…",
            "test".cyan(),
            held.describe()
        );
    }
    send_cancel(ws_url, &held.run_id, "superseded_by_new_run");
    // The host retires a cancelled run once it reaches a terminal state, so the
    // next start has to wait for that rather than race it.
    let deadline = std::time::Instant::now() + CANCEL_GRACE;
    loop {
        match execute_typed::<_, TestStartResponse>(ws_url, methods::session::test::START, args) {
            Ok(started) => return Ok(started),
            Err(retry) => {
                if held_run(&retry).is_none() || std::time::Instant::now() >= deadline {
                    return Err(retry);
                }
                std::thread::sleep(POLL_INTERVAL);
            }
        }
    }
}

/// The session's selection the specs see, for the run header, per app with
/// several; `None` when the host has no mocks loaded (or no test runtime).
fn run_mock_line(ws_url: &str) -> Option<String> {
    let status = crate::network::call(ws_url, methods::session::network::MOCK_STATUS, None).ok()?;
    run_mock_text(&status)
}

fn run_mock_text(status: &serde_json::Value) -> Option<String> {
    if let Some(line) = crate::mock::blocked_without_handlers(status) {
        return Some(line);
    }
    let apps = status["apps"].as_array()?;
    let parts: Vec<String> = apps
        .iter()
        .map(|app| {
            let selection = app["selection"].as_str().unwrap_or("none — default");
            // The way back is `lxdev mock`'s business, not the run's.
            let selection = selection
                .strip_suffix("; lxdev mock reset to return")
                .unwrap_or(selection);
            if apps.len() > 1 {
                format!("{}: {selection}", app["appid"].as_str().unwrap_or("?"))
            } else {
                selection.to_string()
            }
        })
        .collect();
    (!parts.is_empty()).then(|| format!("mock: {}", parts.join(" · ")))
}

/// Create `dir` and prove a file can be written in it.
fn ensure_writable_dir(dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir)
        .with_context(|| format!("output directory {} cannot be created", dir.display()))?;
    let probe = dir.join(format!(".lxdev-write-probe-{}", std::process::id()));
    std::fs::write(&probe, b"")
        .with_context(|| format!("output directory {} is not writable", dir.display()))?;
    let _ = std::fs::remove_file(&probe);
    Ok(())
}

/// Best effort: the session may already be gone, and nothing else can be done
/// about a run we are abandoning anyway.
fn send_cancel(ws_url: &str, run_id: &str, reason: &str) -> Option<TestCancelResponse> {
    execute_typed::<_, TestCancelResponse>(
        ws_url,
        methods::session::test::CANCEL,
        &TestCancelArgs {
            run_id: run_id.to_string(),
            reason: Some(reason.to_string()),
        },
    )
    .ok()
}

/// A started run the client still owes the Runner an ending for. Dropping it
/// without [`ActiveRun::settled`] cancels the run, so every way out of the
/// poll loop — including `?` and panics — releases the session lock.
struct ActiveRun {
    ws_url: String,
    run_id: String,
    settled: std::cell::Cell<bool>,
}

impl ActiveRun {
    fn new(ws_url: &str, run_id: &str) -> Self {
        Self {
            ws_url: ws_url.to_string(),
            run_id: run_id.to_string(),
            settled: std::cell::Cell::new(false),
        }
    }

    fn run_id(&self) -> &str {
        &self.run_id
    }

    /// The host reported a terminal state; there is nothing left to cancel.
    fn settled(&self) {
        self.settled.set(true);
    }

    /// Cancel now with a specific reason; the drop will not cancel again.
    fn cancel(&self, reason: &str) {
        if !self.settled.replace(true) {
            send_cancel(&self.ws_url, &self.run_id, reason);
        }
    }
}

impl Drop for ActiveRun {
    fn drop(&mut self) {
        self.cancel("client_gave_up");
    }
}

/// One run on the session, from the watch lease to its end — what `lxdev
/// test` and `lxdev test list` share, so they differ only in what they start and
/// what they make of the result. The watcher is paused before the bundle is
/// built and stays paused until the caller lets go; the run is cancelled on
/// any way out that did not see it end; the first Ctrl-C asks the caller's
/// poll to cancel cooperatively, a second cancels, resumes the watcher and
/// exits.
struct SessionRun {
    // Field order is drop order: the run is cancelled before the watcher
    // resumes.
    run: ActiveRun,
    interrupts: Arc<AtomicUsize>,
    watch_pause: WatchPause,
}

impl SessionRun {
    fn start(
        ws_url: &str,
        watch_pause: WatchPause,
        args: &TestStartArgs,
        cancel_active: bool,
        machine: bool,
    ) -> Result<Self> {
        let start = start_run(ws_url, args, cancel_active, machine)?;
        watch_pause.bind(&start.run_id);
        // From here every early exit — `?`, a lost session, a local IO
        // error — must not leave the Runner holding this run.
        let run = ActiveRun::new(ws_url, &start.run_id);
        let interrupts = Arc::new(AtomicUsize::new(0));
        on_interrupt(InterruptTarget {
            interrupts: interrupts.clone(),
            ws_url: ws_url.to_string(),
            run_id: start.run_id.clone(),
            lease: watch_pause.lease().to_string(),
        })?;
        Ok(Self {
            run,
            interrupts,
            watch_pause,
        })
    }

    fn run(&self) -> &ActiveRun {
        &self.run
    }

    fn interrupts(&self) -> &AtomicUsize {
        &self.interrupts
    }

    fn interrupted(&self) -> bool {
        self.interrupts.load(Ordering::SeqCst) > 0
    }

    /// The run is over (cancelled now unless it ended); the watcher stays
    /// paused until the returned lease drops.
    fn end_run(self) -> WatchPause {
        let Self {
            run, watch_pause, ..
        } = self;
        drop(run);
        watch_pause
    }
}

/// What Ctrl-C (and SIGTERM/SIGHUP) acts on: the process's current session run.
struct InterruptTarget {
    interrupts: Arc<AtomicUsize>,
    ws_url: String,
    run_id: String,
    lease: String,
}

static INTERRUPT_TARGET: std::sync::Mutex<Option<InterruptTarget>> = std::sync::Mutex::new(None);
static INTERRUPT_HANDLER: std::sync::OnceLock<Result<(), String>> = std::sync::OnceLock::new();

/// Point Ctrl-C at `target`. The handler is installed once per process.
fn on_interrupt(target: InterruptTarget) -> Result<()> {
    INTERRUPT_HANDLER
        .get_or_init(|| {
            ctrlc::set_handler(|| {
                let guard = INTERRUPT_TARGET.lock().unwrap_or_else(|e| e.into_inner());
                let Some(target) = guard.as_ref() else {
                    std::process::exit(130);
                };
                if target.interrupts.fetch_add(1, Ordering::SeqCst) >= 1 {
                    send_cancel(&target.ws_url, &target.run_id, "client_interrupt");
                    resume_watch(&target.ws_url, &target.lease);
                    std::process::exit(130);
                }
            })
            .map_err(|error| error.to_string())
        })
        .clone()
        .map_err(|error| anyhow!("failed to install Ctrl-C handler: {error}"))?;
    *INTERRUPT_TARGET.lock().unwrap_or_else(|e| e.into_inner()) = Some(target);
    Ok(())
}

/// `lxdev test cancel`: ask the host which run holds the session, and cancel
/// it unless a live client is still polling it.
pub fn cancel(info: &SessionInfo, machine: bool, pretty: bool) -> Result<()> {
    check_versions(info, &std::env::current_dir()?)?;
    let active: TestActiveResponse =
        execute_typed(&info.ws_url, methods::session::test::ACTIVE, &json!({}))?;
    let held = active.run.map(HeldRun::new);
    let state = match &held {
        None => None,
        Some(held) => {
            held.refuse_if_live()?;
            if !machine {
                eprintln!("{} cancelling {}…", "test".cyan(), held.describe());
            }
            send_cancel(&info.ws_url, &held.run_id, "cancel_active");
            wait_until_terminal(&info.ws_url, &held.run_id, CANCEL_GRACE)
        }
    };
    if machine {
        let detail = held.as_ref().map(|held| &held.detail);
        let value = json!({
            "schema_version": 1,
            "kind": "cancel",
            "cancelled_run_id": held.as_ref().map(|held| held.run_id.as_str()),
            "age_ms": detail.map(|detail| detail.age_ms),
            "since_last_poll_ms": detail.and_then(|detail| detail.since_last_poll_ms),
            "state": state.map(TestRunState::as_str),
        });
        let encoded = if pretty {
            serde_json::to_string_pretty(&value)?
        } else {
            value.to_string()
        };
        println!("{encoded}");
        return Ok(());
    }
    match (&held, state) {
        (None, _) => eprintln!("{} no automation run was active", "test".cyan()),
        (Some(held), Some(state)) => {
            eprintln!(
                "{} cancelled {} ({})",
                "test".cyan(),
                held.describe(),
                state.as_str()
            )
        }
        (Some(held), None) => eprintln!(
            "{} cancel sent to {}; it has not stopped yet. It is released once its \
             current step returns or its budget expires.",
            "test".yellow(),
            held.describe()
        ),
    }
    Ok(())
}

/// Poll until the run reports a terminal state, or `grace` passes.
fn wait_until_terminal(ws_url: &str, run_id: &str, grace: Duration) -> Option<TestRunState> {
    let deadline = Instant::now() + grace;
    loop {
        let now = Instant::now();
        let polled = execute_poll(
            ws_url,
            &TestPollArgs {
                run_id: run_id.to_string(),
                after_seq: u64::MAX,
            },
            poll_wait(now, deadline),
            &|| false,
        );
        match polled {
            Ok(poll) if poll.state.is_terminal() => return Some(poll.state),
            // The run is gone (retired or unknown): nothing holds the lock.
            Err(err) if format!("{err:#}").contains("unknown automation run") => {
                return Some(TestRunState::Cancelled);
            }
            _ => {}
        }
        if Instant::now() >= deadline {
            return None;
        }
        std::thread::sleep(POLL_INTERVAL);
    }
}

struct StreamedCase {
    record: serde_json::Value,
    name: String,
    full_name: String,
    status: Option<TestCaseStatus>,
    duration_ms: u64,
    covers: Vec<String>,
    steps: Vec<serde_json::Value>,
}

struct Outcome {
    /// The runtime reported it could not reopen the app under test.
    app_not_live: bool,
    state: TestRunState,
    result: Option<TestRunResult>,
    console: Vec<(String, String)>,
    artifacts: Vec<(String, PathBuf, usize)>,
    partial: bool,
    streamed: Vec<StreamedCase>,
    /// Failures of the run itself: why it stopped before its remaining tests,
    /// or work after its cases (saving the profile, the recorded network, the
    /// reports). Every report and the exit code carry them; each case keeps
    /// its verdict.
    run_errors: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PollDeadlineStop {
    Cancelled,
    RunDeadline,
    Watchdog,
}

/// A quiet poll is not a reason to stop. These are: the user already asked to
/// cancel and the grace has passed, the run budget is over, or the hang
/// watchdog has seen no event. Cancel grace wins, then the run budget, then
/// the watchdog.
fn poll_deadline_stop(
    now: Instant,
    cancel_deadline: Option<Instant>,
    poll_deadline: Instant,
    watchdog_at: Instant,
) -> Option<PollDeadlineStop> {
    if cancel_deadline.is_some_and(|deadline| now > deadline) {
        return Some(PollDeadlineStop::Cancelled);
    }
    if now > poll_deadline {
        return Some(PollDeadlineStop::RunDeadline);
    }
    if now > watchdog_at {
        return Some(PollDeadlineStop::Watchdog);
    }
    None
}

/// The longest the runtime may spend preparing for the next case (its upstream call bound).
const PREPARATION_BOUND: Duration = Duration::from_secs(900);

/// The run's client-side deadlines. Between the runtime's `preparing` and `prepared` no case
/// runs and its deadline is paused, so the watchdog holds to the preparation bound and the
/// run's poll bound moves by the time it took.
struct RunClock {
    poll_deadline: Instant,
    preparing: Option<Instant>,
}

impl RunClock {
    fn new(poll_deadline: Instant) -> Self {
        Self {
            poll_deadline,
            preparing: None,
        }
    }

    fn note(&mut self, phase: &str, now: Instant) {
        match phase {
            "preparing" => {
                self.preparing.get_or_insert(now);
            }
            "prepared" => {
                if let Some(since) = self.preparing.take() {
                    self.poll_deadline += now.saturating_duration_since(since);
                }
            }
            _ => {}
        }
    }

    fn poll_deadline(&self, now: Instant) -> Instant {
        match self.preparing {
            Some(since) => self.poll_deadline + now.saturating_duration_since(since),
            None => self.poll_deadline,
        }
    }

    fn watchdog_at(&self, last_event_at: Instant, case_budget: Duration) -> Instant {
        match self.preparing {
            Some(since) => since + PREPARATION_BOUND + WATCHDOG_GRACE,
            None => last_event_at + case_budget + WATCHDOG_GRACE,
        }
    }
}

fn soonest_poll_deadline(
    cancel_deadline: Option<Instant>,
    poll_deadline: Instant,
    watchdog_at: Instant,
) -> Instant {
    let until = poll_deadline.min(watchdog_at);
    cancel_deadline.map_or(until, |deadline| until.min(deadline))
}

/// The host answers a poll at once, so one still unanswered after this was
/// lost on the way and is asked again: a poll only re-reads after its seq.
const POLL_ANSWER_WAIT: Duration = Duration::from_secs(10);

/// One status read waits until the next deadline, at most [`POLL_ANSWER_WAIT`].
fn poll_wait(now: Instant, until: Instant) -> Duration {
    until
        .saturating_duration_since(now)
        .min(POLL_ANSWER_WAIT)
        .max(Duration::from_millis(1))
}

fn execute_poll(
    ws_url: &str,
    args: &TestPollArgs,
    timeout: Duration,
    stop: &dyn Fn() -> bool,
) -> Result<TestPollResponse> {
    let encoded = serde_json::to_value(args).context("failed to encode devtool command args")?;
    let response = execute_command_until(
        ws_url,
        methods::session::test::POLL,
        Some(encoded),
        Some(timeout),
        stop,
    )?
    .ok_or_else(|| anyhow!("session.test.poll returned no data"))?;
    serde_json::from_value(response).context("invalid session.test.poll response")
}

/// What the polls since the run's last event saw: told when the hang watchdog
/// fires, so a stalled feed shows whether it was lost on the way or never made.
#[derive(Default)]
struct QuietPolls {
    answered: u32,
    timed_out: u32,
    failed: u32,
    next_seq: Option<u64>,
}

impl QuietPolls {
    fn describe(&self, ws_url: &str, after_seq: u64) -> String {
        let next = self
            .next_seq
            .map_or_else(|| "none".to_string(), |seq| seq.to_string());
        let app = execute_command_until(
            ws_url,
            methods::session::test::ACTIVE,
            Some(json!({})),
            Some(Duration::from_secs(3)),
            &|| false,
        )
        .ok()
        .flatten()
        .and_then(|value| serde_json::from_value::<TestActiveResponse>(value).ok())
        .map_or_else(
            || "the app did not say when it last answered a poll".to_string(),
            |active| match active.run.and_then(|run| run.since_last_poll_ms) {
                Some(ms) => format!("the app last answered a poll {ms} ms ago"),
                None => "the app holds no polled run".to_string(),
            },
        );
        format!(
            "since the last event (seq {after_seq}), {} polls came back empty (last next_seq {next}), \
             {} timed out, {} failed; {app}",
            self.answered, self.timed_out, self.failed
        )
    }
}

/// How a run the hang watchdog stopped is reported: no event came, which is not the budget.
const HANG_WATCHDOG_STOP: &str = "No test event before the lxdev hang watchdog fired";

fn finish_poll_deadline(
    stop: PollDeadlineStop,
    quiet: Option<String>,
    run: &ActiveRun,
    elapsed: Duration,
    console: Vec<(String, String)>,
    artifacts: Vec<(String, PathBuf, usize)>,
    streamed: Vec<StreamedCase>,
) -> Outcome {
    let (state, message, reason) = match stop {
        PollDeadlineStop::Cancelled => (
            TestRunState::Cancelled,
            "Cancellation deadline exceeded".to_string(),
            None,
        ),
        PollDeadlineStop::RunDeadline => (
            TestRunState::TimedOut,
            "Run deadline exceeded".to_string(),
            Some("run_deadline"),
        ),
        PollDeadlineStop::Watchdog => (
            TestRunState::TimedOut,
            format!("{HANG_WATCHDOG_STOP}: {}", quiet.unwrap_or_default()),
            Some("hang_watchdog"),
        ),
    };
    // Leaving a run active here is how the next `lxdev test` gets stranded
    // on automation_run_in_progress. Cancel was already sent for the grace path.
    if let Some(reason) = reason {
        run.cancel(reason);
    }
    interrupted_outcome(state, message, elapsed, console, artifacts, streamed)
}

#[allow(clippy::too_many_arguments)]
fn poll_until_terminal(
    info: &SessionInfo,
    run: &ActiveRun,
    output_dir: &Path,
    machine: bool,
    verbose: bool,
    jsonl: bool,
    interrupts: &AtomicUsize,
    run_timeout: Duration,
    secrets: &RunSecrets,
) -> Result<Outcome> {
    let run_id = run.run_id();
    let run_started = std::time::Instant::now();
    let mut journal = std::fs::File::create(output_dir.join("events.jsonl"))?;
    let mut total = None;
    let mut poll_failures = 0u8;
    let mut after_seq = 0u64;
    let mut console = Vec::new();
    let mut artifacts = Vec::new();
    let mut streamed = Vec::new();
    let mut cancel_sent = false;
    let mut app_not_live = false;
    // Why the run stopped short of its remaining specs; reported as run errors.
    let mut stop_reasons: Vec<String> = Vec::new();
    let mut cancel_deadline: Option<std::time::Instant> = None;
    let mut last_event_at = std::time::Instant::now();
    let mut quiet_polls = QuietPolls::default();
    let mut case_budget = run_timeout;
    // The dev server answers a poll this way while the run's runtime is away
    // but may reconnect; the run is not lost yet.
    let mut runtime_away: Option<Instant> = None;
    // The runtime enforces the deadline; this client-side bound only guards
    // against a vanished session.
    let mut clock =
        RunClock::new(std::time::Instant::now() + run_timeout + Duration::from_secs(30));

    loop {
        if interrupts.load(Ordering::SeqCst) > 0 && !cancel_sent {
            cancel_sent = true;
            cancel_deadline = Some(std::time::Instant::now() + CANCEL_GRACE);
            if !machine {
                eprintln!("{} cancelling run {run_id}…", "test".cyan());
            }
            run.cancel("client_interrupt");
        }

        let watchdog_at = clock.watchdog_at(last_event_at, case_budget);
        let now = Instant::now();
        if let Some(stop) =
            poll_deadline_stop(now, cancel_deadline, clock.poll_deadline(now), watchdog_at)
        {
            return Ok(finish_poll_deadline(
                stop,
                matches!(stop, PollDeadlineStop::Watchdog)
                    .then(|| quiet_polls.describe(&info.ws_url, after_seq)),
                run,
                run_started.elapsed(),
                console,
                artifacts,
                streamed,
            ));
        }

        let polled = execute_poll(
            &info.ws_url,
            &TestPollArgs {
                run_id: run_id.to_string(),
                after_seq,
            },
            poll_wait(
                now,
                soonest_poll_deadline(cancel_deadline, clock.poll_deadline(now), watchdog_at),
            ),
            &|| interrupts.load(Ordering::SeqCst) > 0 && !cancel_sent,
        );
        let poll = match polled {
            Ok(poll) => {
                poll_failures = 0;
                quiet_polls.answered += 1;
                quiet_polls.next_seq = Some(poll.next_seq);
                if let Some(since) = runtime_away.take() {
                    let message = format!(
                        "runtime reconnected after {:.1}s; the run continues",
                        since.elapsed().as_secs_f64()
                    );
                    if let Err(err) = journal_client_event(
                        &mut journal,
                        jsonl,
                        run_id,
                        "runtime_reconnected",
                        &message,
                    ) {
                        return Ok(interrupted_outcome(
                            TestRunState::InternalError,
                            format!("Cannot write the event journal: {err:#}"),
                            run_started.elapsed(),
                            console,
                            artifacts,
                            streamed,
                        ));
                    }
                    if !machine {
                        eprintln!("{} {message}", "test".cyan());
                    }
                }
                poll
            }
            Err(err) if is_runtime_reconnecting(&err) => {
                if runtime_away.is_none() {
                    runtime_away = Some(Instant::now());
                    let message = format!("{err}");
                    if let Err(err) = journal_client_event(
                        &mut journal,
                        jsonl,
                        run_id,
                        "runtime_disconnected",
                        &message,
                    ) {
                        return Ok(interrupted_outcome(
                            TestRunState::InternalError,
                            format!("Cannot write the event journal: {err:#}"),
                            run_started.elapsed(),
                            console,
                            artifacts,
                            streamed,
                        ));
                    }
                    if !machine {
                        eprintln!("warning (runtime): {message}");
                    }
                }
                std::thread::sleep(POLL_INTERVAL);
                continue;
            }
            // The server already waited out its grace for a frozen app.
            Err(err) if is_app_in_background(&err) => {
                run.cancel("app_in_background");
                return Ok(interrupted_outcome(
                    TestRunState::InternalError,
                    format!("{err}"),
                    run_started.elapsed(),
                    console,
                    artifacts,
                    streamed,
                ));
            }
            Err(err) => {
                /* An unanswered poll has not told us the session is gone, so
                 * it is asked again; only the watchdog's missing events and
                 * transport errors give up. A quiet poll that has reached a
                 * deadline stops as that deadline — timeout or cancellation —
                 * and cancels the run, so the next `lxdev test` is not
                 * stranded on the lock. */
                let quiet = err.downcast_ref::<CommandTimeout>().is_some();
                if quiet {
                    quiet_polls.timed_out += 1;
                } else {
                    poll_failures += 1;
                    quiet_polls.failed += 1;
                }
                let now = Instant::now();
                let watchdog_at = clock.watchdog_at(last_event_at, case_budget);
                if let Some(stop) =
                    poll_deadline_stop(now, cancel_deadline, clock.poll_deadline(now), watchdog_at)
                {
                    return Ok(finish_poll_deadline(
                        stop,
                        matches!(stop, PollDeadlineStop::Watchdog)
                            .then(|| quiet_polls.describe(&info.ws_url, after_seq)),
                        run,
                        run_started.elapsed(),
                        console,
                        artifacts,
                        streamed,
                    ));
                }
                if quiet || poll_failures < 3 {
                    if quiet {
                        let message = format!(
                            "a status poll after seq {after_seq} got no answer in {}s; asking again",
                            POLL_ANSWER_WAIT.as_secs()
                        );
                        if let Err(err) = journal_client_event(
                            &mut journal,
                            jsonl,
                            run_id,
                            "poll_unanswered",
                            &message,
                        ) {
                            return Ok(interrupted_outcome(
                                TestRunState::InternalError,
                                format!("Cannot write the event journal: {err:#}"),
                                run_started.elapsed(),
                                console,
                                artifacts,
                                streamed,
                            ));
                        }
                        if !machine {
                            eprintln!("warning (runtime): {message}");
                        }
                    } else {
                        if !machine && verbose {
                            eprintln!("Retrying test status request: {err:#}");
                        }
                        std::thread::sleep(POLL_INTERVAL);
                    }
                    continue;
                }
                return Ok(interrupted_outcome(
                    TestRunState::InternalError,
                    format!("Lost test session: {err:#}"),
                    run_started.elapsed(),
                    console,
                    artifacts,
                    streamed,
                ));
            }
        };

        // Scrubbed before anything is journaled, printed or saved.
        let poll = TestPollResponse {
            events: poll
                .events
                .into_iter()
                .map(|event| secrets.scrub_event(event))
                .collect(),
            result: poll.result.map(|result| secrets.scrub(result)),
            ..poll
        };
        for event in &poll.events {
            let mut logged = serde_json::to_value(event)?;
            logged["schema_version"] = json!(1);
            logged["run_id"] = json!(run_id);
            // A full disk ends the run here, with what was polled so far:
            // the reports still get written, or the smallest one that can be.
            if let Err(err) = writeln!(journal, "{logged}").and_then(|_| journal.flush()) {
                return Ok(interrupted_outcome(
                    TestRunState::InternalError,
                    format!("Cannot write the event journal: {err}"),
                    run_started.elapsed(),
                    console,
                    artifacts,
                    streamed,
                ));
            }
            if jsonl {
                println!("{logged}");
            }
            after_seq = after_seq.max(event.seq);
            last_event_at = std::time::Instant::now();
            quiet_polls = QuietPolls::default();
            match &event.payload {
                TestEventPayload::RunStarted {
                    total: count,
                    cases,
                    args,
                } => {
                    secrets.note_run_started(args.as_ref());
                    total = Some(*count);
                    for record in cases {
                        streamed.push(StreamedCase {
                            name: record["name"].as_str().unwrap_or_default().into(),
                            full_name: record["full_name"].as_str().unwrap_or_default().into(),
                            status: None,
                            duration_ms: 0,
                            covers: vec![],
                            steps: vec![],
                            record: record.clone(),
                        });
                    }
                    if !machine {
                        eprintln!(
                            "Test plan received after {:.2}s of polling",
                            run_started.elapsed().as_secs_f64()
                        );
                        eprintln!("Running {count} tests");
                    }
                }
                TestEventPayload::Diagnostic {
                    phase,
                    message,
                    level,
                } => {
                    clock.note(phase, Instant::now());
                    if phase == "recovery_failed" {
                        app_not_live = true;
                    }
                    // A page failure or logged error outside any test belongs to no case, so it
                    // fails the run.
                    let page_failure = matches!(phase.as_str(), "page_health" | "error_log")
                        && level.as_deref() != Some("warn");
                    if phase == "run_stopped" || phase == "recovery_failed" || page_failure {
                        stop_reasons.push(message.clone());
                    }
                    if !machine {
                        match level.as_deref() {
                            Some("info") if verbose => eprintln!("note ({phase}): {message}"),
                            Some("info") => {}
                            _ => eprintln!("warning ({phase}): {message}"),
                        }
                    }
                }
                TestEventPayload::Console { level, message } => {
                    if !machine && (verbose || level == "error" || level == "warn") {
                        print_console(level, message);
                    }
                    console.push((level.clone(), message.clone()));
                }
                TestEventPayload::Artifact {
                    name,
                    mime_type,
                    base64,
                } => {
                    let (path, bytes) = match write_artifact(output_dir, name, base64) {
                        Ok(artifact) => artifact,
                        Err(err) => {
                            return Ok(interrupted_outcome(
                                TestRunState::InternalError,
                                format!("Cannot save artifact {name}: {err:#}"),
                                run_started.elapsed(),
                                console,
                                artifacts,
                                streamed,
                            ));
                        }
                    };
                    if !machine && verbose {
                        eprintln!(
                            "{} artifact {} → {} ({mime_type}, {})",
                            "test".cyan(),
                            name,
                            path.display(),
                            human_bytes(bytes)
                        );
                    }
                    artifacts.push((name.clone(), path, bytes));
                }
                TestEventPayload::CaseStarted {
                    name,
                    full_name,
                    timeout_ms,
                    watchdog_timeout_ms,
                    covers,
                    id,
                    file,
                    line,
                } => {
                    case_budget = watchdog_timeout_ms
                        .map(Duration::from_millis)
                        .unwrap_or_else(|| {
                            timeout_ms
                                .map(Duration::from_millis)
                                .unwrap_or(DEFAULT_CASE_TIMEOUT)
                                + Duration::from_secs(27)
                        });
                    // The display name carries the repeat ordinal, so a retry
                    // replaces its own execution, not an earlier repeat.
                    let same = |case: &StreamedCase| {
                        case.full_name == *full_name
                            && id
                                .as_ref()
                                .is_none_or(|id| case.record["id"].as_str() == Some(id))
                    };
                    let index = streamed
                        .iter()
                        .position(|case| {
                            same(case) && case.status.is_none() && case.record["started"] != true
                        })
                        .or_else(|| streamed.iter().position(same));
                    // Fresh per attempt: a retry must not inherit the finished
                    // attempt's status or error.
                    let record = json!({ "id": id.as_deref().unwrap_or(full_name), "file": file, "line": line, "started": true });
                    let case = StreamedCase {
                        record,
                        name: name.clone(),
                        full_name: full_name.clone(),
                        status: None,
                        duration_ms: 0,
                        covers: covers.clone(),
                        steps: Vec::new(),
                    };
                    if let Some(index) = index {
                        streamed[index] = case;
                    } else {
                        streamed.push(case);
                    }
                    if !machine {
                        eprintln!(
                            "→ [{}/{}] {full_name}",
                            streamed.iter().filter(|c| c.status.is_some()).count() + 1,
                            total.map(|n| n.to_string()).unwrap_or_else(|| "?".into())
                        );
                    }
                }
                TestEventPayload::CaseFinished {
                    name,
                    full_name,
                    status,
                    duration_ms,
                    error,
                    record,
                } => {
                    if let Some(current) = streamed
                        .iter_mut()
                        .find(|c| c.status.is_none() && c.full_name == *full_name)
                    {
                        current.status = Some(*status);
                        current.duration_ms = *duration_ms;
                        if let Some(record) = record {
                            current.record = record.clone();
                        } else if let Some(error) = error {
                            current.record["error"] = serde_json::to_value(error)?;
                        }
                    }
                    if !machine {
                        if record.as_ref().is_some_and(|r| r["flaky"] == true) {
                            eprintln!(
                                "{} {full_name} ({:.2}s)",
                                "⚠ flaky".yellow(),
                                *duration_ms as f64 / 1000.0
                            );
                        } else {
                            let reason =
                                record
                                    .as_ref()
                                    .and_then(|r| r["reason"].as_str())
                                    .filter(|_| {
                                        matches!(
                                            *status,
                                            TestCaseStatus::Skipped | TestCaseStatus::Xfail
                                        )
                                    });
                            let tagged = format!(
                                "{full_name}{}",
                                renderer_tag(record.as_ref().unwrap_or(&serde_json::Value::Null))
                            );
                            print_case_finished(name, &tagged, *status, *duration_ms, None, reason);
                        }
                    }
                }

                TestEventPayload::StepStarted { name, path } => {
                    if !machine && verbose {
                        eprintln!("{} {path}", "▸".dimmed());
                    }
                    if let Some(current) = streamed
                        .iter_mut()
                        .find(|c| c.status.is_none() && c.record["started"] == true)
                    {
                        current.steps.push(json!({
                            "name": name,
                            "path": path,
                            "status": "running",
                        }));
                    }
                }
                TestEventPayload::StepFinished {
                    name,
                    path,
                    status,
                    duration_ms,
                    error,
                } => {
                    if !machine && verbose {
                        eprintln!("  {status} {path} ({:.2}s)", *duration_ms as f64 / 1000.0);
                    }
                    if let Some(current) = streamed
                        .iter_mut()
                        .find(|c| c.status.is_none() && c.record["started"] == true)
                    {
                        let value = json!({"name": name, "path": path, "status": status, "duration_ms": duration_ms, "error": error});
                        if let Some(step) = current
                            .steps
                            .iter_mut()
                            .rev()
                            .find(|s| s["path"] == *path && s["status"] == "running")
                        {
                            *step = value;
                        } else {
                            current.steps.push(value);
                        }
                    }
                }
            }
        }
        let events_drained = after_seq.saturating_add(1) >= poll.next_seq;
        if poll.state.is_terminal() && events_drained {
            run.settled();
            return Ok(Outcome {
                app_not_live,
                state: poll.state,
                result: poll.result.clone(),
                console,
                artifacts,
                partial: poll
                    .result
                    .as_ref()
                    .and_then(|r| r.report.as_ref())
                    .is_none_or(|r| r.detail.get("partial") == Some(&json!(true))),
                streamed,
                run_errors: std::mem::take(&mut stop_reasons),
            });
        }
        let watchdog_at = clock.watchdog_at(last_event_at, case_budget);
        if let Some(stop) = poll_deadline_stop(
            Instant::now(),
            cancel_deadline,
            clock.poll_deadline(Instant::now()),
            watchdog_at,
        ) {
            return Ok(finish_poll_deadline(
                stop,
                matches!(stop, PollDeadlineStop::Watchdog)
                    .then(|| quiet_polls.describe(&info.ws_url, after_seq)),
                run,
                run_started.elapsed(),
                console,
                artifacts,
                streamed,
            ));
        }
        std::thread::sleep(POLL_INTERVAL);
    }
}

/// The dev server's "runtime away, may reconnect" answer to a poll.
fn is_app_in_background(err: &anyhow::Error) -> bool {
    err.downcast_ref::<CommandError>()
        .is_some_and(|error| error.code == "app_in_background")
}

fn is_runtime_reconnecting(err: &anyhow::Error) -> bool {
    err.downcast_ref::<CommandError>()
        .is_some_and(|error| error.code == "runtime_reconnecting")
}

/// Record an event lxdev itself observed (not one the runtime emitted) in
/// the run's event journal, and on stdout with `--jsonl`.
fn journal_client_event(
    journal: &mut std::fs::File,
    jsonl: bool,
    run_id: &str,
    kind: &str,
    message: &str,
) -> Result<()> {
    let event = json!({
        "schema_version": 1,
        "run_id": run_id,
        "type": kind,
        "source": "lxdev",
        "message": message,
        "timestamp_ms": chrono::Utc::now().timestamp_millis(),
    });
    writeln!(journal, "{event}")?;
    journal.flush()?;
    if jsonl {
        println!("{event}");
    }
    Ok(())
}

fn report(
    outcome: &Outcome,
    bundle: &TestBundle,
    run_id: &str,
    output_dir: &Path,
    options: &TestOptions,
    rerun: &Rerun,
    reruns: &HashMap<String, String>,
) {
    let machine = options.machine();
    let duration_ms = outcome
        .result
        .as_ref()
        .map(|result| result.duration_ms)
        .unwrap_or_default();
    let mapped_error = outcome.result.as_ref().and_then(|result| {
        result.error.as_ref().map(|error| {
            let (stack, primary) = match &error.stack {
                Some(stack) => {
                    let (mapped, primary) = bundle.remap_stack(stack);
                    (Some(mapped), primary)
                }
                None => (None, None),
            };
            (error, stack, primary)
        })
    });

    if machine {
        let error_json = mapped_error.as_ref().map(|(error, stack, primary)| {
            mapped_error_value(error, stack, primary.as_ref(), bundle)
        });
        let framework_report = std::fs::read(output_dir.join("report.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
            .or_else(|| {
                outcome
                    .result
                    .as_ref()
                    .and_then(|r| r.report.as_ref())
                    .map(|r| report_value(r, bundle))
            });
        let envelope = json!({
            "schema_version": 1,
            "kind": "result",
            "partial": outcome.partial,
            "run_id": run_id,
            "state": outcome.state.as_str(),
            "duration_ms": duration_ms,
            "error": error_json,
            "report": framework_report,
            "console": outcome
                .console
                .iter()
                .map(|(level, message)| json!({ "level": level, "message": message }))
                .collect::<Vec<_>>(),
            "budget_exhausted": budget_exhaustion(outcome),
            "run_errors": outcome.run_errors,
            "artifacts": outcome
                .artifacts
                .iter()
                .map(|(name, path, bytes)| {
                    json!({ "name": name, "path": path.display().to_string(), "bytes": bytes })
                })
                .collect::<Vec<_>>(),
            "output_dir": output_dir.display().to_string(),
        });
        let encoded = if options.pretty && options.output() == OutputFormat::Json {
            serde_json::to_string_pretty(&envelope)
        } else {
            serde_json::to_string(&envelope)
        };
        println!("{}", encoded.unwrap_or_else(|_| envelope.to_string()));
        return;
    }

    let seconds = duration_ms as f64 / 1000.0;
    match outcome.state {
        TestRunState::Passed => eprintln!("{} in {seconds:.1}s", "✓ passed".green().bold()),
        TestRunState::Failed => eprintln!("{} in {seconds:.1}s", "✗ failed".red().bold()),
        TestRunState::TimedOut => {
            eprintln!("{} after {seconds:.1}s", "✗ timed out".red().bold())
        }
        TestRunState::Cancelled => {
            eprintln!("{} after {seconds:.1}s", "✗ cancelled".yellow().bold())
        }
        other => eprintln!("{} {} in {seconds:.1}s", "✗".red().bold(), other.as_str()),
    }
    if let Some(line) = budget_exhaustion(outcome) {
        eprintln!("{}", line.red());
    }
    for run_error in &outcome.run_errors {
        eprintln!("{} {run_error}", "run error:".red().bold());
    }
    if let Some((error, stack, _)) = &mapped_error {
        eprintln!("{}: {}", error.name.red(), error.message);
        if let Some(stack) = stack {
            for line in stack.lines() {
                eprintln!("    {line}");
            }
        }
        print_error_causes(&error.causes, bundle, 1);
    }
    if let Some(framework_report) = outcome
        .result
        .as_ref()
        .and_then(|result| result.report.as_ref())
    {
        eprintln!(
            "{} passed, {} failed, {} skipped, {} timeout, {} xfail, {} xpass ({} cases, {:.1}s)",
            framework_report.passed,
            framework_report.failed,
            framework_report.skipped,
            framework_report.timeout,
            framework_report.xfail,
            framework_report.xpass,
            framework_report.total,
            framework_report.duration_ms as f64 / 1000.0
        );
        if let Some(line) = renderer_summary(framework_report.cases.iter().map(|c| {
            (
                c.status == TestCaseStatus::Skipped,
                c.detail.get("renderers"),
            )
        })) {
            eprintln!("{line}");
        }
        let flaky = framework_report
            .cases
            .iter()
            .filter(|c| c.detail.get("flaky") == Some(&json!(true)))
            .count();
        if flaky > 0 {
            eprintln!(
                "{}",
                format!("{flaky} flaky: passed only after retry").yellow()
            );
        }
        crate::test_contract::print_summaries(&output_dir.join("report.json"));
        for case in &framework_report.cases {
            if !case.status.is_failure() {
                continue;
            }
            let Some(error) = &case.error else {
                continue;
            };
            eprintln!(
                "\n{} [{}]: {}",
                case.full_name.red(),
                case.status.as_str(),
                error.message
            );
            if let Some(line) = failed_at(&error.detail) {
                eprintln!("  {line}");
            }
            for line in crate::test_network::scenario_lines(&error.detail) {
                eprintln!("  {line}");
            }
            for field in ["code", "phase", "step", "location", "expected", "actual"] {
                if let Some(value) = error.detail.get(field).and_then(|v| v.as_str()) {
                    match field {
                        "expected" => eprintln!("  expected: {}", value.green()),
                        "actual" => eprintln!("    actual: {}", value.red()),
                        _ => eprintln!("  {field}: {value}"),
                    }
                }
            }
            if let Some(location) = error
                .detail
                .get("location")
                .and_then(|v| v.as_str())
                .and_then(parse_source_location)
            {
                print_code_frame(&location, bundle);
            } else if let (Some(source), Some(line)) = (
                case.detail.get("file").and_then(|v| v.as_str()),
                case.detail.get("line").and_then(|v| v.as_u64()),
            ) {
                print_code_frame(
                    &MappedPosition {
                        source: source.into(),
                        line: line as u32,
                        column: 1,
                    },
                    bundle,
                );
            }
            if let Some(id) = case.detail.get("id").and_then(|v| v.as_str()) {
                let command = reruns
                    .get(id)
                    .cloned()
                    .unwrap_or_else(|| rerun_with_id(&rerun.selection(), id));
                eprintln!("  Rerun: {command}");
            }
            if options.verbose
                && let Some(stack) = &error.stack
            {
                let (mapped, _) = bundle.remap_stack(stack);
                for line in mapped.lines() {
                    eprintln!("    {line}");
                }
            }
            print_error_causes(&error.causes, bundle, 1);
        }
    }
    if outcome.partial {
        eprintln!(
            "Incomplete run; remaining cases were not executed. See report.json for preserved results."
        );
    }
    print_artifact_index(output_dir, &outcome.artifacts);
}

/// Rerun commands: the run's own selection with its effective flags — a
/// preset's included, since they were expanded into `options` — and no
/// secret values. `--session` only when the default resolution would not
/// reach this session, and never as an id.
struct Rerun {
    /// `lxdev test` with any `--session`.
    prefix: String,
    /// The flags after the paths, each with its leading space.
    flags: String,
    /// The paths as given.
    paths: String,
    /// The files of the run, to tell whether a case's file was one.
    files: Vec<PathBuf>,
    root: PathBuf,
}

impl Rerun {
    fn new(
        info: &SessionInfo,
        selection: &Selection,
        options: &TestOptions,
        secrets: &RunSecrets,
    ) -> Self {
        let prefix = match crate::project::hint_selector(info) {
            Some(selector) => format!("lxdev --session {} test", shell_quote(&selector)),
            None => "lxdev test".to_string(),
        };
        Self {
            prefix,
            flags: rerun_flags(options, secrets),
            paths: selection
                .shown
                .iter()
                .map(|path| shell_quote(path))
                .collect::<Vec<_>>()
                .join(" "),
            files: selection.files.clone(),
            root: selection.root.clone(),
        }
    }

    /// The whole selection again.
    fn selection(&self) -> String {
        format!("{} {}{}", self.prefix, self.paths, self.flags)
    }

    /// One failed case of `cases` (report.json's): `FILE:LINE` when the test
    /// has no id of its own, its file was one the run was given, and no
    /// other test was registered on that line; `--id` otherwise.
    fn case(&self, case: &serde_json::Value, cases: &[serde_json::Value]) -> Option<String> {
        let id = case["id"].as_str()?;
        let by_line = (|| {
            let file = case["file"].as_str()?;
            let line = case["line"].as_u64()?;
            let title = case["title"].as_str().unwrap_or_default();
            if !generated_id(id, title, file) {
                return None;
            }
            let path = std::fs::canonicalize(self.root.join(file)).ok()?;
            if !self.files.contains(&path) {
                return None;
            }
            let shared = cases.iter().any(|other| {
                other["file"].as_str() == Some(file)
                    && other["line"].as_u64() == Some(line)
                    && other["id"].as_str() != Some(id)
            });
            if shared {
                return None;
            }
            let cwd = std::env::current_dir().ok()?;
            let shown = crate::test_select::display_path(&path, &cwd);
            Some(format!(
                "{} {}{}",
                self.prefix,
                shell_quote(&format!("{shown}:{line}")),
                self.flags
            ))
        })();
        Some(by_line.unwrap_or_else(|| rerun_with_id(&self.selection(), id)))
    }
}

/// Whether `id` is the one `@lingxia/test` makes up for a test without an
/// `id` option: its title's slug, or `<file stem>-<n>` for a title that has
/// none.
fn generated_id(id: &str, title: &str, file: &str) -> bool {
    match slug_title(title) {
        Some(slug) => slug == id,
        None => id
            .strip_prefix(&format!("{}-", file_stem(file)))
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())),
    }
}

/// `slugTitle` of `@lingxia/test`.
fn slug_title(title: &str) -> Option<String> {
    if !title.is_ascii() {
        return None;
    }
    let mut slug = String::new();
    for c in title.to_ascii_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug = slug.trim_matches('-');
    (!slug.is_empty()).then(|| slug.to_string())
}

/// `fileStem` of `@lingxia/test`.
fn file_stem(file: &str) -> String {
    let base = file.rsplit(['/', '\\']).next().unwrap_or(file);
    let lower = base.to_ascii_lowercase();
    let mut stem = base;
    for ext in [".ts", ".mts", ".js", ".mjs"] {
        if lower.ends_with(ext) {
            stem = &base[..base.len() - ext.len()];
            if stem.to_ascii_lowercase().ends_with(".test") {
                stem = &stem[..stem.len() - ".test".len()];
            }
            break;
        }
    }
    if stem.is_empty() { "spec" } else { stem }.to_string()
}

/// The flags a rerun repeats, each with a leading space.
fn rerun_flags(options: &TestOptions, secrets: &RunSecrets) -> String {
    let mut flags = String::new();
    if let Some(secs) = options.timeout_secs {
        flags.push_str(&format!(" --timeout-secs {secs}"));
    }
    for spec in &options.openapi {
        flags.push_str(&format!(
            " --openapi {}",
            shell_quote(&spec.to_string_lossy())
        ));
    }
    for module in &options.setup {
        flags.push_str(&format!(
            " --setup {}",
            shell_quote(&module.to_string_lossy())
        ));
    }
    if let Some(mode) = &options.mock {
        flags.push_str(&format!(" --mock {mode}"));
    }
    flags.push_str(&secrets.rerun_flags(shell_quote));
    flags.push_str(&options.state.rerun_flags(shell_quote));
    flags
}

/// `setup` (relative to `cwd`) ahead of `files`, each module once.
fn setup_first(setup: &[PathBuf], files: &[PathBuf], cwd: &Path) -> Result<Vec<PathBuf>> {
    let mut entries = Vec::with_capacity(setup.len() + files.len());
    for module in setup {
        let path = cwd.join(module);
        let path = path.canonicalize().map_err(|err| {
            crate::test_select::usage(format!("--setup {}: {err}", module.display()))
        })?;
        if !entries.contains(&path) {
            entries.push(path);
        }
    }
    for file in files {
        if !entries.contains(file) {
            entries.push(file.clone());
        }
    }
    Ok(entries)
}

pub(crate) fn rerun_with_id(base: &str, id: &str) -> String {
    format!("{base} --id {}", shell_quote(id))
}

/// Keep the rerun commands in report.json — `meta.rerun` for the selection,
/// `meta.reruns` by failed test id — so `lxdev test report` can print Rerun
/// lines later, and the settings `--last-failed` carries over
/// (`meta.run_settings`). Returns `meta.reruns`.
fn record_rerun(
    report: &Path,
    rerun: &Rerun,
    settings: &serde_json::Value,
) -> HashMap<String, String> {
    let mut reruns = HashMap::new();
    let Ok(bytes) = std::fs::read(report) else {
        return reruns;
    };
    let Ok(mut value) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return reruns;
    };
    let cases = value["cases"].as_array().cloned().unwrap_or_default();
    for case in &cases {
        if matches!(
            case["status"].as_str(),
            Some("failed" | "timeout" | "xpass")
        ) && let (Some(id), Some(command)) = (case["id"].as_str(), rerun.case(case, &cases))
        {
            reruns.insert(id.to_string(), command);
        }
    }
    let Some(root) = value.as_object_mut() else {
        return reruns;
    };
    let meta = root.entry("meta").or_insert_with(|| json!({}));
    if let Some(meta) = meta.as_object_mut() {
        meta.insert("rerun".to_string(), json!(rerun.selection()));
        meta.insert("reruns".to_string(), json!(reruns));
        meta.insert(RUN_SETTINGS_KEY.to_string(), settings.clone());
    }
    if let Ok(bytes) = serde_json::to_vec_pretty(&value) {
        let _ = std::fs::write(report, bytes);
    }
    reruns
}

/// The report is the deliverable, so name it last and name it absolutely —
/// a run-scoped directory is otherwise hard to find in scrollback.
/// "budget exhausted after N/M", when the run budget ended the run early:
/// the runtime stopped between tests (its report says so), or the host
/// deadline cut a test off (only the streamed cases say how far it got).
fn budget_exhaustion(outcome: &Outcome) -> Option<String> {
    const HINT: &str = "raise --timeout-secs, or split the suite with --shard INDEX/TOTAL";
    let budget = outcome
        .result
        .as_ref()
        .and_then(|result| result.report.as_ref())
        .and_then(|report| report.detail.get("meta"))
        .and_then(|meta| meta.get("budget"));
    if let Some(budget) = budget
        && let Some(after) = budget.get("exhausted_after").and_then(|v| v.as_u64())
    {
        let planned = budget.get("planned").and_then(|v| v.as_u64()).unwrap_or(0);
        let secs = budget.get("ms").and_then(|v| v.as_u64()).unwrap_or(0) / 1000;
        return Some(format!(
            "run budget ({secs}s) exhausted after {after}/{planned} tests; the rest were not run — {HINT}"
        ));
    }
    if outcome.state != TestRunState::TimedOut || outcome.streamed.is_empty() {
        return None;
    }
    let watchdog = outcome
        .result
        .as_ref()
        .and_then(|result| result.error.as_ref())
        .is_some_and(|error| error.message.starts_with(HANG_WATCHDOG_STOP));
    if watchdog {
        return None;
    }
    let finished = outcome
        .streamed
        .iter()
        .filter(|case| case.status.is_some())
        .count();
    Some(format!(
        "run budget exhausted after {finished}/{} tests — {HINT}",
        outcome.streamed.len()
    ))
}

fn print_artifact_index(output_dir: &Path, artifacts: &[(String, PathBuf, usize)]) {
    let mut named = artifacts
        .iter()
        .filter(|(name, _, _)| matches!(name.as_str(), "report.html" | "report.json" | "junit.xml"))
        .collect::<Vec<_>>();
    if named.is_empty() {
        return;
    }
    named.sort_by_key(|(name, _, _)| match name.as_str() {
        "report.html" => 0,
        "report.json" => 1,
        _ => 2,
    });
    let absolute = |path: &Path| {
        std::fs::canonicalize(path).unwrap_or_else(|_| {
            std::env::current_dir()
                .map(|cwd| cwd.join(path))
                .unwrap_or_else(|_| path.to_path_buf())
        })
    };
    for (name, path, _) in named {
        eprintln!(
            "{} {}",
            format!("{name:>11}").cyan(),
            absolute(path).display()
        );
    }
    let others = artifacts
        .iter()
        .filter(|(name, _, _)| {
            !matches!(name.as_str(), "report.html" | "report.json" | "junit.xml")
        })
        .count();
    if others > 0 {
        eprintln!(
            "{} {} more artifact(s) under {}",
            "artifacts".cyan(),
            others,
            absolute(output_dir).display()
        );
    }
}

fn report_value(report: &TestReport, bundle: &TestBundle) -> serde_json::Value {
    let mut value = serde_json::to_value(report).unwrap_or_default();
    if let Some(cases) = value["cases"].as_array_mut() {
        for (case, source) in cases.iter_mut().zip(&report.cases) {
            if let Some(error) = &source.error {
                let (stack, primary) = error
                    .stack
                    .as_ref()
                    .map(|s| bundle.remap_stack(s))
                    .unwrap_or_default();
                case["error"] = mapped_error_value(error, &Some(stack), primary.as_ref(), bundle);
            }
        }
    }
    value
}

fn mapped_error_value(
    error: &TestRunError,
    stack: &Option<String>,
    primary: Option<&MappedPosition>,
    bundle: &TestBundle,
) -> serde_json::Value {
    let mut value = json!({
        "name": error.name,
        "message": error.message,
        "stack": stack,
        "source": primary.map(|position| position.source.clone()),
        "line": primary.map(|position| position.line),
        "column": primary.map(|position| position.column),
        "causes": error.causes.iter().map(|cause| {
            let (stack, primary) = match &cause.stack {
                Some(stack) => {
                    let (mapped, primary) = bundle.remap_stack(stack);
                    (Some(mapped), primary)
                }
                None => (None, None),
            };
            mapped_error_value(cause, &stack, primary.as_ref(), bundle)
        }).collect::<Vec<_>>(),
    });
    if let Some(object) = value.as_object_mut() {
        object.extend(error.detail.clone());
    }
    value
}

/// One line naming the failed action, the page that was current and the
/// code, e.g. `failed at page.click [data-testid=save] on page "devices"
/// (#a1b2) — E_PAGE_NOT_ACTIVE`. Mirrors `failedAt` in `@lingxia/test`;
/// `None` when the failure names neither an action nor a page.
pub(crate) fn failed_at(detail: &serde_json::Map<String, serde_json::Value>) -> Option<String> {
    let action = detail.get("failedAction").and_then(|v| v.as_str());
    let page = detail.get("page").filter(|page| page.is_object());
    if action.is_none() && page.is_none() {
        return None;
    }
    let mut line = match action {
        Some(action) => format!("failed at {action}"),
        None => "failed".to_string(),
    };
    if let Some(page) = page {
        match page.get("name").and_then(|v| v.as_str()) {
            Some(name) => line.push_str(&format!(" on page {}", json!(name))),
            None => line.push_str(" on page"),
        }
        if let Some(id) = page.get("instanceId").and_then(|v| v.as_str()) {
            line.push_str(&format!(" (#{id})"));
        }
        if let Some(hidden) = page.get("hidden").and_then(|v| v.as_str()) {
            line.push_str(&format!("; {hidden}"));
        }
    }
    if let Some(code) = detail.get("code").and_then(|v| v.as_str()) {
        line.push_str(&format!(" — {code}"));
    }
    Some(line)
}

/// `failures[]`: every failed, timed-out or xpass case, flat, with what failed
/// and where. Same shape as the one `@lingxia/test` writes.
pub(crate) fn failure_records(cases: &[serde_json::Value]) -> serde_json::Value {
    let failures = cases
        .iter()
        .filter(|case| {
            matches!(
                case["status"].as_str(),
                Some("failed" | "timeout" | "xpass")
            )
        })
        .map(|case| {
            let error = &case["error"];
            let screenshot = case["attachments"].as_array().and_then(|attachments| {
                attachments
                    .iter()
                    .find(|attachment| attachment["name"] == "failure.png")
                    .and_then(|attachment| attachment["path"].as_str())
            });
            let mut record = serde_json::Map::new();
            record.insert("id".into(), case["id"].clone());
            record.insert("title".into(), case["title"].clone());
            for (key, value) in [
                ("file", &case["file"]),
                ("line", &case["line"]),
                ("phase", &error["phase"]),
                ("code", &error["code"]),
            ] {
                if !value.is_null() {
                    record.insert(key.into(), value.clone());
                }
            }
            record.insert(
                "message".into(),
                error["message"]
                    .as_str()
                    .map(|message| json!(message))
                    .unwrap_or_else(|| case["status"].clone()),
            );
            for (key, value) in [
                ("failedAction", &error["failedAction"]),
                ("page", &error["page"]),
                ("network", &error["network"]),
                ("scenario", &error["scenario"]),
            ] {
                if !value.is_null() {
                    record.insert(key.into(), value.clone());
                }
            }
            if let Some(screenshot) = screenshot {
                record.insert("screenshot".into(), json!(screenshot));
            }
            serde_json::Value::Object(record)
        })
        .collect::<Vec<_>>();
    serde_json::Value::Array(failures)
}

fn print_error_causes(causes: &[TestRunError], bundle: &TestBundle, depth: usize) {
    let indent = "  ".repeat(depth);
    for cause in causes {
        eprintln!("{indent}caused by {}: {}", cause.name.red(), cause.message);
        if let Some(stack) = &cause.stack {
            let (mapped, _) = bundle.remap_stack(stack);
            for line in mapped.lines() {
                eprintln!("{indent}  {line}");
            }
        }
        print_error_causes(&cause.causes, bundle, depth + 1);
    }
}

/// ` [gpu]` / ` [webview]`: the page renderers a case's locators read.
fn renderer_tag(record: &serde_json::Value) -> String {
    match record["renderers"].as_array() {
        Some(renderers) if !renderers.is_empty() => {
            let names: Vec<&str> = renderers
                .iter()
                .filter_map(serde_json::Value::as_str)
                .collect();
            format!(" [{}]", names.join("+"))
        }
        _ => String::new(),
    }
}

/// `renderers: gpu 18 · webview 2 · no page 3` over the cases that ran, or
/// `None` when no case read a page.
fn renderer_summary<'a>(
    cases: impl Iterator<Item = (bool, Option<&'a serde_json::Value>)>,
) -> Option<String> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut none = 0;
    for (skipped, renderers) in cases {
        if skipped {
            continue;
        }
        match renderers.and_then(serde_json::Value::as_array) {
            Some(renderers) if !renderers.is_empty() => {
                for name in renderers.iter().filter_map(serde_json::Value::as_str) {
                    *counts.entry(name.to_string()).or_default() += 1;
                }
            }
            _ => none += 1,
        }
    }
    if counts.is_empty() {
        return None;
    }
    let mut parts: Vec<String> = counts
        .iter()
        .map(|(name, n)| format!("{name} {n}"))
        .collect();
    if none > 0 {
        parts.push(format!("no page {none}"));
    }
    Some(format!("renderers: {}", parts.join(" · ")))
}

fn print_case_finished(
    name: &str,
    full_name: &str,
    status: TestCaseStatus,
    duration_ms: u64,
    error: Option<&TestRunError>,
    reason: Option<&str>,
) {
    let display_name = if full_name.is_empty() {
        name
    } else {
        full_name
    };
    let seconds = duration_ms as f64 / 1000.0;
    match status {
        TestCaseStatus::Passed | TestCaseStatus::Xfail => {
            eprintln!(
                "{} {display_name} ({seconds:.2}s)",
                format!("✓ {}", status.as_str()).green()
            );
            // What a `t.fail(reason)` measured, e.g. a debug build's frame times.
            if let Some(reason) = reason.filter(|_| status == TestCaseStatus::Xfail) {
                eprintln!("  {}", reason.dimmed());
            }
        }
        TestCaseStatus::Skipped => match reason {
            Some(reason) => eprintln!(
                "{} {display_name} {}",
                "- skipped".yellow(),
                format!("({reason})").dimmed()
            ),
            None => eprintln!("{} {display_name}", "-".yellow()),
        },
        TestCaseStatus::Failed | TestCaseStatus::Timeout | TestCaseStatus::Xpass => {
            eprintln!(
                "{} {display_name} ({seconds:.2}s)",
                format!("✗ {}", status.as_str()).red()
            );
            if let Some(error) = error {
                eprintln!("  {}: {}", error.name.red(), error.message);
                if let Some(line) = failed_at(&error.detail) {
                    eprintln!("  {line}");
                }
            }
        }
    }
}

fn print_console(level: &str, message: &str) {
    let tag = match level {
        "error" => format!("[{}]", "error".red()),
        "warn" => format!("[{}]", "warn".yellow()),
        "debug" => format!("[{}]", "debug".dimmed()),
        _ => format!("[{}]", level.dimmed()),
    };
    eprintln!("{tag} {message}");
}

/// A hung run never reaches the in-runtime reporter, so the client writes the
/// report itself. It keeps `@lingxia/test`'s `report.json` shape so the same
/// consumers parse both paths; only `partial` tells them apart.
#[allow(clippy::too_many_arguments)]
fn write_partial_report(
    output_dir: &Path,
    run_id: &str,
    args: &HashMap<String, String>,
    control: &HashMap<String, String>,
    started_at: &str,
    duration_ms: u64,
    streamed: &[StreamedCase],
    write: WriteFile,
) -> Result<()> {
    std::fs::create_dir_all(output_dir)
        .with_context(|| format!("failed to create {}", output_dir.display()))?;
    let cases = streamed
        .iter()
        .map(|case| {
            // A case with no finish event was still running when the watchdog
            // fired; the report grades it as the timeout it is.
            let status = case.status.map(TestCaseStatus::as_str).unwrap_or(
                if case.record["started"] == true {
                    "timeout"
                } else {
                    "skipped"
                },
            );
            let mut value = json!({
                "id": case.full_name,
                "title": case.name,
                "name": case.name,
                "full_name": case.full_name,
                "suite": "lxdev (partial run)",
                "status": status,
                "duration_ms": case.duration_ms,
                "covers": case.covers,
                "steps": case.steps,
                "assertions": [],
                "attachments": [],
                "timeout_ms": 0,
                "error": (status == "timeout").then(|| json!({
                    "name": "TimeoutError",
                    "message": "no test event before the lxdev hang watchdog fired",
                })),
            });
            if let (Some(target), Some(record)) = (value.as_object_mut(), case.record.as_object()) {
                target.extend(record.clone());
            }
            // Normalize whichever steps won the merge to the report schema.
            let steps = normalized_steps(
                value["steps"].as_array().map(Vec::as_slice).unwrap_or(&[]),
                status,
            );
            value["steps"] = json!(steps);
            value
        })
        .collect::<Vec<_>>();
    let count = |wanted: &str| {
        cases
            .iter()
            .filter(|case| case.get("status").and_then(|value| value.as_str()) == Some(wanted))
            .count()
    };
    let envelope = json!({
        "schema_version": 1,
        "framework": { "name": "lxdev", "version": env!("CARGO_PKG_VERSION") },
        "meta": {
            "started_at": started_at,
            "duration_ms": duration_ms,
            "args": args,
            "run": control,
            "platform": control.get("platform"),
            "framework": args.get("framework"),
            "run_id": run_id,
        },
        "partial": true,
        "filtered": (["grep", "id", "ids", "shard", "tags"].iter().any(|key| control.contains_key(*key))),
        "run_id": run_id,
        "total": cases.len(),
        "passed": count("passed"),
        "failed": count("failed"),
        "skipped": count("skipped"),
        "xfail": count("xfail"),
        "xpass": count("xpass"),
        "timeout": count("timeout"),
        "duration_ms": duration_ms,
        "failures": failure_records(&cases),
        "cases": cases,
    });
    let path = output_dir.join("report.json");
    write(&path, &serde_json::to_vec_pretty(&envelope)?)
        .with_context(|| format!("failed to write {}", path.display()))?;
    Ok(())
}

/// Event-only recovery has less evidence than an in-framework report, but
/// its shape and terminal status still obey the published report contract.
fn normalized_steps(steps: &[serde_json::Value], case_status: &str) -> Vec<serde_json::Value> {
    steps
        .iter()
        .map(|step| {
            let mut step = step.clone();
            if !step.is_object() {
                return json!({
                    "name": "unknown step", "path": "unknown step", "kind": "step",
                    "status": "failed", "duration_ms": 0, "duration_unknown": true,
                    "steps": [], "assertions": [], "attachments": [],
                });
            }
            let unfinished = step["status"]
                .as_str()
                .is_none_or(|status| status == "running");
            if unfinished {
                step["status"] = json!(match case_status {
                    "timeout" => "timeout",
                    "skipped" => "skipped",
                    _ => "failed",
                });
                step["duration_unknown"] = json!(true);
                step["error"] = json!({
                    "name": "TestRunInterrupted",
                    "message": "step did not finish before the run was interrupted",
                });
            }
            if step["duration_ms"].as_u64().is_none() {
                step["duration_ms"] = json!(0);
                step["duration_unknown"] = json!(true);
            }
            if step["error"].is_null() {
                step.as_object_mut().unwrap().remove("error");
            }
            if step["kind"].is_null() {
                step["kind"] = json!("step");
            }
            if !step["assertions"].is_array() {
                step["assertions"] = json!([]);
            }
            if !step["attachments"].is_array() {
                step["attachments"] = json!([]);
            }
            let children = step["steps"].as_array().map(Vec::as_slice).unwrap_or(&[]);
            step["steps"] = json!(normalized_steps(children, case_status));
            step
        })
        .collect()
}

/// The runtime already validated the name; re-validate before touching the
/// filesystem so an older or hostile host cannot escape the output directory.
fn write_artifact(output_dir: &Path, name: &str, base64: &str) -> Result<(PathBuf, usize)> {
    let normalized = name.replace('\\', "/");
    if normalized.starts_with('/') || normalized.contains(':') {
        bail!("artifact name {name:?} must be a relative path");
    }
    for segment in normalized.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            bail!("artifact name {name:?} contains an invalid path segment");
        }
    }
    if base64.len() > MAX_ARTIFACT_BASE64_BYTES {
        bail!("artifact {name:?} exceeds the {MAX_ARTIFACT_BYTES}-byte limit");
    }
    let path = output_dir.join(&normalized);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    let bytes = decode_artifact(name, base64, MAX_ARTIFACT_BYTES)?;
    let len = bytes.len();
    std::fs::write(&path, bytes).with_context(|| format!("failed to write {}", path.display()))?;
    Ok((path, len))
}

fn decode_artifact(name: &str, base64: &str, max_bytes: usize) -> Result<Vec<u8>> {
    let bytes = BASE64
        .decode(base64.as_bytes())
        .with_context(|| format!("artifact {name:?} carries invalid base64"))?;
    if bytes.len() > max_bytes {
        bail!("artifact {name:?} exceeds the {max_bytes}-byte limit");
    }
    Ok(bytes)
}

fn human_bytes(len: usize) -> String {
    if len >= 1024 * 1024 {
        format!("{:.1} MiB", len as f64 / (1024.0 * 1024.0))
    } else if len >= 1024 {
        format!("{:.1} KiB", len as f64 / 1024.0)
    } else {
        format!("{len} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quiet_poll_stops_as_the_deadline_it_reached() {
        let now = Instant::now();
        let later = now + Duration::from_secs(30);
        assert_eq!(
            poll_deadline_stop(now, Some(now - Duration::from_millis(1)), later, later),
            Some(PollDeadlineStop::Cancelled)
        );
        assert_eq!(
            poll_deadline_stop(now, None, now - Duration::from_millis(1), later),
            Some(PollDeadlineStop::RunDeadline)
        );
        assert_eq!(
            poll_deadline_stop(now, None, later, now - Duration::from_millis(1)),
            Some(PollDeadlineStop::Watchdog)
        );
        assert!(poll_deadline_stop(now, None, later, later).is_none());
    }

    #[test]
    fn preparation_holds_the_watchdog_to_its_bound_and_moves_the_run_deadline() {
        let start = Instant::now();
        let mut clock = RunClock::new(start + Duration::from_secs(60));
        let case_budget = Duration::from_secs(30);
        clock.note("preparing", start);
        let later = start + Duration::from_secs(200);
        assert!(
            clock.watchdog_at(start, case_budget) > later,
            "no case runs: the case budget does not apply"
        );
        assert_eq!(clock.poll_deadline(later), start + Duration::from_secs(260));
        assert!(
            clock.watchdog_at(start, case_budget)
                < start + PREPARATION_BOUND + Duration::from_secs(10),
            "a preparation that never ends still stops"
        );
        clock.note("prepared", later);
        assert_eq!(
            clock.poll_deadline(later + Duration::from_secs(5)),
            start + Duration::from_secs(260)
        );
        assert_eq!(
            clock.watchdog_at(later, case_budget),
            later + case_budget + WATCHDOG_GRACE
        );
        clock.note("prepared", later + Duration::from_secs(9));
        assert_eq!(
            clock.poll_deadline(later),
            start + Duration::from_secs(260),
            "an unpaired end moves nothing"
        );
    }

    #[test]
    fn a_poll_waits_for_its_answer_or_the_next_deadline() {
        let now = Instant::now();
        let soon = now + Duration::from_secs(20);
        let later = now + Duration::from_secs(600);
        assert_eq!(
            soonest_poll_deadline(None, later, soon).saturating_duration_since(now),
            Duration::from_secs(20)
        );
        assert_eq!(poll_wait(now, later), POLL_ANSWER_WAIT);
        let close = now + Duration::from_secs(3);
        assert_eq!(poll_wait(now, close), Duration::from_secs(3));
    }

    #[test]
    fn a_budget_over_the_runtime_ceiling_names_the_way_out() {
        let error = parse_timeout_secs("5400").unwrap_err();

        // The old message only printed the range, which left the caller of a
        // long suite with nowhere to go.
        assert!(error.contains("--shard"), "{error}");
        assert_eq!(parse_timeout_secs("3600").unwrap(), 3600);
        assert!(parse_timeout_secs("0").is_err());
    }

    #[test]
    fn artifact_size_uses_decoded_bytes() {
        let output = tempfile::tempdir().unwrap();
        let (path, len) = write_artifact(output.path(), "nested/a.txt", "aGk=").unwrap();

        assert_eq!(len, 2);
        assert_eq!(std::fs::read(path).unwrap(), b"hi");
    }

    #[test]
    fn artifact_path_cannot_escape_output_directory() {
        let output = tempfile::tempdir().unwrap();

        assert!(write_artifact(output.path(), "../a.txt", "aGk=").is_err());
        assert!(write_artifact(output.path(), "/a.txt", "aGk=").is_err());
    }

    #[test]
    fn artifact_decoded_size_is_revalidated() {
        assert!(decode_artifact("a.bin", "AAAA", 2).is_err());
    }

    #[test]
    fn no_session_hint_points_at_lingxia_dev() {
        assert_eq!(
            NO_SESSION_HINT,
            "No running app session for this project. Start one with `lingxia dev` (or \
             `lingxia dev --background` in scripts)."
        );
        assert!(
            TEST_NO_SESSION_HINT
                .lines()
                .next()
                .unwrap()
                .contains("`lingxia dev --background && lxdev test <paths>`")
        );
        assert!(looks_unreachable(&anyhow::Error::new(
            lingxia_control_protocol::dev_session::select::SelectError::NoSessions
        )));
        assert!(looks_unreachable(&anyhow!("WebSocket handshake failed")));
        assert!(!looks_unreachable(&anyhow!("duplicate test id")));
    }

    #[test]
    fn a_failure_line_names_the_action_page_instance_and_code() {
        let detail = |value: serde_json::Value| value.as_object().unwrap().clone();
        assert_eq!(
            failed_at(&detail(json!({
                "code": "E_PAGE_NOT_ACTIVE",
                "failedAction": "page.click [data-testid=save]",
                "page": { "name": "devices", "instanceId": "a1b2" },
            })))
            .as_deref(),
            Some(
                r#"failed at page.click [data-testid=save] on page "devices" (#a1b2) — E_PAGE_NOT_ACTIVE"#
            )
        );
        assert_eq!(
            failed_at(&detail(
                json!({ "page": { "name": null, "instanceId": "c3d4" } })
            ))
            .as_deref(),
            Some("failed on page (#c3d4)")
        );
        assert_eq!(
            failed_at(&detail(json!({
                "failedAction": "page.click [data-testid=open]",
                "page": { "name": "home", "instanceId": "e5f6", "hidden": "page hidden (window covered or display asleep): animations are paused" },
            })))
            .as_deref(),
            Some(
                r#"failed at page.click [data-testid=open] on page "home" (#e5f6); page hidden (window covered or display asleep): animations are paused"#
            )
        );
        assert_eq!(
            failed_at(&detail(json!({ "failedAction": "page.eval" }))).as_deref(),
            Some("failed at page.eval")
        );
        // Code alone is already printed as its own field.
        assert_eq!(failed_at(&detail(json!({ "code": "E_EVAL_SCRIPT" }))), None);
    }

    #[test]
    fn failures_flatten_only_failing_cases() {
        let cases = vec![
            json!({ "id": "ok", "title": "ok", "status": "passed" }),
            json!({
                "id": "save", "title": "save", "file": "specs/save.ts", "line": 3,
                "status": "failed",
                "attachments": [
                    { "name": "forensics.json", "path": "attachments/save/attempt-1/forensics.json" },
                    { "name": "failure.png", "path": "attachments/save/attempt-1/failure.png" },
                ],
                "error": {
                    "phase": "body", "code": "E_PAGE_NOT_ACTIVE", "message": "page is not active: devices",
                    "failedAction": "page.click [data-testid=save]",
                    "page": { "name": "home", "instanceId": "a1b2" },
                },
            }),
            json!({ "id": "hung", "title": "hung", "status": "timeout" }),
        ];
        assert_eq!(
            failure_records(&cases),
            json!([
                {
                    "id": "save", "title": "save", "file": "specs/save.ts", "line": 3,
                    "phase": "body", "code": "E_PAGE_NOT_ACTIVE", "message": "page is not active: devices",
                    "failedAction": "page.click [data-testid=save]",
                    "page": { "name": "home", "instanceId": "a1b2" },
                    "screenshot": "attachments/save/attempt-1/failure.png",
                },
                { "id": "hung", "title": "hung", "message": "timeout" },
            ])
        );
    }

    #[test]
    fn partial_report_preserves_json_fields() {
        let dir = tempfile::tempdir().unwrap();
        write_partial_report(
            dir.path(),
            "run-1",
            &HashMap::new(),
            &HashMap::new(),
            "2026-01-01T00:00:00Z",
            1234,
            &[StreamedCase {
                record: json!({}),
                name: "home".into(),
                full_name: "home".into(),
                status: Some(TestCaseStatus::Passed),
                duration_ms: 10,
                covers: vec!["lx.host".into()],
                steps: vec![json!({ "name": "greet", "path": "greet", "status": "passed" })],
            }],
            write_file,
        )
        .unwrap();
        let text = std::fs::read_to_string(dir.path().join("report.json")).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["partial"], serde_json::json!(true));
        assert_eq!(value["total"], serde_json::json!(1));
        assert_eq!(value["passed"], serde_json::json!(1));
        assert_eq!(value["cases"][0]["covers"][0], serde_json::json!("lx.host"));
        // Same shape as the in-runtime reporter so one parser reads both paths.
        for key in [
            "meta",
            "filtered",
            "failed",
            "skipped",
            "timeout",
            "duration_ms",
            "failures",
        ] {
            assert!(value.get(key).is_some(), "partial report is missing {key}");
        }
        assert!(!dir.path().join("report.html").exists());
    }
}

fn interrupted_outcome(
    state: TestRunState,
    message: String,
    elapsed: Duration,
    console: Vec<(String, String)>,
    artifacts: Vec<(String, PathBuf, usize)>,
    streamed: Vec<StreamedCase>,
) -> Outcome {
    Outcome {
        app_not_live: false,
        state,
        result: Some(TestRunResult {
            duration_ms: elapsed.as_millis() as u64,
            error: Some(TestRunError {
                name: "TestRunInterrupted".into(),
                message,
                stack: None,
                causes: vec![],
                detail: Default::default(),
            }),
            report: None,
        }),
        console,
        artifacts,
        streamed,
        partial: true,
        run_errors: Vec::new(),
    }
}

/// Bring report.json, report.html and junit.xml in line with how the run
/// ended: interrupted cases regraded, and the run's own error and
/// run-level errors in each. The framework's report.html is kept and the
/// errors put at its top.
fn complete_client_reports(
    output: &Path,
    run_id: &str,
    outcome: &Outcome,
    write: WriteFile,
) -> Result<()> {
    let path = output.join("report.json");
    let mut report: serde_json::Value = serde_json::from_slice(&std::fs::read(&path)?)?;
    report["schema_version"] = json!(1);
    report["partial"] = json!(outcome.partial);
    report["state"] = json!(outcome.state.as_str());
    report["run_id"] = json!(run_id);
    report["error"] = serde_json::to_value(outcome.result.as_ref().and_then(|r| r.error.as_ref()))?;
    report["run_errors"] = json!(
        outcome
            .run_errors
            .iter()
            .map(|message| json!({ "message": message }))
            .collect::<Vec<_>>()
    );
    let message = report["error"]["message"]
        .as_str()
        .unwrap_or(if outcome.partial {
            "The test run did not finish"
        } else if !outcome.run_errors.is_empty() {
            "The cases finished, but the run did not"
        } else {
            "Run completed"
        })
        .to_owned();
    if let Some(cases) = report["cases"].as_array_mut() {
        for (case, streamed) in cases.iter_mut().zip(&outcome.streamed) {
            if outcome.partial && streamed.status.is_none() {
                if streamed.record["started"] == true {
                    let status = match outcome.state {
                        TestRunState::Cancelled => "skipped",
                        TestRunState::TimedOut => "timeout",
                        _ => "failed",
                    };
                    case["status"] = json!(status);
                    case["reason"] = json!(message);
                    case["error"] = if status == "skipped" {
                        serde_json::Value::Null
                    } else {
                        json!({"name":"TestRunInterrupted","message":message})
                    };
                } else {
                    case["reason"] = json!("Not run: the test run was interrupted");
                }
            }
            if outcome.partial {
                let status = case["status"].as_str().unwrap_or("failed");
                let steps = normalized_steps(
                    case["steps"].as_array().map(Vec::as_slice).unwrap_or(&[]),
                    status,
                );
                case["steps"] = json!(steps);
            }
        }
    }
    let cases = report["cases"].as_array().cloned().unwrap_or_default();
    for status in ["passed", "failed", "skipped", "timeout", "xfail", "xpass"] {
        report[status] = json!(cases.iter().filter(|c| c["status"] == status).count());
    }
    // Interruption can regrade cases, so derive the flat list from the result.
    report["failures"] = failure_records(&cases);
    let title = if outcome.partial {
        "Incomplete test run"
    } else if outcome.result.as_ref().is_some_and(|r| r.error.is_some())
        || !outcome.run_errors.is_empty()
    {
        "Failed test run"
    } else {
        "Test report"
    };
    let mut html = format!(
        "<!doctype html><meta charset=\"utf-8\"><title>{title}</title><style>body{{font:16px system-ui;max-width:1000px;margin:40px auto;padding:20px}}td,th{{text-align:left;padding:12px;border-bottom:1px solid #ddd}}pre{{white-space:pre-wrap}}a{{color:#2563eb}}</style><h1>{title}</h1><p>{}</p><p><a href=\"report.json\">JSON report</a> · <a href=\"events.jsonl\">Event journal</a></p><table><tr><th>Test</th><th>Status</th><th>Details</th></tr>",
        escape_markup(&message)
    );
    let has_run_error =
        outcome.partial || outcome.result.as_ref().is_some_and(|r| r.error.is_some());

    for case in &cases {
        let name = escape_markup(case["full_name"].as_str().unwrap_or("unknown"));
        let status = case["status"].as_str().unwrap_or("skipped");
        let detail = escape_markup(
            case["error"]["message"]
                .as_str()
                .or(case["reason"].as_str())
                .unwrap_or(""),
        );
        let calls = crate::test_network::network_lines(&case["error"]["network"]);
        let network = if calls.is_empty() {
            String::new()
        } else {
            format!(
                "<p>Logic fetch calls before the failure:</p><pre>{}</pre>",
                escape_markup(&calls.join("\n"))
            )
        };
        html.push_str(&format!(
            "<tr><td>{name}</td><td>{status}</td><td><pre>{detail}</pre>{network}</td></tr>"
        ));
    }
    html.push_str("</table>");
    html.push_str(&run_errors_html(&outcome.run_errors));
    let xml = render_final_junit(&report, outcome, has_run_error, &message);
    let json_path = &path;
    write(json_path, &serde_json::to_vec_pretty(&report)?)
        .with_context(|| format!("failed to write {}", json_path.display()))?;
    let html_path = output.join("report.html");
    let framework_page = outcome
        .artifacts
        .iter()
        .any(|(name, _, _)| name == "report.html");
    if !framework_page {
        write(&html_path, html.as_bytes())
            .with_context(|| format!("failed to write {}", html_path.display()))?;
    } else if has_run_error || !outcome.run_errors.is_empty() {
        let page = std::fs::read_to_string(&html_path)
            .with_context(|| format!("failed to read {}", html_path.display()))?;
        let mut banner = format!(
            "<section style=\"border:2px solid #dc2626;padding:12px;margin:12px 0\"><strong>{}</strong>",
            escape_markup(if has_run_error {
                &message
            } else {
                "The cases finished, but the run did not"
            })
        );
        banner.push_str(&run_errors_html(&outcome.run_errors));
        banner.push_str("</section>");
        write(
            &html_path,
            with_banner(&page, &banner, outcome.partial).as_bytes(),
        )
        .with_context(|| format!("failed to write {}", html_path.display()))?;
    }
    let junit_path = output.join("junit.xml");
    write(&junit_path, xml.as_bytes())
        .with_context(|| format!("failed to write {}", junit_path.display()))?;
    Ok(())
}

fn run_errors_html(errors: &[String]) -> String {
    if errors.is_empty() {
        return String::new();
    }
    let items: String = errors
        .iter()
        .map(|error| format!("<li><pre>{}</pre></li>", escape_markup(error)))
        .collect();
    format!("<h2>Run errors</h2><ul class=\"run-errors\">{items}</ul>")
}

/// `xfail` is `<skipped type="xfail">` (pytest's form): the run passes, but a
/// declared-broken test must not count as a pass to a JUnit consumer.
fn junit_skipped(case: &serde_json::Value) -> bool {
    matches!(case["status"].as_str(), Some("skipped" | "xfail"))
}

/// The final JUnit, from the same cases as report.json plus one testcase
/// per run error.
fn render_final_junit(
    report: &serde_json::Value,
    outcome: &Outcome,
    has_run_error: bool,
    message: &str,
) -> String {
    let cases = report["cases"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    let mut groups: Vec<(&str, Vec<&serde_json::Value>)> = Vec::new();
    for case in cases {
        let suite = case["suite"].as_str().unwrap_or("tests");
        if let Some((_, items)) = groups.iter_mut().find(|(name, _)| *name == suite) {
            items.push(case);
        } else {
            groups.push((suite, vec![case]));
        }
    }
    let run_error_count = usize::from(has_run_error) + outcome.run_errors.len();
    let failures = cases
        .iter()
        .filter(|case| {
            matches!(
                case["status"].as_str(),
                Some("failed" | "timeout" | "xpass")
            )
        })
        .count();
    let skipped = cases.iter().filter(|case| junit_skipped(case)).count();
    let mut xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><testsuites name=\"@lingxia/test\" tests=\"{}\" failures=\"{failures}\" errors=\"{run_error_count}\" skipped=\"{skipped}\" time=\"{:.3}\">",
        cases.len() + run_error_count,
        report["duration_ms"].as_u64().unwrap_or_default() as f64 / 1000.0,
    );
    for (suite, items) in groups {
        let suite_failures = items
            .iter()
            .filter(|case| {
                matches!(
                    case["status"].as_str(),
                    Some("failed" | "timeout" | "xpass")
                )
            })
            .count();
        let suite_skipped = items.iter().filter(|case| junit_skipped(case)).count();
        let duration: u64 = items
            .iter()
            .map(|case| case["duration_ms"].as_u64().unwrap_or_default())
            .sum();
        xml.push_str(&format!(
            "<testsuite name=\"{}\" tests=\"{}\" failures=\"{suite_failures}\" errors=\"0\" skipped=\"{suite_skipped}\" time=\"{:.3}\" timestamp=\"{}\">",
            escape_markup(suite), items.len(), duration as f64 / 1000.0,
            escape_markup(report["meta"]["started_at"].as_str().unwrap_or("")),
        ));
        for case in items {
            let title = case["title"]
                .as_str()
                .or(case["name"].as_str())
                .unwrap_or("unknown");
            let name = match case["repeat"].as_u64() {
                Some(repeat) => format!("{title} [repeat {repeat}]"),
                None => title.to_owned(),
            };
            xml.push_str(&format!(
                "<testcase name=\"{}\" classname=\"{}\" time=\"{:.3}\"",
                escape_markup(&name),
                escape_markup(suite),
                case["duration_ms"].as_u64().unwrap_or_default() as f64 / 1000.0,
            ));
            if let Some(file) = case["file"].as_str() {
                xml.push_str(&format!(" file=\"{}\"", escape_markup(file)));
            }
            if let Some(line) = case["line"].as_u64() {
                xml.push_str(&format!(" line=\"{line}\""));
            }
            xml.push('>');
            let status = case["status"].as_str().unwrap_or("skipped");
            if status == "xfail" {
                xml.push_str(&format!(
                    "<skipped type=\"xfail\" message=\"{}\"/>",
                    escape_markup(
                        case["reason"]
                            .as_str()
                            .unwrap_or("test.fail: failed as declared")
                    )
                ));
            } else if status == "skipped" {
                xml.push_str(&format!(
                    "<skipped message=\"{}\"/>",
                    escape_markup(case["reason"].as_str().unwrap_or("pending"))
                ));
            } else if matches!(status, "failed" | "timeout" | "xpass") {
                let error = &case["error"];
                let detail = error["message"].as_str().unwrap_or(status);
                let stack = error["stack"].as_str().unwrap_or("");
                xml.push_str(&format!(
                    "<failure message=\"{}\" type=\"{}\">{}{}</failure>",
                    escape_markup(detail.lines().next().unwrap_or(detail)),
                    escape_markup(error["name"].as_str().unwrap_or("Error")),
                    escape_markup(detail),
                    if stack.is_empty() {
                        String::new()
                    } else {
                        format!("&#10;&#10;{}", escape_markup(stack))
                    },
                ));
            }
            if case["flaky"] == true {
                let attempts = case["attempts"].as_array().map(Vec::len).unwrap_or(1);
                xml.push_str(&format!(
                    "<system-out>Flaky: passed after {attempts} attempts</system-out>"
                ));
            }
            let mut properties = String::new();
            for key in ["covers", "tags"] {
                if let Some(values) = case[key].as_array() {
                    let values = values
                        .iter()
                        .filter_map(|value| value.as_str())
                        .collect::<Vec<_>>();
                    if !values.is_empty() {
                        properties.push_str(&format!(
                            "<property name=\"{key}\" value=\"{}\"/>",
                            escape_markup(&values.join(" "))
                        ));
                    }
                }
            }
            if !properties.is_empty() {
                xml.push_str(&format!("<properties>{properties}</properties>"));
            }
            xml.push_str("</testcase>");
        }
        xml.push_str("</testsuite>");
    }
    if run_error_count > 0 {
        xml.push_str(&format!("<testsuite name=\"runner\" tests=\"{run_error_count}\" failures=\"0\" errors=\"{run_error_count}\">"));
        if has_run_error {
            let label = if outcome.partial {
                "run interrupted"
            } else {
                "run error"
            };
            xml.push_str(&format!(
                "<testcase name=\"{label}\"><error message=\"{}\"/></testcase>",
                escape_markup(message)
            ));
        }
        for error in &outcome.run_errors {
            xml.push_str(&format!(
                "<testcase name=\"run error\"><error message=\"{}\"/></testcase>",
                escape_markup(error)
            ));
        }
        xml.push_str("</testsuite>");
    }
    xml.push_str("</testsuites>");
    xml
}

/// `page` with `banner` at the top of its body.
fn with_banner(page: &str, banner: &str, partial: bool) -> String {
    let verdict = if partial { "Incomplete" } else { "Run failed" };
    let tone = if partial {
        "hero tone-warn"
    } else {
        "hero tone-fail"
    };
    let page = page
        .replacen(
            "<span class=\"verdict\">Passed</span>",
            &format!("<span class=\"verdict\">{verdict}</span>"),
            1,
        )
        .replacen("hero tone-pass", tone, 1);
    let at = page
        .find("<body")
        .and_then(|start| page[start..].find('>').map(|end| start + end + 1))
        .unwrap_or(0);
    format!("{}{banner}{}", &page[..at], &page[at..])
}

fn escape_markup(value: &str) -> String {
    value
        .chars()
        .filter(|ch| *ch >= ' ' || matches!(ch, '\n' | '\r' | '\t'))
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// `value` as one shell word: as is when it needs no quoting.
fn shell_quote(value: &str) -> String {
    if !value.is_empty()
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-./:@+=,".contains(&b))
    {
        return value.to_string();
    }
    #[cfg(not(windows))]
    let escaped = value.replace('\'', "'\\''");
    #[cfg(windows)]
    let escaped = value.replace('\'', "''");
    format!("'{escaped}'")
}

fn print_code_frame(position: &MappedPosition, bundle: &TestBundle) {
    let disk = std::fs::read_to_string(&position.source).ok();
    let Some(source) = bundle.source_content(&position.source).or(disk.as_deref()) else {
        return;
    };
    for (index, line) in source
        .lines()
        .enumerate()
        .skip(position.line.saturating_sub(3) as usize)
        .take(5)
    {
        let number = index + 1;
        let marker = if number == position.line as usize {
            ">"
        } else {
            " "
        };
        eprintln!("  {marker} {number:4} | {line}");
    }
}

#[cfg(test)]
mod recovery_tests {
    use super::*;

    #[test]
    fn interrupted_steps_keep_the_public_shape_and_never_pass_silently() {
        let steps = normalized_steps(
            &[json!({
                "name": "wait for order", "path": "wait for order", "status": "running",
                "steps": [{"name": "read status", "path": "wait for order > read status", "status": "running"}]
            })],
            "timeout",
        );
        for step in [&steps[0], &steps[0]["steps"][0]] {
            assert_eq!(step["status"], "timeout");
            assert_eq!(step["duration_unknown"], true);
            assert!(step["duration_ms"].is_number());
            assert!(step["steps"].is_array());
            assert!(step["assertions"].is_array());
            assert!(step["attachments"].is_array());
        }
    }

    #[test]
    fn final_junit_writes_xfail_as_skipped_not_passed() {
        let report = json!({
            "duration_ms": 3, "meta": {"started_at": "2026-01-01T00:00:00Z"},
            "cases": [
                {"title": "known broken", "suite": "s.test.ts", "status": "xfail",
                 "reason": "upstream", "duration_ms": 1, "covers": ["AC-ORDER-01"]},
                {"title": "declared", "suite": "s.test.ts", "status": "xfail", "duration_ms": 1},
                {"title": "works", "suite": "s.test.ts", "status": "passed", "duration_ms": 1}
            ]
        });
        let outcome = Outcome {
            app_not_live: false,
            state: TestRunState::Passed,
            result: None,
            console: vec![],
            artifacts: vec![],
            partial: false,
            streamed: vec![],
            run_errors: vec![],
        };
        let xml = render_final_junit(&report, &outcome, false, "Run completed");
        assert!(
            xml.contains("<skipped type=\"xfail\" message=\"upstream\"/>"),
            "{xml}"
        );
        assert!(
            xml.contains("<skipped type=\"xfail\" message=\"test.fail: failed as declared\"/>"),
            "{xml}"
        );
        assert!(!xml.contains("<system-out>test.fail"), "{xml}");
        assert!(xml.contains("<testsuites name=\"@lingxia/test\" tests=\"3\" failures=\"0\" errors=\"0\" skipped=\"2\""), "{xml}");
        assert!(
            xml.contains("tests=\"3\" failures=\"0\" errors=\"0\" skipped=\"2\" time"),
            "{xml}"
        );
    }

    #[test]
    fn final_junit_keeps_finished_case_identity_when_run_errors_arrive() {
        let report = json!({
            "duration_ms": 15, "meta": {"started_at": "2026-01-01T00:00:00Z"},
            "cases": [{
                "title": "saves order", "suite": "orders.test.ts", "repeat": 2,
                "file": "orders.test.ts", "line": 42, "status": "passed", "duration_ms": 15,
                "covers": ["ORDER-1"], "tags": ["checkout"], "flaky": true,
                "attempts": [{}, {}]
            }]
        });
        let outcome = Outcome {
            app_not_live: false,
            state: TestRunState::InternalError,
            result: None,
            console: vec![],
            artifacts: vec![],
            partial: false,
            streamed: vec![],
            run_errors: vec!["profile export failed".into()],
        };
        let xml = render_final_junit(&report, &outcome, false, "Run completed");
        assert!(xml.contains("name=\"orders.test.ts\""));
        assert!(xml.contains("name=\"saves order [repeat 2]\""));
        assert!(xml.contains("file=\"orders.test.ts\" line=\"42\""));
        assert!(xml.contains("name=\"covers\" value=\"ORDER-1\""));
        assert!(xml.contains("Flaky: passed after 2 attempts"));
        assert!(xml.contains("profile export failed"));
    }

    #[test]
    fn interrupted_run_keeps_failures_and_creates_all_reports() {
        let dir = tempfile::tempdir().unwrap();
        let cases = vec![
            StreamedCase {
                name: "completed failure".into(),
                full_name: "completed failure".into(),
                status: Some(TestCaseStatus::Failed),
                duration_ms: 7,
                covers: vec![],
                steps: vec![],
                record: json!({"id":"stable-id", "error":{"name":"AssertionError","message":"a < b", "actual":"a", "expected":"b"},
                "attachments":[{"name":"failure.png", "path":"attachments/failure.png"}]}),
            },
            StreamedCase {
                name: "not started".into(),
                full_name: "not started".into(),
                status: None,
                duration_ms: 0,
                covers: vec![],
                steps: vec![],
                record: json!({"id":"pending"}),
            },
        ];
        let outcome = interrupted_outcome(
            TestRunState::Cancelled,
            "cancelled by user".into(),
            Duration::from_millis(1400),
            vec![],
            vec![],
            cases,
        );
        write_partial_report(
            dir.path(),
            "run",
            &HashMap::new(),
            &HashMap::new(),
            "2026-01-01T00:00:00Z",
            1400,
            &outcome.streamed,
            write_file,
        )
        .unwrap();
        complete_client_reports(dir.path(), "run", &outcome, write_file).unwrap();
        let report: serde_json::Value =
            serde_json::from_slice(&std::fs::read(dir.path().join("report.json")).unwrap())
                .unwrap();
        assert_eq!(report["state"], "cancelled");
        assert_eq!(report["duration_ms"], 1400);
        assert_eq!(report["cases"][0]["error"]["expected"], "b");
        assert_eq!(report["cases"][1]["status"], "skipped");
        let html = std::fs::read_to_string(dir.path().join("report.html")).unwrap();
        assert!(html.contains("a &lt; b"));
        let junit = std::fs::read_to_string(dir.path().join("junit.xml")).unwrap();
        assert!(junit.contains("<error"));
        assert!(junit.contains("<failure"));
        assert!(junit.contains("<skipped"));
    }

    #[test]
    fn poll_recovers_connection_loss_and_retains_terminal_timeout_events() {
        use lingxia_control_protocol::{ControlResponse, dev_session::DevSessionMessage};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            // A dropped read must retry the same event cursor, not lose the run.
            let (stream, _) = listener.accept().unwrap();
            let mut dropped = tungstenite::accept(stream).unwrap();
            while let Ok(message) = dropped.read() {
                if let Ok(DevSessionMessage::Request(request)) =
                    serde_json::from_str(message.to_text().unwrap())
                {
                    assert_eq!(request.params.unwrap()["after_seq"], 0);
                    break;
                }
            }
            drop(dropped);
            let (stream, _) = listener.accept().unwrap();
            let mut socket = tungstenite::accept(stream).unwrap();
            loop {
                let msg = socket.read().unwrap();
                let wire: DevSessionMessage = serde_json::from_str(msg.to_text().unwrap()).unwrap();
                if let DevSessionMessage::Request(request) = wire {
                    let response = DevSessionMessage::Response(ControlResponse::success(
                        request.id,
                        Some(json!({
                            "run_id":"r", "state":"timed_out", "next_seq":2,
                            "events":[{"seq":1,"kind":"case_started","name":"hung","full_name":"hung","timeout_ms":100}],
                            "result":{"duration_ms":200,"error":{"name":"TimeoutError","message":"global deadline"}}
                        })),
                    ));
                    socket
                        .send(tungstenite::Message::Text(
                            serde_json::to_string(&response).unwrap().into(),
                        ))
                        .unwrap();
                    break;
                }
            }
        });
        let session: SessionInfo = serde_json::from_value(json!({"session_id":"test","project_root":".","target":"macos", "pid":1,"ws_url":format!("ws://{address}"),"log_file":""})).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let run = ActiveRun::new(&session.ws_url, "r");
        let outcome = poll_until_terminal(
            &session,
            &run,
            dir.path(),
            true,
            false,
            false,
            &AtomicUsize::new(0),
            Duration::from_secs(1),
            &RunSecrets::new(&[], &[]),
        )
        .unwrap();
        // The host reported the run over; dropping must not cancel it.
        assert!(run.settled.get());
        drop(run);
        server.join().unwrap();
        assert!(outcome.partial);
        assert_eq!(outcome.state, TestRunState::TimedOut);
        assert_eq!(outcome.result.unwrap().duration_ms, 200);
        let journal = std::fs::read_to_string(dir.path().join("events.jsonl")).unwrap();
        let event: serde_json::Value = serde_json::from_str(journal.trim()).unwrap();
        assert_eq!(event["schema_version"], 1);
        assert_eq!(event["kind"], "case_started");
    }

    #[test]
    fn a_poll_that_gets_no_answer_is_asked_again_and_the_run_goes_on() {
        use lingxia_control_protocol::{ControlResponse, dev_session::DevSessionMessage};
        fn next_request(
            socket: &mut tungstenite::WebSocket<std::net::TcpStream>,
        ) -> lingxia_control_protocol::ControlRequest {
            loop {
                let message = socket.read().unwrap();
                if let Ok(DevSessionMessage::Request(request)) =
                    serde_json::from_str(message.to_text().unwrap())
                {
                    return request;
                }
            }
        }
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            // The first poll is taken and never answered; the socket stays open.
            let (stream, _) = listener.accept().unwrap();
            let mut silent = tungstenite::accept(stream).unwrap();
            assert_eq!(next_request(&mut silent).params.unwrap()["after_seq"], 0);
            let (stream, _) = listener.accept().unwrap();
            let mut socket = tungstenite::accept(stream).unwrap();
            let request = next_request(&mut socket);
            assert_eq!(request.params.as_ref().unwrap()["after_seq"], 0);
            let response = DevSessionMessage::Response(ControlResponse::success(
                request.id,
                Some(json!({
                    "run_id":"r", "state":"passed", "next_seq":2,
                    "events":[{"seq":1,"kind":"case_started","name":"a","full_name":"a","timeout_ms":100}],
                    "result":{"duration_ms":300}
                })),
            ));
            socket
                .send(tungstenite::Message::Text(
                    serde_json::to_string(&response).unwrap().into(),
                ))
                .unwrap();
            drop(silent);
        });
        let session: SessionInfo = serde_json::from_value(json!({"session_id":"test","project_root":".","target":"windows", "pid":1,"ws_url":format!("ws://{address}"),"log_file":""})).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let run = ActiveRun::new(&session.ws_url, "r");
        let started = Instant::now();
        let outcome = poll_until_terminal(
            &session,
            &run,
            dir.path(),
            true,
            false,
            false,
            &AtomicUsize::new(0),
            Duration::from_secs(120),
            &RunSecrets::new(&[], &[]),
        )
        .unwrap();
        server.join().unwrap();
        assert_eq!(outcome.state, TestRunState::Passed);
        assert!(
            started.elapsed() < POLL_ANSWER_WAIT + Duration::from_secs(5),
            "re-asked after {:?}, not at the watchdog",
            started.elapsed()
        );
        let journal = std::fs::read_to_string(dir.path().join("events.jsonl")).unwrap();
        let lines: Vec<serde_json::Value> = journal
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(lines[0]["type"], "poll_unanswered");
        assert_eq!(lines[1]["kind"], "case_started");
    }
}

#[cfg(test)]
mod lifecycle_tests {
    use super::*;
    use clap::Parser;
    use lingxia_control_protocol::{ControlResponse, dev_session::DevSessionMessage};

    #[derive(Parser)]
    struct Harness {
        #[command(flatten)]
        options: TestOptions,
    }

    #[test]
    fn setup_modules_come_before_the_selected_files_once() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        for name in ["setup.ts", "a.test.ts", "shared.test.ts"] {
            std::fs::write(root.join(name), "").unwrap();
        }
        let files = vec![
            root.join("a.test.ts"),
            root.join("setup.ts"),
            root.join("shared.test.ts"),
        ];
        let entries = setup_first(&[PathBuf::from("setup.ts")], &files, &root).unwrap();
        assert_eq!(
            entries,
            vec![
                root.join("setup.ts"),
                root.join("a.test.ts"),
                root.join("shared.test.ts")
            ]
        );
        assert!(setup_first(&[PathBuf::from("missing.ts")], &files, &root).is_err());
    }

    fn options(args: &[&str]) -> TestOptions {
        Harness::try_parse_from(std::iter::once("test").chain(args.iter().copied()))
            .unwrap()
            .options
    }

    #[test]
    fn the_rerun_hint_repeats_the_effective_flags_without_secrets() {
        let options = options(&[
            "/project/tests/all.test.ts",
            "--timeout-secs",
            "60",
            "--openapi",
            "/contract.yaml",
            "--mock",
            "none",
            "--profile",
            "auth",
            "--profile-save=always",
            "--arg",
            "platform=macos",
            "--secret-arg",
            "token=abc123",
            "--tag",
            "unit",
        ]);
        let secrets = RunSecrets::new(&options.args, &options.secret_args);
        let rerun = Rerun {
            prefix: "lxdev test".into(),
            flags: rerun_flags(&options, &secrets),
            paths: shell_quote(&options.paths[0].raw),
            files: vec![],
            root: PathBuf::from("/project"),
        };
        let command = rerun_with_id(&rerun.selection(), "HOME-001");
        assert_eq!(
            command,
            "lxdev test /project/tests/all.test.ts --timeout-secs 60 \
             --openapi /contract.yaml --mock none --arg 'platform=<platform>' \
             --secret-arg 'token=<token>' --profile auth --profile-save=always \
             --id HOME-001"
        );
        assert!(!command.contains("abc123"));
        assert!(!command.contains("--session"), "no session id is taught");
    }

    #[test]
    fn a_failed_spec_reruns_by_its_line_unless_it_has_an_id_of_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        std::fs::create_dir_all(root.join("tests")).unwrap();
        std::fs::write(root.join("tests/cart.test.ts"), "").unwrap();
        let rerun = Rerun {
            prefix: "lxdev test".into(),
            flags: " --profile auth".into(),
            paths: "tests/".into(),
            files: vec![root.join("tests/cart.test.ts")],
            root: root.clone(),
        };
        let case = |id: &str, title: &str, file: &str, line: u64| json!({"id": id, "title": title, "file": file, "line": line, "status": "failed"});
        let cases = [
            case("empty-cart", "empty cart", "tests/cart.test.ts", 12),
            case("CART-2", "totals", "tests/cart.test.ts", 20),
            case("a", "a", "tests/cart.test.ts", 30),
            case("b", "b", "tests/cart.test.ts", 30),
            case("helper-made", "helper made", "tests/helpers.ts", 3),
        ];
        let line = |index: usize| rerun.case(&cases[index], &cases).unwrap();
        let shown = crate::test_select::display_path(
            &root.join("tests/cart.test.ts"),
            &std::env::current_dir().unwrap(),
        );
        assert_eq!(
            line(0),
            format!(
                "lxdev test {} --profile auth",
                shell_quote(&format!("{shown}:12"))
            )
        );
        assert_eq!(line(1), "lxdev test tests/ --profile auth --id CART-2");
        // Two specs on one line (a loop): only the id tells them apart.
        assert_eq!(line(2), "lxdev test tests/ --profile auth --id a");
        // Not a file the run was given.
        assert_eq!(line(4), "lxdev test tests/ --profile auth --id helper-made");
    }

    #[test]
    fn generated_ids_are_told_from_ids_of_a_specs_own() {
        assert!(generated_id(
            "empty-cart",
            "Empty cart!",
            "tests/cart.test.ts"
        ));
        assert!(!generated_id("CART-1", "Empty cart!", "tests/cart.test.ts"));
        assert!(generated_id("cart-2", "空的购物车", "tests/cart.test.ts"));
        assert!(generated_id("cart-2", "空的购物车", r"tests\cart.test.mjs"));
        assert!(!generated_id("CART-2", "空的购物车", "tests/cart.test.ts"));
        assert_eq!(file_stem("a/b/home.ts"), "home");
        assert_eq!(slug_title("  Hello, World  "), Some("hello-world".into()));
        assert_eq!(slug_title("--"), None);
    }

    #[test]
    fn the_rerun_command_is_kept_in_the_report() {
        let dir = tempfile::tempdir().unwrap();
        let report = dir.path().join("report.json");
        std::fs::write(
            &report,
            r#"{"cases":[{"id":"X-1","title":"x","status":"failed"},{"id":"y","status":"passed"}],"meta":{"args":{}}}"#,
        )
        .unwrap();
        let settings =
            options(&["t", "--preset", "ci", "--profile", "auth", "--profile-save"]).run_settings();
        let rerun = Rerun {
            prefix: "lxdev test".into(),
            flags: String::new(),
            paths: "tests/".into(),
            files: vec![],
            root: dir.path().to_path_buf(),
        };
        let reruns = record_rerun(&report, &rerun, &settings);
        let value: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&report).unwrap()).unwrap();
        assert_eq!(value["meta"]["rerun"], "lxdev test tests/");
        assert_eq!(
            value["meta"]["reruns"],
            json!({"X-1": "lxdev test tests/ --id X-1"})
        );
        assert_eq!(reruns["X-1"], "lxdev test tests/ --id X-1");
        assert_eq!(
            value["meta"][RUN_SETTINGS_KEY],
            json!({"preset": "ci", "profile": "auth", "profile_save": "pass"})
        );
        assert!(value["meta"]["args"].is_object());
        // A profile PATH is kept absolute.
        let by_path = options(&["t", "--profile", "snapshots/a.lxstate"]).run_settings();
        assert!(Path::new(by_path["profile"].as_str().unwrap()).is_absolute());
        // No report, nothing to do.
        assert!(record_rerun(&dir.path().join("missing.json"), &rerun, &json!({})).is_empty());
    }

    #[test]
    fn output_is_chosen_with_format_alone() {
        assert_eq!(options(&["t"]).output(), OutputFormat::Text);
        assert_eq!(
            options(&["t", "--format", "json"]).output(),
            OutputFormat::Json
        );
        assert_eq!(
            options(&["t", "--format", "jsonl"]).output(),
            OutputFormat::Jsonl
        );
        let pretty = options(&["t", "--format", "json", "--pretty"]);
        assert!(pretty.machine() && pretty.pretty && pretty.check_output().is_ok());
        // `--pretty` indents json and nothing else.
        assert!(Harness::try_parse_from(["test", "t", "--pretty"]).is_err());
        let err = options(&["t", "--format", "jsonl", "--pretty"])
            .check_output()
            .unwrap_err();
        assert!(
            err.to_string().contains("--pretty indents --format json"),
            "{err}"
        );
        // The 0.18 spellings are gone, not aliased.
        for gone in ["--json", "--jsonl", "--allow-no-tests"] {
            assert!(
                Harness::try_parse_from(["test", "t", gone]).is_err(),
                "{gone}"
            );
        }
        assert!(Harness::try_parse_from(["test", "t", "--format", "xml"]).is_err());
    }

    #[test]
    fn help_groups_flags_and_documents_exit_codes() {
        use clap::CommandFactory;
        let mut command = Harness::command();
        let help = command.render_long_help().to_string();
        for heading in [
            "Selection:",
            "Execution:",
            "Inputs:",
            "App data:",
            "Contract:",
            "Output:",
            "Exit codes:",
            "Examples:",
        ] {
            assert!(help.contains(heading), "{heading} missing from\n{help}");
        }
        for gone in [
            "--json ",
            "--jsonl",
            "--isolate",
            "--save-state",
            "--allow-no-tests",
        ] {
            assert!(!help.contains(gone), "{gone} is not a flag");
        }
        assert!(options(&["t", "--pass-with-no-tests"]).pass_with_no_tests);
    }

    #[test]
    fn last_failed_defaults_to_the_latest_run() {
        assert_eq!(
            options(&["t", "--last-failed"]).last_failed,
            Some(PathBuf::from(LATEST))
        );
        assert_eq!(
            options(&["t", "--last-failed", "old/report.json"]).last_failed,
            Some(PathBuf::from("old/report.json"))
        );
        let dir = tempfile::tempdir().unwrap();
        let run = dir.path().join("r1");
        std::fs::create_dir_all(&run).unwrap();
        std::fs::write(
            run.join("report.json"),
            r#"{"cases":[{"id":"A","status":"failed"},{"id":"B","status":"passed"},{"id":"C","status":"timeout"}]}"#,
        )
        .unwrap();
        let root = dir.path().join("test-results");
        update_latest(&root, &run);
        assert_eq!(
            read_latest(&root).unwrap(),
            std::fs::canonicalize(&run).unwrap()
        );
        // A newer run moves the pointer.
        let newer = dir.path().join("r2");
        std::fs::create_dir_all(&newer).unwrap();
        update_latest(&root, &newer);
        assert_eq!(
            read_latest(&root).unwrap(),
            std::fs::canonicalize(&newer).unwrap()
        );
        assert_eq!(
            failed_ids(&run.join("report.json")).unwrap(),
            vec!["A".to_string(), "C".to_string()]
        );
        assert!(
            resolve_report_path(&run, &root)
                .unwrap()
                .ends_with("report.json")
        );
        assert!(resolve_report_path(&dir.path().join("none"), &root).is_err());
        // `latest` is looked up in the results root given, not the cwd.
        std::fs::write(newer.join("report.json"), r#"{"cases":[]}"#).unwrap();
        assert_eq!(
            resolve_report_path(Path::new(LATEST), &root).unwrap(),
            std::fs::canonicalize(&newer).unwrap().join("report.json")
        );
        let err = resolve_report_path(Path::new(LATEST), &dir.path().join("elsewhere"))
            .unwrap_err()
            .to_string();
        assert!(err.contains("elsewhere"), "{err}");
    }

    #[test]
    fn a_run_written_into_the_root_itself_does_not_become_latest() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("test-results");
        let run = root.join("r1");
        std::fs::create_dir_all(&run).unwrap();
        update_latest(&root, &run);
        // `--output-dir test-results`: `latest` would point at itself.
        update_latest(&root, &root);
        assert_eq!(
            read_latest(&root).unwrap(),
            std::fs::canonicalize(&run).unwrap()
        );
    }

    #[test]
    fn last_failed_after_a_clean_run_starts_nothing_and_keeps_latest() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("results");
        let run = root.join("r1");
        std::fs::create_dir_all(&run).unwrap();
        std::fs::write(
            run.join("report.json"),
            r#"{"cases":[{"id":"A","status":"passed"},{"id":"B","status":"skipped"}]}"#,
        )
        .unwrap();
        update_latest(&root, &run);
        let root_arg = root.to_string_lossy().into_owned();
        let clean = options(&["t/", "--last-failed", "--output-root", &root_arg]);
        assert!(nothing_to_rerun(&clean).unwrap());
        assert_eq!(
            read_latest(&root).unwrap(),
            std::fs::canonicalize(&run).unwrap()
        );
        // With a failure there is something to run.
        std::fs::write(
            run.join("report.json"),
            r#"{"cases":[{"id":"A","status":"failed"}]}"#,
        )
        .unwrap();
        assert!(!nothing_to_rerun(&clean).unwrap());
        // Not a --last-failed run.
        assert!(!nothing_to_rerun(&options(&["t/", "--output-root", &root_arg])).unwrap());
    }

    #[test]
    fn the_report_subcommand_takes_no_entry() {
        let parsed = options(&["report"]);
        let Some(TestCommand::Report(report)) = parsed.command else {
            panic!("expected the report subcommand");
        };
        assert_eq!(report.run, PathBuf::from(LATEST));
        assert_eq!(report.format, ReportFormat::Text);
        let parsed = options(&[
            "report",
            "test-results/r1",
            "--failures",
            "--format",
            "junit",
        ]);
        let Some(TestCommand::Report(report)) = parsed.command else {
            panic!("expected the report subcommand");
        };
        assert!(report.failures);
        assert_eq!(report.format, ReportFormat::Junit);
    }

    #[test]
    fn recovery_is_advised_when_the_app_may_be_down() {
        let outcome = |state, app_not_live| Outcome {
            app_not_live,
            state,
            result: None,
            console: vec![],
            artifacts: vec![],
            partial: false,
            streamed: vec![],
            run_errors: Vec::new(),
        };
        assert!(!needs_recovery(
            &outcome(TestRunState::Failed, false),
            false
        ));
        assert!(needs_recovery(&outcome(TestRunState::Failed, true), false));
        assert!(needs_recovery(
            &outcome(TestRunState::TimedOut, false),
            false
        ));
        assert!(!needs_recovery(
            &outcome(TestRunState::Cancelled, false),
            true
        ));
        assert_eq!(exit_code(&outcome(TestRunState::Passed, false), false), 0);
        assert_eq!(exit_code(&outcome(TestRunState::Failed, false), false), 1);
        assert_eq!(
            exit_code(&outcome(TestRunState::Cancelled, false), true),
            130
        );
        let mut partial = outcome(TestRunState::Passed, false);
        partial.partial = true;
        assert_eq!(exit_code(&partial, false), 1);
    }

    /// Accepts one command, records `(method, params)`, answers success.
    fn one_shot_server() -> (String, std::thread::JoinHandle<(String, serde_json::Value)>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut socket = tungstenite::accept(stream).unwrap();
            loop {
                let message = socket.read().unwrap();
                let Ok(DevSessionMessage::Request(request)) =
                    serde_json::from_str(message.to_text().unwrap())
                else {
                    continue;
                };
                let seen = (request.method.clone(), request.params.clone().unwrap());
                let response = DevSessionMessage::Response(ControlResponse::success(
                    request.id,
                    Some(json!({"run_id": seen.1["run_id"], "state": "cancelled"})),
                ));
                socket
                    .send(tungstenite::Message::Text(
                        serde_json::to_string(&response).unwrap().into(),
                    ))
                    .unwrap();
                return seen;
            }
        });
        (url, handle)
    }

    /// Answers `count` single-command connections, recording each request.
    fn recording_server(
        count: usize,
        answer: serde_json::Value,
    ) -> (
        String,
        std::thread::JoinHandle<Vec<(String, serde_json::Value)>>,
    ) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            let mut seen = Vec::new();
            for _ in 0..count {
                let (stream, _) = listener.accept().unwrap();
                let mut socket = tungstenite::accept(stream).unwrap();
                loop {
                    let message = socket.read().unwrap();
                    let Ok(DevSessionMessage::Request(request)) =
                        serde_json::from_str(message.to_text().unwrap())
                    else {
                        continue;
                    };
                    seen.push((request.method.clone(), request.params.clone().unwrap()));
                    let response = DevSessionMessage::Response(ControlResponse::success(
                        request.id,
                        Some(answer.clone()),
                    ));
                    socket
                        .send(tungstenite::Message::Text(
                            serde_json::to_string(&response).unwrap().into(),
                        ))
                        .unwrap();
                    break;
                }
            }
            seen
        });
        (url, handle)
    }

    #[test]
    fn a_run_pauses_the_watcher_binds_it_and_always_resumes_it() {
        let (url, server) = recording_server(3, json!({ "paused": true, "leases": 1 }));
        let pause = WatchPause::acquire(&url).unwrap();
        pause.bind("run-9");
        let lease = pause.lease().to_string();
        // Any way out of the run — success, failure, `?`, a panic — drops it.
        drop(pause);
        let seen = server.join().unwrap();
        let methods_seen: Vec<&str> = seen.iter().map(|(method, _)| method.as_str()).collect();
        assert_eq!(
            methods_seen,
            [
                methods::session::watch::PAUSE,
                methods::session::watch::PAUSE,
                methods::session::watch::RESUME
            ]
        );
        assert_eq!(seen[0].1["lease"], lease.as_str());
        assert!(seen[0].1.get("run_id").is_none());
        assert!(seen[0].1["ttl_ms"].as_u64().unwrap() > POLL_ANSWER_WAIT.as_millis() as u64);
        assert_eq!(seen[1].1["run_id"], "run-9");
        assert_eq!(seen[2].1["lease"], lease.as_str());
    }

    #[test]
    fn list_and_run_share_one_session_lifecycle() {
        // Pause, start, bind; an interrupted run that did not end is
        // cancelled before the watcher resumes.
        let (url, server) = recording_server(
            5,
            json!({ "paused": true, "leases": 1, "run_id": "run-5", "state": "running" }),
        );
        let args = TestStartArgs {
            source: "void 0".into(),
            source_name: None,
            timeout_ms: Some(1_000),
            args: Default::default(),
            control: Default::default(),
            profile: None,
        };
        let session =
            SessionRun::start(&url, WatchPause::acquire(&url).unwrap(), &args, false, true)
                .unwrap();
        assert_eq!(session.run().run_id(), "run-5");
        assert!(!session.interrupted());
        session.interrupts().fetch_add(1, Ordering::SeqCst);
        assert!(session.interrupted());
        drop(session);
        let seen = server.join().unwrap();
        let methods_seen: Vec<&str> = seen.iter().map(|(method, _)| method.as_str()).collect();
        assert_eq!(
            methods_seen,
            [
                methods::session::watch::PAUSE,
                methods::session::test::START,
                methods::session::watch::PAUSE,
                methods::session::test::CANCEL,
                methods::session::watch::RESUME,
            ]
        );
        assert_eq!(seen[2].1["run_id"], "run-5");
        assert_eq!(seen[3].1["run_id"], "run-5");
    }

    const SIGNAL_CHILD_ENV: &str = "LXDEV_TEST_SIGNAL_CHILD";

    /// Runs only inside the subprocess spawned below: the handler is
    /// process-wide, so the signal must not reach the shared test process.
    #[test]
    fn termination_signal_child() {
        let Ok(signal) = std::env::var(SIGNAL_CHILD_ENV) else {
            return;
        };
        let interrupts = Arc::new(AtomicUsize::new(0));
        on_interrupt(InterruptTarget {
            interrupts: interrupts.clone(),
            ws_url: "ws://127.0.0.1:9".into(),
            run_id: "run-1".into(),
            lease: "lease-1".into(),
        })
        .unwrap();
        let status = std::process::Command::new("kill")
            .args([format!("-{signal}"), std::process::id().to_string()])
            .status()
            .unwrap();
        assert!(status.success());
        let deadline = Instant::now() + Duration::from_secs(5);
        while interrupts.load(Ordering::SeqCst) == 0 {
            assert!(
                Instant::now() < deadline,
                "SIG{signal} did not interrupt the run"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[cfg(unix)]
    #[test]
    fn sigterm_and_sighup_interrupt_the_run_like_ctrl_c() {
        for signal in ["TERM", "HUP"] {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "test::lifecycle_tests::termination_signal_child",
                    "--nocapture",
                ])
                .env(SIGNAL_CHILD_ENV, signal)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "SIG{signal}: {:?}\n{}",
                output.status,
                String::from_utf8_lossy(&output.stderr)
            );
            assert!(
                String::from_utf8_lossy(&output.stdout).contains("1 passed"),
                "child test did not run"
            );
        }
    }

    #[test]
    fn a_session_that_cannot_pause_the_watcher_fails_the_run() {
        // Nothing listens: the pause fails, and the run with it.
        let err = WatchPause::acquire("ws://127.0.0.1:9").err().unwrap();
        assert!(
            err.to_string().contains("did not pause its source watcher"),
            "{err}"
        );
    }

    #[test]
    fn an_abandoned_run_is_cancelled_when_the_client_gives_up() {
        let (url, server) = one_shot_server();
        drop(ActiveRun::new(&url, "run-7"));
        let (method, params) = server.join().unwrap();
        assert_eq!(method, methods::session::test::CANCEL);
        assert_eq!(params["run_id"], "run-7");
        assert_eq!(params["reason"], "client_gave_up");
    }

    #[test]
    fn an_explicit_cancel_is_sent_once() {
        let (url, server) = one_shot_server();
        let run = ActiveRun::new(&url, "run-8");
        run.cancel("hang_watchdog");
        let (_, params) = server.join().unwrap();
        assert_eq!(params["reason"], "hang_watchdog");
        // Nothing listens any more: a second cancel would fail to connect,
        // but the guard must not even try.
        assert!(run.settled.get());
        drop(run);
    }

    #[test]
    fn an_unwritable_output_dir_fails_before_the_run_starts() {
        let dir = tempfile::tempdir().unwrap();
        let blocker = dir.path().join("file");
        std::fs::write(&blocker, b"").unwrap();
        let target = blocker.join("out");
        assert!(ensure_writable_dir(&target).is_err());

        // No session is listening: reaching the Runner would fail differently.
        let session: SessionInfo = serde_json::from_value(json!({"session_id":"test","project_root":".","target":"macos","pid":1,"ws_url":"ws://127.0.0.1:9","log_file":""})).unwrap();
        let selection = Selection {
            files: vec![],
            identity: dir.path().to_path_buf(),
            root: dir.path().to_path_buf(),
            locations: None,
            shown: vec![],
        };
        let error = execute_inner(
            &session,
            options(&["--output-dir", target.to_str().unwrap()]),
            selection,
        )
        .unwrap_err();
        assert!(
            format!("{error:#}").contains("output directory"),
            "{error:#}"
        );
        assert!(!looks_unreachable(&error));

        let writable = dir.path().join("nested/out");
        ensure_writable_dir(&writable).unwrap();
        assert_eq!(std::fs::read_dir(&writable).unwrap().count(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn a_read_only_output_dir_is_refused() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let locked = dir.path().join("locked");
        std::fs::create_dir(&locked).unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();
        let result = ensure_writable_dir(&locked);
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
        // Root ignores permission bits; everyone else must be refused.
        if unsafe { libc::geteuid() } != 0 {
            assert!(format!("{:#}", result.unwrap_err()).contains("not writable"));
        }
    }

    #[test]
    fn cancel_active_needs_no_entry() {
        let parsed = options(&["--cancel-active"]);
        assert!(parsed.cancel_active && parsed.paths.is_empty());
    }

    #[test]
    fn a_run_from_an_attached_lxapp_tests_that_lxapp() {
        let dir = tempfile::tempdir().unwrap();
        let hop = dir.path().join("hop");
        std::fs::create_dir_all(hop.join("tests/pages")).unwrap();
        std::fs::write(hop.join("lxapp.json"), r#"{"appId":"hop-game"}"#).unwrap();
        let mut info: SessionInfo = serde_json::from_value(json!({
            "session_id": "a1b2c3",
            "project_root": dir.path().join("host"),
            "content": { "kind": "host", "path": dir.path().join("host") },
            "target": "android",
            "pid": 1,
            "ws_url": "ws://127.0.0.1:1",
            "log_file": "",
        }))
        .unwrap();
        info.attached = vec![
            lingxia_control_protocol::dev_session::broker::AttachedLxApp {
                app_id: "hop-game".into(),
                path: hop.display().to_string(),
            },
        ];
        let mut control = HashMap::new();
        subject_control(&mut control, &info, &hop.join("tests/pages"));
        assert_eq!(control.get("app").map(String::as_str), Some("hop-game"));

        // The host project's own tests keep testing what is in front.
        let mut control = HashMap::new();
        subject_control(&mut control, &info, &dir.path().join("host"));
        assert!(!control.contains_key("app"));
    }

    #[test]
    fn controls_travel_apart_from_user_args() {
        let parsed = options(&[
            "tests/",
            "--arg",
            "id=user-value",
            "--secret-arg",
            "pin=4711-9",
            "--id",
            "home",
            "--grep",
            "home",
            "--pass-with-no-tests",
        ]);
        let secrets = RunSecrets::new(&parsed.args, &parsed.secret_args);
        let args = secrets.spec_args();
        let control = run_control(&parsed, "macos", &secrets).unwrap();
        assert_eq!(args.len(), 2);
        assert_eq!(args["id"], "user-value");
        assert_eq!(args["pin"], "4711-9");
        assert_eq!(control["id"], "home");
        assert_eq!(control["grep"], "home");
        assert_eq!(control["platform"], "macos");
        assert_eq!(control["passWithNoTests"], "1");
        assert_eq!(control["retries"], "0");
        assert_eq!(control[SECRET_ARGS_KEY], r#"["pin"]"#);
    }

    #[test]
    fn the_default_budget_is_scaled_by_the_runtime() {
        let secrets = RunSecrets::new(&[], &[]);
        let scaled = options(&["tests/"]);
        assert_eq!(host_budget_secs(&scaled), MAX_TIMEOUT_SECS);
        let control = run_control(&scaled, "macos", &secrets).unwrap();
        assert_eq!(control["budgetPerSpecMs"], "30000");
        assert_eq!(control["budgetMinMs"], "300000");
        assert_eq!(control["budgetMaxMs"], "3600000");
        assert!(!control.contains_key("budgetMs"));

        let fixed = options(&["tests/", "--timeout-secs", "90"]);
        assert_eq!(host_budget_secs(&fixed), 90);
        let control = run_control(&fixed, "macos", &secrets).unwrap();
        assert_eq!(control["budgetMs"], "90000");
        assert!(!control.contains_key("budgetPerSpecMs"));
    }

    #[test]
    fn a_run_shows_the_app_in_english_unless_it_names_a_locale() {
        let secrets = RunSecrets::new(&[], &[]);
        let plain = run_control(&options(&["tests/"]), "macos", &secrets).unwrap();
        assert_eq!(plain["locale"], "en-US");
        let chosen = run_control(
            &options(&["tests/", "--language", "zh-CN"]),
            "macos",
            &secrets,
        )
        .unwrap();
        assert_eq!(chosen["locale"], "zh-CN");
    }

    #[test]
    fn a_run_selects_its_own_mocks_only_when_asked() {
        let secrets = RunSecrets::new(&[], &[]);
        let plain = run_control(&options(&["tests/"]), "macos", &secrets).unwrap();
        assert!(
            !plain.contains_key("mock"),
            "the session's selection applies"
        );
        let none = run_control(&options(&["tests/", "--mock", "none"]), "macos", &secrets).unwrap();
        assert_eq!(none["mock"], "none");
        // Said outright, it outranks lxdev.json, a rerun included.
        let session = options(&["tests/", "--mock", "session"]);
        let control = run_control(&session, "macos", &secrets).unwrap();
        assert!(!control.contains_key("mock"));
        assert!(rerun_flags(&session, &secrets).contains(" --mock session"));
    }

    #[test]
    fn shuffle_and_repeat_each_travel_as_controls() {
        let secrets = RunSecrets::new(&[], &[]);
        let seeded = options(&["tests/", "--shuffle=42", "--repeat-each", "3"]);
        let control = run_control(&seeded, "macos", &secrets).unwrap();
        assert_eq!(control["shuffle"], "42");
        assert_eq!(control["repeatEach"], "3");

        let random = options(&["tests/", "--shuffle"]);
        let control = run_control(&random, "macos", &secrets).unwrap();
        assert!(control["shuffle"].parse::<u32>().is_ok());
        assert!(!control.contains_key("repeatEach"));

        let plain = run_control(&options(&["tests/"]), "macos", &secrets).unwrap();
        assert!(!plain.contains_key("shuffle"));
        assert!(Harness::try_parse_from(["test", "tests/", "--shuffle=x"]).is_err());
        assert!(Harness::try_parse_from(["test", "tests/", "--repeat-each", "0"]).is_err());
    }

    #[test]
    fn a_repeated_id_runs_each_one() {
        let secrets = RunSecrets::new(&[], &[]);
        let one = run_control(&options(&["tests/", "--id", "A-1"]), "macos", &secrets).unwrap();
        assert_eq!(
            (one.get("id"), one.get("ids")),
            (Some(&"A-1".to_string()), None)
        );
        let mut many = run_control(
            &options(&["tests/", "--id", "A-1", "--id", "B-2"]),
            "macos",
            &secrets,
        )
        .unwrap();
        assert_eq!(many.get("id"), None);
        assert_eq!(many["ids"], r#"["A-1","B-2"]"#);
        // With --last-failed, only the named ids that failed rerun.
        let dir = tempfile::tempdir().unwrap();
        let report = dir.path().join("report.json");
        std::fs::write(
            &report,
            serde_json::json!({"cases": [
                {"id": "A-1", "status": "failed"},
                {"id": "C-3", "status": "failed"},
                {"id": "B-2", "status": "passed"}
            ]})
            .to_string(),
        )
        .unwrap();
        let selection = Selection {
            files: vec![],
            identity: PathBuf::from("tests"),
            root: PathBuf::from("."),
            locations: None,
            shown: vec![],
        };
        selection_controls(&mut many, &selection, Some(&report)).unwrap();
        assert_eq!(many["ids"], r#"["A-1"]"#);
    }

    #[test]
    fn tag_expressions_travel_as_one_control() {
        let secrets = RunSecrets::new(&[], &[]);
        let tagged = options(&["tests/", "--tag", "routed,unit", "--tag", "!live"]);
        let control = run_control(&tagged, "macos", &secrets).unwrap();
        assert_eq!(control["tags"], r#"["routed,unit","!live"]"#);
        let plain = run_control(&options(&["tests/"]), "macos", &secrets).unwrap();
        assert!(!plain.contains_key("tags"));
        assert!(Harness::try_parse_from(["test", "tests/", "--tag", "routed,"]).is_err());
        assert!(
            Harness::try_parse_from([
                "test",
                "tests/",
                "--openapi",
                "a.yaml",
                "--openapi",
                "b.json"
            ])
            .is_ok()
        );
    }

    #[test]
    fn budget_exhaustion_names_how_far_the_run_got() {
        let case = |status| StreamedCase {
            record: json!({}),
            name: "a".into(),
            full_name: "a".into(),
            status,
            duration_ms: 0,
            covers: vec![],
            steps: vec![],
        };
        let cut = Outcome {
            app_not_live: false,
            state: TestRunState::TimedOut,
            result: None,
            console: vec![],
            artifacts: vec![],
            partial: true,
            streamed: vec![
                case(Some(TestCaseStatus::Passed)),
                case(Some(TestCaseStatus::Failed)),
                case(None),
                case(None),
            ],
            run_errors: Vec::new(),
        };
        let line = budget_exhaustion(&cut).unwrap();
        assert!(line.contains("exhausted after 2/4 tests"), "{line}");
        let watchdog = Outcome {
            streamed: vec![case(Some(TestCaseStatus::Passed)), case(None)],
            ..interrupted_outcome(
                TestRunState::TimedOut,
                format!("{HANG_WATCHDOG_STOP}: the app last answered a poll 62251 ms ago"),
                Duration::from_secs(1435),
                vec![],
                vec![],
                vec![],
            )
        };
        assert_eq!(
            budget_exhaustion(&watchdog),
            None,
            "a run no event came from is not out of budget"
        );
        let passed = Outcome {
            state: TestRunState::Passed,
            ..cut
        };
        assert_eq!(budget_exhaustion(&passed), None);
    }

    #[test]
    fn a_reconnecting_runtime_is_told_apart_from_a_lost_session() {
        let reconnecting = anyhow::Error::new(CommandError {
            code: "runtime_reconnecting".into(),
            message: "runtime disconnected during test run r1".into(),
            data: None,
        });
        assert!(is_runtime_reconnecting(&reconnecting));
        let gone = anyhow::Error::new(CommandError {
            code: "runtime_unavailable".into(),
            message: "devtool runtime is not connected".into(),
            data: None,
        });
        assert!(!is_runtime_reconnecting(&gone));
        assert!(!is_runtime_reconnecting(&anyhow!("connection refused")));

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("events.jsonl");
        let mut journal = std::fs::File::create(&path).unwrap();
        journal_client_event(&mut journal, false, "r1", "runtime_disconnected", "away").unwrap();
        let line: serde_json::Value =
            serde_json::from_str(std::fs::read_to_string(&path).unwrap().trim()).unwrap();
        assert_eq!(line["type"], "runtime_disconnected");
        assert_eq!(line["run_id"], "r1");
        assert_eq!(line["source"], "lxdev");
    }

    #[test]
    fn a_refused_start_names_the_holding_run_from_data_or_text() {
        let structured = anyhow::Error::from(CommandError {
            code: RUN_IN_PROGRESS.to_string(),
            message: "automation_run_in_progress: run abc is active".to_string(),
            data: Some(json!({"run_id": "abc", "age_ms": 125_000, "since_last_poll_ms": 60_000})),
        });
        let held = held_run(&structured).unwrap();
        assert_eq!(held.run_id, "abc");
        assert_eq!(
            held.describe(),
            "run abc (started 2m 5s ago, last polled 1m 0s ago)"
        );
        assert!(!held.owned_by_live_client());
        assert!(held.refuse_if_live().is_ok());

        let live = held_run(&anyhow::Error::from(CommandError {
            code: RUN_IN_PROGRESS.to_string(),
            message: String::new(),
            data: Some(json!({"run_id": "abc", "age_ms": 5_000, "since_last_poll_ms": 300})),
        }))
        .unwrap();
        assert!(live.owned_by_live_client());
        assert!(format!("{:#}", live.refuse_if_live().unwrap_err()).contains("Ctrl-C"));

        // Only the structured refusal names a run; its message text does not.
        assert!(held_run(&anyhow!("automation_run_in_progress: run old-1 is active")).is_none());
        assert!(held_run(&anyhow!("automation_runtime_unhealthy: restart")).is_none());
    }
}

fn parse_source_location(location: &str) -> Option<MappedPosition> {
    let mut parts = location.rsplitn(3, ':');
    let column = parts.next()?.parse().ok()?;
    let line = parts.next()?.parse().ok()?;
    let source = parts.next()?.to_owned();
    Some(MappedPosition {
        source,
        line,
        column,
    })
}

#[cfg(test)]
mod legacy_report_tests {
    use super::*;

    #[test]
    fn completed_legacy_reports_do_not_become_incomplete() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("report.json"),
            serde_json::to_vec(&json!({
                "total":1,"passed":1,"failed":0,"skipped":0,"duration_ms":4,
                "cases":[{"name":"legacy","full_name":"legacy","status":"passed","duration_ms":4}]
            }))
            .unwrap(),
        )
        .unwrap();
        let outcome = Outcome {
            app_not_live: false,
            state: TestRunState::Passed,
            result: None,
            console: vec![],
            artifacts: vec![],
            partial: false,
            streamed: vec![],
            run_errors: Vec::new(),
        };
        complete_client_reports(dir.path(), "legacy", &outcome, write_file).unwrap();
        let report: serde_json::Value =
            serde_json::from_slice(&std::fs::read(dir.path().join("report.json")).unwrap())
                .unwrap();
        assert_eq!(report["partial"], false);
        assert_eq!(report["passed"], 1);
        let junit = std::fs::read_to_string(dir.path().join("junit.xml")).unwrap();
        assert!(junit.contains("errors=\"0\""));
        assert!(!junit.contains("<error "));
    }

    /// A run whose runtime sent all three reports and whose cases passed.
    fn finished_passing_run(dir: &Path) -> Outcome {
        let report = json!({
            "schema_version": 1, "partial": false, "total": 1, "passed": 1, "failed": 0,
            "skipped": 0, "timeout": 0, "xfail": 0, "xpass": 0, "duration_ms": 4,
            "cases": [{ "id": "home", "name": "home", "full_name": "home", "status": "passed", "duration_ms": 4 }]
        });
        let mut artifacts = Vec::new();
        for (name, body) in [
            ("report.json", serde_json::to_string(&report).unwrap()),
            ("report.html", "<!doctype html><html><body class=\"report\"><h1>Framework report</h1></body></html>".to_string()),
            ("junit.xml", "<testsuites/>".to_string()),
        ] {
            std::fs::write(dir.join(name), &body).unwrap();
            artifacts.push((name.to_string(), dir.join(name), body.len()));
        }
        Outcome {
            app_not_live: false,
            state: TestRunState::Passed,
            result: Some(TestRunResult {
                duration_ms: 4,
                error: None,
                report: None,
            }),
            console: vec![],
            artifacts,
            partial: false,
            streamed: vec![],
            run_errors: Vec::new(),
        }
    }

    fn finished<'a>(dir: &'a Path, control: &'a HashMap<String, String>) -> FinishedRun<'a> {
        FinishedRun {
            output_dir: dir,
            run_id: "run-1",
            started_at: "2026-01-01T00:00:00Z",
            meta_args: HashMap::new(),
            control,
            framework: None,
            manifest: None,
        }
    }

    #[test]
    fn a_run_level_failure_after_passing_cases_is_in_every_report_and_the_exit_code() {
        for failure in [
            "--profile-save: failed to export the run's test state: run r has no retained profile",
            "--profile-save: cannot rename /tmp/state.lxstate.tmp to /tmp/state.lxstate: permission denied",
            "--record-network: cannot copy the recorded scenario a to b: no space left on device",
        ] {
            let dir = tempfile::tempdir().unwrap();
            let control = HashMap::new();
            let mut outcome = finished_passing_run(dir.path());
            outcome.run_errors.push(failure.to_string());
            write_reports(&finished(dir.path(), &control), &mut outcome, write_file).unwrap();

            let report: serde_json::Value =
                serde_json::from_slice(&std::fs::read(dir.path().join("report.json")).unwrap())
                    .unwrap();
            assert_eq!(
                report["cases"][0]["status"], "passed",
                "the case keeps its verdict"
            );
            assert_eq!(report["passed"], 1);
            assert_eq!(report["run_errors"][0]["message"], failure);
            let html = std::fs::read_to_string(dir.path().join("report.html")).unwrap();
            assert!(
                html.contains("<h1>Framework report</h1>"),
                "the framework page is kept"
            );
            let at = html.find("<body class=\"report\">").unwrap();
            assert!(html[at..].contains(&escape_markup(failure)), "{html}");
            let junit = std::fs::read_to_string(dir.path().join("junit.xml")).unwrap();
            assert!(junit.contains("errors=\"1\""), "{junit}");
            assert!(junit.contains(&format!(
                "<testcase name=\"run error\"><error message=\"{}\"/>",
                escape_markup(failure)
            )));
            assert_eq!(exit_code(&outcome, false), 1);
        }
    }

    #[test]
    fn a_passing_run_without_run_errors_keeps_the_framework_reports() {
        let dir = tempfile::tempdir().unwrap();
        let control = HashMap::new();
        let mut outcome = finished_passing_run(dir.path());
        write_reports(&finished(dir.path(), &control), &mut outcome, write_file).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.path().join("junit.xml")).unwrap(),
            "<testsuites/>"
        );
        assert_eq!(exit_code(&outcome, false), 0);
    }

    #[test]
    fn a_full_disk_still_leaves_a_minimal_report_that_says_why() {
        fn small_writes_only(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
            if bytes.len() > 900 {
                return Err(std::io::Error::from_raw_os_error(28));
            }
            std::fs::write(path, bytes)
        }
        let dir = tempfile::tempdir().unwrap();
        let control = HashMap::new();
        let streamed = (0..6)
            .map(|index| StreamedCase {
                record: json!({ "started": true }),
                name: format!("case {index}"),
                full_name: format!("case {index}"),
                status: Some(if index == 0 { TestCaseStatus::Failed } else { TestCaseStatus::Passed }),
                duration_ms: 1,
                covers: vec![],
                steps: vec![json!({ "name": "a step with a long enough name to fill the report", "status": "passed" })],
            })
            .collect();
        let mut outcome = interrupted_outcome(
            TestRunState::InternalError,
            "Cannot save artifact failure.png: failed to write it: No space left on device (os error 28)".into(),
            Duration::from_millis(50),
            vec![],
            vec![],
            streamed,
        );
        let run = finished(dir.path(), &control);
        let error = write_reports(&run, &mut outcome, small_writes_only).unwrap_err();
        outcome
            .run_errors
            .push(format!("the reports could not be written: {error:#}"));
        write_minimal_report(&run, &outcome, small_writes_only).unwrap();

        let report: serde_json::Value =
            serde_json::from_slice(&std::fs::read(dir.path().join("report.json")).unwrap())
                .unwrap();
        assert_eq!(report["partial"], true);
        assert_eq!(report["state"], "internal_error");
        assert_eq!(
            (
                report["total"].as_u64(),
                report["failed"].as_u64(),
                report["passed"].as_u64()
            ),
            (Some(6), Some(1), Some(5))
        );
        assert!(
            report["error"]["message"]
                .as_str()
                .unwrap()
                .contains("No space left on device")
        );
        let why = report["run_errors"][0]["message"].as_str().unwrap();
        assert!(
            why.starts_with("the reports could not be written: failed to write"),
            "{why}"
        );
        assert!(why.contains("os error 28"), "{why}");
    }

    #[test]
    fn the_run_header_names_the_mock_selection_specs_see() {
        let one = json!({ "apps": [{ "appid": "a", "selection": "none — live (lxdev mock none) over lingxia dev --mock all; lxdev mock reset to return" }] });
        assert_eq!(
            super::run_mock_text(&one).as_deref(),
            Some("mock: none — live (lxdev mock none) over lingxia dev --mock all")
        );
        let two = json!({ "apps": [
            { "appid": "a", "selection": "all — from mocks/config.json" },
            { "appid": "b", "selection": "none — default (no mocks/config.json)" }
        ] });
        assert_eq!(
            super::run_mock_text(&two).as_deref(),
            Some(
                "mock: a: all — from mocks/config.json · b: none — default (no mocks/config.json)"
            )
        );
        assert_eq!(super::run_mock_text(&json!({ "apps": [] })), None);
        assert_eq!(
            super::run_mock_text(&json!({ "apps": [], "baseline": "all", "live": [] })).as_deref(),
            Some("mock: all (no mocks/index.ts loaded, so the HTTP calls it covers fail)")
        );
    }
}

#[cfg(test)]
mod renderer_tests {
    use super::{renderer_summary, renderer_tag};
    use serde_json::json;

    #[test]
    fn cases_name_the_renderers_they_read() {
        assert_eq!(renderer_tag(&json!({ "renderers": ["gpu"] })), " [gpu]");
        assert_eq!(renderer_tag(&json!({})), "");
        let gpu = json!(["gpu"]);
        let both = json!(["gpu", "webview"]);
        let summary = renderer_summary(
            [
                (false, Some(&gpu)),
                (false, Some(&both)),
                (false, None),
                (true, Some(&gpu)),
            ]
            .into_iter(),
        );
        assert_eq!(
            summary.as_deref(),
            Some("renderers: gpu 2 · webview 1 · no page 1")
        );
        assert_eq!(renderer_summary([(false, None)].into_iter()), None);
    }
}
