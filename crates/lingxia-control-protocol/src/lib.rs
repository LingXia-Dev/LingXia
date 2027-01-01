use serde::{Deserialize, Serialize};

/// Values that distinguish a product command from a normal app launch.
pub mod invocation {
    /// Inserted into argv by host-owned agent tooling and consumed before clap
    /// or a provider sees it.
    pub const CLI_ARGUMENT: &str = "--cli";
}

#[cfg(feature = "dev-pairing")]
pub mod dev_pairing;
pub mod mock;
#[cfg(feature = "project")]
pub mod pages;
pub mod presentation;
pub mod scenario;
pub mod system_dialog;

/// Text helpers shared by the test runtime and `lxdev`.
pub mod text {
    /// Decode `%XX` escapes in `text`; an invalid escape is kept as written.
    /// `plus_as_space` also turns `+` into a space, as in a query string
    /// (`application/x-www-form-urlencoded`); `encodeURIComponent` output
    /// keeps `+` literal.
    pub fn percent_decode(text: &str, plus_as_space: bool) -> String {
        let bytes = text.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%'
                && i + 2 < bytes.len()
                && let Some(byte) = std::str::from_utf8(&bytes[i + 1..i + 3])
                    .ok()
                    .and_then(|hex| u8::from_str_radix(hex, 16).ok())
            {
                out.push(byte);
                i += 3;
                continue;
            }
            out.push(if plus_as_space && bytes[i] == b'+' {
                b' '
            } else {
                bytes[i]
            });
            i += 1;
        }
        String::from_utf8_lossy(&out).into_owned()
    }

    #[cfg(test)]
    mod tests {
        use super::percent_decode;

        #[test]
        fn decodes_escapes_and_plus_on_request() {
            assert_eq!(percent_decode("a%20b+c", false), "a b+c");
            assert_eq!(percent_decode("a%20b+c", true), "a b c");
            assert_eq!(percent_decode("100%", true), "100%");
            assert_eq!(percent_decode("%zz%4", false), "%zz%4");
            assert_eq!(percent_decode("%E2%9C%93", false), "\u{2713}");
        }
    }
}

/// Filesystem and endpoint names shared by the shipped-product client and
/// server. Both processes know the product's app-data directory, so discovery
/// needs no generated launcher or environment-carried endpoint.
pub mod local_control {
    use std::path::{Path, PathBuf};

    /// LingXia-owned runtime state, separate from the host-owned `app_state`.
    pub fn directory(app_data_dir: &Path) -> PathBuf {
        app_data_dir.join("lingxia").join("control")
    }

    /// Runtime-published endpoint name. This matters on Windows, where an
    /// enable generation must move to a fresh pipe while old clients unwind.
    pub fn endpoint_file(control_dir: &Path) -> PathBuf {
        control_dir.join("endpoint")
    }

    /// The endpoint both halves derive before the runtime is initialized.
    #[cfg(unix)]
    pub fn endpoint(control_dir: &Path, _epoch: u64) -> String {
        control_dir.join("control.sock").display().to_string()
    }

    /// Windows named pipes do not live on disk. Hashing the environment-specific
    /// app-data path gives dev and prod builds stable,
    /// distinct names without needing initialized app config.
    #[cfg(windows)]
    pub fn endpoint(control_dir: &Path, epoch: u64) -> String {
        let normalized = control_dir
            .to_string_lossy()
            .replace('\\', "/")
            .to_ascii_lowercase();
        let mut hash = 0xcbf29ce484222325u64;
        for byte in normalized.bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x100000001b3);
        }
        format!(r"\\.\pipe\lingxia-control-{hash:016x}-{epoch}")
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn framework_control_state_is_not_host_app_state() {
            let data = Path::new("/tmp/product");
            assert_eq!(directory(data), data.join("lingxia/control"));
            assert!(!directory(data).starts_with(data.join("app_state")));
        }
    }
}

pub mod methods {
    pub const ECHO: &str = "echo";

    pub mod session {
        /// Prepare an optional supervised session participant. The response is
        /// [`crate::dev_session::DevSessionPrepareResult`].
        pub const PREPARE: &str = "session.prepare";

        /// Request the owning `lingxia dev` process to stop this session.
        /// Handled by the dev server, not forwarded to the runtime.
        pub const SHUTDOWN: &str = "session.shutdown";

        /// Session test runner (`lxdev test`). Runtime-owned: the dev server
        /// forwards these to the host, which executes the bundled test in an
        /// isolated `lingxia-automation` runtime.
        pub mod test {
            pub const START: &str = "session.test.start";
            pub const POLL: &str = "session.test.poll";
            pub const CANCEL: &str = "session.test.cancel";
            /// Which run, if any, holds the session's automation slot.
            pub const ACTIVE: &str = "session.test.active";
            /// The limits of this host's isolated-profile runs.
            pub const CAPABILITIES: &str = "session.test.capabilities";
            /// Answered from the run's memory, never queued behind another command: a
            /// slow one would starve the run's events until the client's hang watchdog
            /// ends a run that is still going.
            pub const IMMEDIATE: &[&str] = &[POLL, CANCEL, ACTIVE];
        }

        /// The dev session's source watcher (`lingxia dev` rebuild-and-reload
        /// on save). Handled by the dev server, not forwarded to the runtime.
        ///
        /// `lxdev test` pauses it for the whole run so a save cannot rebuild
        /// or replace the app under a running spec; saves made meanwhile
        /// trigger one rebuild when the last pause ends.
        pub mod watch {
            /// Args [`crate::dev_session::WatchPauseArgs`]: take or renew the
            /// pause `lease`, optionally bound to a test run whose terminal
            /// state releases it. A lease not renewed within `ttl_ms` lapses,
            /// so a client that dies cannot hold the watcher. Returns
            /// [`crate::dev_session::WatchStatus`].
            pub const PAUSE: &str = "session.watch.pause";
            /// Args `{ lease }`: release a pause. Returns
            /// [`crate::dev_session::WatchStatus`].
            pub const RESUME: &str = "session.watch.resume";
        }

        /// A standalone lxapp's `lingxia dev listen` asks this host session to
        /// prepare, build, and watch that directory, and keep it open.
        ///
        /// Args `{ path, attachToken, release? }`; the token is
        /// the session's, from a file only its user can read. The reply is
        /// `{ appId, opened }`. The connection stays open: closing it drops
        /// that watch and leaves the lxapp running. An app id already in the
        /// host's `resources.bundles`, or one the session already develops,
        /// is refused.
        pub const LXAPP_ATTACH: &str = "session.lxapp.attach";

        /// The dev session's companion (`.lingxia/dev-companion.json`).
        /// Handled by the dev server, which forwards `scenario.*` requests
        /// to a companion that declared
        /// [`crate::dev_session::capabilities::SCENARIO_FUNCTION`] and
        /// `mock.*` requests to one that declared
        /// [`crate::dev_session::capabilities::MOCK`]. A client only reads
        /// with them; its changes are [`mock`]'s. A test run sends all.
        pub mod companion {
            /// `{ companion: bool, capabilities: [..] }`.
            pub const CAPABILITIES: &str = "session.companion.capabilities";
            /// The prefix the dev server strips before forwarding
            /// (`session.companion.scenario.use` → `scenario.use`).
            pub const PREFIX: &str = "session.companion.";
            pub const SCENARIO_USE: &str = "session.companion.scenario.use";
            pub const SCENARIO_CLEAR: &str = "session.companion.scenario.clear";
            pub const SCENARIO_STATUS: &str = "session.companion.scenario.status";
            pub const SCENARIO_CALLS: &str = "session.companion.scenario.calls";
            pub const MOCK_SET: &str = "session.companion.mock.set";
            pub const MOCK_STATUS: &str = "session.companion.mock.status";
            pub const MOCK_RESET: &str = "session.companion.mock.reset";
            /// Error code when no companion handles `function` rules.
            pub const UNSUPPORTED: &str = "companion_unsupported";
            /// The transport refused the request before dispatch; prior rules are unchanged.
            pub const NOT_SENT: &str = "companion_not_sent";
            /// The companion did not answer in time; it may still apply the request.
            pub const TIMEOUT: &str = "request_timeout";
            /// The companion's answer does not say what applied.
            pub const INVALID_ANSWER: &str = "companion_invalid_answer";
        }

        /// Who answers the app's calls, HTTP, native and Function alike: what
        /// `lxdev mock` and the Runner's Inspector send. The dev server
        /// answers these itself, over [`network`] and [`companion`].
        ///
        /// A change runs alone: another one meanwhile gets [`BUSY`], and one
        /// during a test run [`TEST_RUN_ACTIVE`]. A change that applied to one
        /// side only fails with a `partial_*` code whose `data` names each
        /// side's state. `restart: true` then restarts the lxapp and adds
        /// `restarted`.
        pub mod mock {
            pub const PREFIX: &str = "session.mock.";
            /// `session.network.status` with the companion's hits on its
            /// rules, plus `functions`: null without a companion, `{
            /// unavailable }` when it does not tell, else its `mock.status`;
            /// `changing` while a change runs, when it may show half of one;
            /// `testRun` from a run's start until its teardown is through;
            /// `loadErrors`, `[{ appid, error }]` for each `mocks/` that did
            /// not load as it was saved last; and
            /// `functionRulesLeft` (`true`, or `"unknown"`) when the companion
            /// still answers from a scenario the host no longer has.
            pub const STATUS: &str = "session.mock.status";
            /// The session's scenario files, and the directories they are
            /// in: `{ roots, scenarios: [{ name, title?, description?, use:
            /// [name], variants, rules, path } | { name, path, error }] }`.
            pub const SCENARIOS: &str = "session.mock.scenarios";
            /// Args: `{ mode: "all" | "none", targets?: [target], restart? }`.
            /// Returns `{ scope, http?, functions?, status?, statusError? }`:
            /// each half it switched, and the host's selection after it.
            pub const SELECT: &str = "session.mock.select";
            /// Install a scenario: `{ name, appid?, restart? }` for one of the
            /// session's files, or `{ scenario, source, variant?, appid?,
            /// restart? }` for a file the client read. Returns `{ scope,
            /// status }`.
            pub const USE: &str = "session.mock.use";
            /// Drop the scenario. Args: `{ restart? }`. Returns `{ scope,
            /// cleared, http, function }`.
            pub const CLEAR: &str = "session.mock.clear";
            /// The startup selection, no scenario, fresh handler state. Args:
            /// `{ restart? }`. Returns `{ scope, phases, status?, statusError? }`.
            pub const RESET: &str = "session.mock.reset";
            pub const RELOAD: &str = "session.mock.reload";
            pub const OPEN_ENTRY: &str = "session.mock.openEntry";
            /// Error code: another change is in progress. Nothing changed.
            pub const BUSY: &str = "mock_busy";
            /// Error code: a test run is active. Nothing changed.
            pub const TEST_RUN_ACTIVE: &str = "test_run_active";
            /// How long a test start waits for a change in progress.
            pub const TEST_START_WAIT_MS: u64 = 60_000;
            /// How long a client waits for a change: the companion may rebuild
            /// and the lxapp restart.
            pub const CHANGE_TIMEOUT_MS: u64 = 300_000;
        }

        /// Mocks, network scenarios and recordings for a running lxapp's
        /// Logic `fetch` and `Rong.SSE` outside test runs: the HTTP half of
        /// `lxdev mock`, and `lxdev network`.
        /// Runtime-owned and present only in hosts built with the test
        /// runtime; a release build answers "unknown method".
        pub mod network {
            /// Install a scenario file's HTTP rules until cleared or the
            /// session ends. Args: `{ scenario, variant?, source?, appid?,
            /// dryRun? }` — the whole file; `function` rules are counted, not
            /// installed. `dryRun` only validates. Returns the status.
            pub const SCENARIO_USE: &str = "session.network.scenario.use";
            /// Remove the dev scenario. Returns `{ cleared }`.
            pub const SCENARIO_CLEAR: &str = "session.network.scenario.clear";
            /// Refuse new Logic network calls until scenario use/clear commits.
            pub const SCENARIO_PAUSE: &str = "session.network.scenario.pause";
            /// Abandon the paused transition `{ generation }`, keeping the
            /// active scenario, and admit Logic network calls again.
            pub const SCENARIO_RESUME: &str = "session.network.scenario.resume";
            /// The dev scenario and recording, if any, and the scenario
            /// cleared last (`lastCleared: { reason, clearedAt, … }`).
            pub const STATUS: &str = "session.network.status";
            /// Start recording real Logic `fetch` traffic. Args:
            /// `{ appid?, match? }`.
            pub const RECORD_START: &str = "session.network.record.start";
            /// Stop the capture. Returns `{ dropped, requests }`.
            pub const RECORD_STOP: &str = "session.network.record.stop";
            /// Start or renew the live network feed (`lxdev network
            /// devtools`). Args: `{ backlog? }`, queue the newest finished
            /// requests first. Returns `{ leaseMs }`; the feed ends a lease
            /// after the last renewal or on [`UNWATCH`]. Its events stream
            /// as `network` session events, not in the reply.
            pub const WATCH: &str = "session.network.watch";
            /// A finished request the live feed showed, bodies included.
            /// Args: `{ id }`.
            pub const BODY: &str = "session.network.body";
            /// End the live network feed. Returns `{ stopped }`.
            pub const UNWATCH: &str = "session.network.unwatch";
            /// Answered from memory without touching the app: neither the dev
            /// server nor the host queues them behind another command, so a
            /// long `eval` never ends the live feed's lease or stalls a body or a
            /// status.
            pub const IMMEDIATE: &[&str] = &[WATCH, UNWATCH, BODY, STATUS, MOCK_STATUS];
            /// Load an lxapp's mock handlers and its `mocks/config.json`
            /// selection. Args: `{ appid, source, lines, grants?, keys,
            /// config?: { mock, overrides }, baseline?: "all" | "none" }` —
            /// `source` is the bundled `mocks/index.ts`, a script whose value
            /// is its default export, `lines` where its lines come from;
            /// `grants` a plugin playground's bundled `mocks/grants.ts`;
            /// `keys` its handler keys in order; no `config` means the file
            /// is absent. Starts handler state over. Returns
            /// `{ handlers, generation }`; an invalid load keeps the
            /// previous one and errors.
            pub const MOCK_LOAD: &str = "session.network.mock.load";
            /// All initial mock loads finished, including a session with no mocks.
            /// Returns `{ ready, restarting, reloadOwed }`: whether Logic that
            /// started without them starts again now, or waits for a test run.
            pub const MOCK_READY: &str = "session.network.mock.ready";
            /// Drop an lxapp's mock handlers and config: its `mocks/` is
            /// gone. Args: `{ appid }`. Returns `{ unloaded }` (false when
            /// none were loaded).
            pub const MOCK_UNLOAD: &str = "session.network.mock.unload";
            /// Select mocks or real for the dev session. Args: `{ owner?:
            /// "dev", mode: "all" | "none", targets?: [http target],
            /// dryRun?: bool }`; without targets it replaces the owner's
            /// entries. Returns `{ mode, entries }`; `dryRun` only checks
            /// the targets and returns `{ valid }`.
            pub const MOCK_SET: &str = "session.network.mock.set";
            /// Start handler state over for every app. Args: `{ owner? }`
            /// also drops that owner's selection. Returns `{ generation }`.
            pub const MOCK_RESET: &str = "session.network.mock.reset";
            /// The selection, handlers and their hits, unhandled calls and
            /// handler errors per app.
            pub const MOCK_STATUS: &str = "session.network.mock.status";
        }

        /// Isolated data profiles of `session.test` runs (`lxdev test
        /// --profile`). Snapshots travel only over these methods, never the
        /// run's artifact channel.
        pub mod profile {
            /// Stage a snapshot in chunks; the final chunk returns its state id.
            pub const UPLOAD: &str = "session.profile.upload";
            /// Read the profile a finished run retained, in chunks.
            pub const EXPORT: &str = "session.profile.export";
            /// Delete a retained profile or a staged snapshot now.
            pub const DISCARD: &str = "session.profile.discard";
        }

        /// Dev-only system dialog answer booking and native request recording
        /// (`t.app.system.answer` / `requests` / `clear`). Release builds do not
        /// register these handlers.
        pub mod system {
            /// Book an answer for the next system dialog of `kind` (one of
            /// [`crate::system_dialog::KINDS`]). Args: `{ kind, answer }`. The
            /// dev session refuses it from a client while a run holds the
            /// dialog operator.
            pub const ANSWER: &str = "session.system.answer";
            /// Read (and optionally clear) normalized native requests recorded at
            /// the platform edge. Args: `{ kind?, clear? }`.
            pub const REQUESTS: &str = "session.system.requests";
            /// Clear all booked system dialog answers and recorded requests.
            pub const CLEAR: &str = "session.system.clear";
        }

        /// Hold the device in a pose, or shake it, in place of its own sensors. Release builds
        /// do not register these handlers.
        pub mod sensors {
            /// Args: `{ pitchDeg?, rollDeg?, headingDeg? }`, each 0 when left out.
            pub const POSE: &str = "session.sensors.pose";
            /// One shake in the pose at hand.
            pub const SHAKE: &str = "session.sensors.shake";
            /// Back to the device's own sensors; the Runner lies flat again.
            pub const RESET: &str = "session.sensors.reset";
        }

        /// The dialog operator: the dev session's hand on the phone's OS
        /// dialogs. Answered by the dev server itself and never relayed to
        /// the runtime; [`PEERS`](operator::PEERS) decides which peer may send
        /// each method. Results are [`crate::system_dialog`] types.
        pub mod operator {
            pub const PREFIX: &str = "session.operator.";
            /// `{}` → `OperatorDoctor`; never starts or prompts anything.
            pub const DOCTOR: &str = "session.operator.doctor";
            /// `{ runId, timeoutMs? }` → `OperatorDoctor`: start the backend
            /// and hold it for the run until the run ends.
            pub const ENSURE: &str = "session.operator.ensure";
            /// `{ runId, attempt, runtimeEpoch }` → `{ token }`.
            pub const CLAIM: &str = "session.operator.claim";
            /// `{ token }` → `{ canceled, dismissed }`.
            pub const RELEASE: &str = "session.operator.release";
            /// `{ token, appid, kind, answer, request }` → `{ armed, requestId }`.
            pub const PRESENT: &str = "session.operator.present";
            /// `{ token, requestId, reason }` → `{ state }`.
            pub const CANCEL: &str = "session.operator.cancel";
            /// `{ token, requestId, outcome }` → `{ drive }`.
            pub const COMPLETE: &str = "session.operator.complete";
            /// `{ token }` → `{ drives, dismissed, failures }`.
            pub const SETTLE: &str = "session.operator.settle";
            /// `{}` → `{ dismissed }`: Back until the app's dialog is gone.
            pub const DISMISS: &str = "session.operator.dismiss";
            /// `{}` → `{ dialog, nodes }` of the app's dialog on screen.
            pub const SNAPSHOT: &str = "session.operator.snapshot";
            /// `{ ref }` → `{ dialog | null }`; `ref` from the latest snapshot.
            pub const CLICK: &str = "session.operator.click";
            /// `{ ref, text }` → `{ text }`, the field's text read back.
            pub const FILL: &str = "session.operator.fill";
            /// `{ token, name, text }` → `{ id, name }`.
            pub const DOCUMENT_CREATE: &str = "session.operator.document.create";
            /// `{ token, id, text }` → `{}`.
            pub const DOCUMENT_WRITE: &str = "session.operator.document.write";
            /// `{ token, id }` → `{}`.
            pub const DOCUMENT_REMOVE: &str = "session.operator.document.remove";

            /// Who sent a request over the dev websocket.
            #[derive(Debug, Clone, Copy, PartialEq, Eq)]
            pub enum Peer {
                /// `lxdev` and other controllers.
                Client,
                /// The app's runtime connection.
                Runtime,
            }

            const BOTH: &[Peer] = &[Peer::Client, Peer::Runtime];
            const CLIENT: &[Peer] = &[Peer::Client];
            const RUNTIME: &[Peer] = &[Peer::Runtime];

            /// Every operator method and the peers that may send it.
            pub const PEERS: &[(&str, &[Peer])] = &[
                (DOCTOR, BOTH),
                (ENSURE, RUNTIME),
                (CLAIM, RUNTIME),
                (RELEASE, RUNTIME),
                (PRESENT, RUNTIME),
                (CANCEL, RUNTIME),
                (COMPLETE, RUNTIME),
                (SETTLE, RUNTIME),
                (DISMISS, CLIENT),
                (SNAPSHOT, CLIENT),
                (CLICK, CLIENT),
                (FILL, CLIENT),
                (DOCUMENT_CREATE, RUNTIME),
                (DOCUMENT_WRITE, RUNTIME),
                (DOCUMENT_REMOVE, RUNTIME),
            ];

            /// Whether `peer` may send `method`; an unlisted method is refused.
            pub fn allows(method: &str, peer: Peer) -> bool {
                PEERS
                    .iter()
                    .any(|(name, peers)| *name == method && peers.contains(&peer))
            }

            /// Wire error codes. Each message leads with its slug (`(slug): …`).
            pub mod code {
                pub const UNAVAILABLE: &str = "system_operator_unavailable";
                pub const START_FAILED: &str = "system_operator_start_failed";
                pub const BUSY: &str = "system_operator_busy";
                pub const RESERVED: &str = "system_operator_reserved";
                pub const MISMATCH: &str = "system_operator_mismatch";
                pub const RUN_UNKNOWN: &str = "system_run_unknown";
                pub const TOKEN_SUPERSEDED: &str = "system_token_superseded";
                pub const TOKEN_STALE: &str = "system_token_stale";
                pub const DIALOG_NOT_OWNED: &str = "system_dialog_not_owned";
                pub const DIALOG_PRESENT: &str = "system_dialog_present";
                pub const CLEANUP_FAILED: &str = "system_cleanup_failed";

                /// The exit-code slug a wire code is reported under.
                pub fn slug(code: &str) -> &str {
                    match code {
                        UNAVAILABLE | BUSY => "unavailable",
                        START_FAILED | MISMATCH | RUN_UNKNOWN | DIALOG_PRESENT | CLEANUP_FAILED => {
                            "failed"
                        }
                        RESERVED | DIALOG_NOT_OWNED => "permission",
                        TOKEN_SUPERSEDED | TOKEN_STALE => "stale",
                        other => other,
                    }
                }
            }
        }
    }

    pub mod browser {
        pub const OPEN: &str = "browser.open";
        pub const TABS: &str = "browser.tabs";
        pub const CURRENT: &str = "browser.current";
        pub const ACTIVATE: &str = "browser.activate";
        pub const CLOSE: &str = "browser.close";
        pub const RELOAD: &str = "browser.reload";
        pub const BACK: &str = "browser.back";
        pub const FORWARD: &str = "browser.forward";
        pub const UA_SHOW: &str = "browser.ua.show";
        pub const UA_SET: &str = "browser.ua.set";
        pub const UA_RESET: &str = "browser.ua.reset";
        pub const EVAL: &str = "browser.eval";
        pub const QUERY: &str = "browser.query";
        pub const WAIT: &str = "browser.wait";
        pub const WAIT_URL: &str = "browser.wait_url";
        pub const WAIT_NAVIGATION: &str = "browser.wait_navigation";
        pub const CLICK: &str = "browser.click";
        pub const TYPE: &str = "browser.type";
        pub const FILL: &str = "browser.fill";
        pub const PRESS: &str = "browser.press";
        pub const SCROLL: &str = "browser.scroll";
        pub const SCROLL_TO: &str = "browser.scroll_to";
        pub const HOVER: &str = "browser.hover";
        pub const DRAG: &str = "browser.drag";
        pub const SELECT_OPTION: &str = "browser.select_option";
        pub const CHECK: &str = "browser.check";
        pub const UNCHECK: &str = "browser.uncheck";
        pub const SET_INPUT_FILES: &str = "browser.set_input_files";
        pub const SNAPSHOT: &str = "browser.snapshot";
        pub const TEXT: &str = "browser.text";
        pub const CONSOLE_LIST: &str = "browser.console.list";
        pub const CONSOLE_CLEAR: &str = "browser.console.clear";
        pub const COOKIES_LIST: &str = "browser.cookies.list";
        pub const COOKIES_SET: &str = "browser.cookies.set";
        pub const COOKIES_DELETE: &str = "browser.cookies.delete";
        pub const COOKIES_CLEAR: &str = "browser.cookies.clear";
        pub const SCREENSHOT: &str = "browser.screenshot";
        // Network capture (Windows/WebView2 CDP only).
        pub const NETWORK_ENABLE: &str = "browser.network.enable";
        pub const NETWORK_DISABLE: &str = "browser.network.disable";
        pub const NETWORK_LIST: &str = "browser.network.list";
        pub const NETWORK_CLEAR: &str = "browser.network.clear";
    }

    pub mod lxapp {
        pub const LIST: &str = "lxapp.list";
        pub const CURRENT: &str = "lxapp.current";
        /// Report page screenshot/input support and the runtime tier.
        pub const DOCTOR: &str = "lxapp.doctor";
        pub const INFO: &str = "lxapp.info";
        pub const PAGES: &str = "lxapp.pages";
        pub const EVAL: &str = "lxapp.eval";
        pub const OPEN: &str = "lxapp.open";
        pub const CLOSE: &str = "lxapp.close";
        pub const RESTART: &str = "lxapp.restart";
        /// Collapse or restore a shell aside slot (`{ appid?, slot?, collapsed }`).
        pub const ASIDE: &str = "lxapp.aside";
        /// Dev sessions: swap GPU pages' modules in place, keeping their state
        /// (`{ appid, paths }`; answers `results`, one per path).
        pub const HOT_SWAP: &str = "lxapp.page.hot_swap";
        /// Load the given WebView pages' HTML again after a View-only rebuild.
        pub const RELOAD_VIEW: &str = "lxapp.page.reload_view";
        /// Dev sessions: a saved theme replaces an lxapp's (or, without `appid`, the host's) in
        /// its open pages and chrome, without a rebuild; `pack: null` once its file is gone.
        pub const THEME: &str = "lxapp.page.theme";
        /// Dev sessions: the project type-check's report, shown over the lxapp's open pages
        /// (`report: null` clears it).
        pub const PROBLEMS: &str = "lxapp.page.problems";
        pub const UNINSTALL: &str = "lxapp.uninstall";
        /// Rebuild the lxapp front-end bundle. Handled by the `lingxia dev`
        /// orchestrator (which owns the project + build pipeline), not the
        /// runtime — so it works even with no app attached.
        pub const BUILD: &str = "lxapp.build";
    }

    pub mod lxapp_nav {
        pub const TO: &str = "lxapp.nav.to";
        pub const REDIRECT: &str = "lxapp.nav.redirect";
        pub const SWITCH_TAB: &str = "lxapp.nav.switch_tab";
        pub const RELAUNCH: &str = "lxapp.nav.relaunch";
        pub const BACK: &str = "lxapp.nav.back";
    }

    pub mod app {
        /// Report host-window automation capabilities and coordinate units.
        pub const DOCTOR: &str = "app.doctor";

        /// Capture a PNG of the host app's window. Accepts an optional
        /// `window_id` (returned by [`WINDOWS`]) so multi-window desktop
        /// apps can pick a specific surface; mobile platforms ignore it
        /// since they have a single foreground window. Returns the unified
        /// screenshot envelope `{target, kind, coordinate_space, format,
        /// width, height, size_bytes, image:{mime, encoding, data}}`.
        pub const SCREENSHOT: &str = "app.screenshot";

        /// Enumerate the host app's top-level windows. Returns a JSON
        /// array of `{id, title, focused, main, visible, width, height}`.
        pub const WINDOWS: &str = "app.windows";

        /// Dispatch mouse input to a host app window. Accepts
        /// `{window_id?, action}` where action is a tagged object such as
        /// `{kind:"click", x, y, button?}`.
        pub const MOUSE: &str = "app.mouse";

        /// Dispatch keyboard input to a host app window's focused control.
        /// Accepts `{window_id?, action}` where action is a tagged object
        /// such as `{kind:"type", text}` or `{kind:"press", key, modifiers?}`.
        pub const KEYBOARD: &str = "app.keyboard";

        /// Inject a real pointer gesture. Args: `{op?, appid?, page?,
        /// window?, shape?, end?, input?, finger?, edge?, selector?, index?,
        /// scroll?, at?}`; `op` is `perform` (default), `tap` (resolve node
        /// bounds or page CSS point and inject a real down/up tap), `indicator`
        /// (the page's pull-to-refresh state), `chrome` or `edge_back`. Page
        /// points are page CSS pixels.
        pub const GESTURE: &str = "app.gesture";

        /// Read the window feedback layer's state (`toast`, `dialog`,
        /// `blocksInput`, `focused`). Args: `{ appid? }`.
        pub const FEEDBACK_STATE: &str = "app.feedback.state";

        /// Inject an App Link. Args: `{url}`.
        pub const APPLINK: &str = "app.applink";

        /// Bring a host app window to the front and make it key. Args:
        /// `{window_id?}`; returns the window. The app raises its own
        /// window, so no Accessibility permission is involved.
        pub const FOCUS: &str = "app.focus";
    }

    pub mod runner {
        /// List the device presets the runner can simulate.
        pub const PRESETS: &str = "runner.presets";
        /// Report the simulated environment (device, orientation, appearance,
        /// effective display language).
        pub const GET: &str = "runner.get";
        /// Update the simulated environment; only provided fields change.
        /// Args: `{id?, landscape?, appearance?, language?}`; `language` is a
        /// BCP-47 tag or `auto` and lasts for this dev session.
        pub const SET: &str = "runner.set";
    }

    pub mod lxapp_page {
        pub const CURRENT: &str = "lxapp.page.current";
        pub const LIST: &str = "lxapp.page.list";
        pub const INFO: &str = "lxapp.page.info";
        pub const WAIT: &str = "lxapp.page.wait";
        pub const EVAL: &str = "lxapp.page.eval";
        pub const QUERY: &str = "lxapp.page.query";
        pub const CLICK: &str = "lxapp.page.click";
        /// Hold the element hovered as a resting pointer would. Args: a target.
        pub const HOVER: &str = "lxapp.page.hover";
        /// Press the element and move it onto `to` (a target) or `by` `[dx, dy]`, then release,
        /// through real pointer input.
        pub const DRAG: &str = "lxapp.page.drag";
        /// Set a checkbox, switch or radio to `checked`, clicking only when it differs.
        pub const CHECK: &str = "lxapp.page.check";
        pub const TYPE: &str = "lxapp.page.type";
        pub const FILL: &str = "lxapp.page.fill";
        pub const SELECT_OPTION: &str = "lxapp.page.select_option";
        pub const PRESS: &str = "lxapp.page.press";
        pub const SCROLL: &str = "lxapp.page.scroll";
        pub const SCROLL_TO: &str = "lxapp.page.scroll_to";
        pub const BACK: &str = "lxapp.page.back";
        pub const SCREENSHOT: &str = "lxapp.page.screenshot";
        /// The page outline in the `browser.snapshot` grammar, with refs; args as there plus
        /// `page`, `feedback`, `role`, `name`.
        pub const SNAPSHOT: &str = "lxapp.page.snapshot";
        pub const FRAME: &str = "lxapp.page.frame";
        pub const HUD: &str = "lxapp.page.hud";
        pub const LOSE_DEVICE: &str = "lxapp.page.lose_device";
    }

    /// Automating the machine rather than the app, unlocked by
    /// `capabilities.computerUse`.
    ///
    /// A host runs these itself rather than the client running them in its own
    /// process, even though the work is local either way. macOS attributes
    /// Accessibility and Screen Recording to the responsible process, so a
    /// client invoked from a terminal would borrow that terminal's grants —
    /// different answers from different terminals, and a product name the user
    /// never sees in System Settings. Routed here, the grant belongs to the
    /// product, which is the only thing a user can meaningfully allow or revoke.
    pub mod desktop {
        pub const DOCTOR: &str = "desktop.doctor";
        pub const PERMISSIONS: &str = "desktop.permissions";
        pub const REQUEST_PERMISSIONS: &str = "desktop.permissions.request";
        pub const DISPLAYS: &str = "desktop.displays";
        pub const WINDOWS: &str = "desktop.windows";
        pub const SCREENSHOT: &str = "desktop.screenshot";
        pub const PIXEL: &str = "desktop.pixel";
        pub const WAIT_WINDOW: &str = "desktop.wait.window";
        pub const WAIT_PIXEL: &str = "desktop.wait.pixel";

        pub mod window {
            pub const STATUS: &str = "desktop.window.status";
            pub const FOCUS: &str = "desktop.window.focus";
            pub const ACTIVATE: &str = "desktop.window.activate";
            pub const RAISE: &str = "desktop.window.raise";
            pub const MOVE: &str = "desktop.window.move";
            pub const MOVE_DISPLAY: &str = "desktop.window.move_display";
            pub const RESIZE: &str = "desktop.window.resize";
            pub const MINIMIZE: &str = "desktop.window.minimize";
            pub const RESTORE: &str = "desktop.window.restore";
            pub const MAXIMIZE: &str = "desktop.window.maximize";
            pub const CLOSE: &str = "desktop.window.close";
            pub const SET_ALWAYS_ON_TOP: &str = "desktop.window.always_on_top";
        }

        pub mod pointer {
            pub const MOVE: &str = "desktop.pointer.move";
            pub const DOWN: &str = "desktop.pointer.down";
            pub const UP: &str = "desktop.pointer.up";
            pub const CLICK: &str = "desktop.pointer.click";
            pub const SCROLL: &str = "desktop.pointer.scroll";
            pub const DRAG: &str = "desktop.pointer.drag";
        }

        pub mod key {
            pub const TYPE: &str = "desktop.key.type";
            pub const DOWN: &str = "desktop.key.down";
            pub const UP: &str = "desktop.key.up";
            pub const PRESS: &str = "desktop.key.press";
        }

        pub mod ax {
            pub const TREE: &str = "desktop.ax.tree";
            pub const HIT_TEST: &str = "desktop.ax.hit_test";
            pub const QUERY: &str = "desktop.ax.query";
            pub const INVOKE: &str = "desktop.ax.invoke";
            pub const FOCUS: &str = "desktop.ax.focus";
            pub const SET_VALUE: &str = "desktop.ax.set_value";
            pub const SELECT: &str = "desktop.ax.select";
            pub const EXPAND: &str = "desktop.ax.expand";
            pub const COLLAPSE: &str = "desktop.ax.collapse";
            pub const SCROLL_INTO_VIEW: &str = "desktop.ax.scroll_into_view";
            pub const WAIT: &str = "desktop.ax.wait";
        }

        pub mod clipboard {
            pub const GET: &str = "desktop.clipboard.get";
            pub const SET: &str = "desktop.clipboard.set";
            pub const CLEAR: &str = "desktop.clipboard.clear";
            pub const PASTE: &str = "desktop.clipboard.paste";
        }

        pub mod app {
            pub const LAUNCH: &str = "desktop.app.launch";
            pub const QUIT: &str = "desktop.app.quit";
        }

        pub mod process {
            pub const LIST: &str = "desktop.process.list";
            pub const KILL: &str = "desktop.process.kill";
        }

        /// Every method in this namespace. A host matches on these one by one,
        /// so two constants sharing a string would quietly route two commands
        /// to whichever arm came first.
        pub const ALL: &[&str] = &[
            DOCTOR,
            PERMISSIONS,
            REQUEST_PERMISSIONS,
            DISPLAYS,
            WINDOWS,
            SCREENSHOT,
            PIXEL,
            WAIT_WINDOW,
            WAIT_PIXEL,
            window::STATUS,
            window::FOCUS,
            window::ACTIVATE,
            window::RAISE,
            window::MOVE,
            window::MOVE_DISPLAY,
            window::RESIZE,
            window::MINIMIZE,
            window::RESTORE,
            window::MAXIMIZE,
            window::CLOSE,
            window::SET_ALWAYS_ON_TOP,
            pointer::MOVE,
            pointer::DOWN,
            pointer::UP,
            pointer::CLICK,
            pointer::SCROLL,
            pointer::DRAG,
            key::TYPE,
            key::DOWN,
            key::UP,
            key::PRESS,
            ax::TREE,
            ax::HIT_TEST,
            ax::QUERY,
            ax::INVOKE,
            ax::FOCUS,
            ax::SET_VALUE,
            ax::SELECT,
            ax::EXPAND,
            ax::COLLAPSE,
            ax::SCROLL_INTO_VIEW,
            ax::WAIT,
            clipboard::GET,
            clipboard::SET,
            clipboard::CLEAR,
            clipboard::PASTE,
            app::LAUNCH,
            app::QUIT,
            process::LIST,
            process::KILL,
        ];
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControlRequest {
    pub id: String,
    pub method: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControlResponse {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<ControlError>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControlError {
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
}

impl ControlResponse {
    pub fn success(id: impl Into<String>, result: Option<serde_json::Value>) -> Self {
        Self {
            id: id.into(),
            result,
            error: None,
        }
    }

    pub fn error(
        id: impl Into<String>,
        code: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            result: None,
            error: Some(ControlError {
                code: code.into(),
                message: message.into(),
                data: None,
            }),
        }
    }
}

/// The newline-delimited product-control wire. Dev sessions reuse the same
/// request and response payloads inside their larger websocket envelope.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ControlMessage {
    Request(ControlRequest),
    Response(ControlResponse),
}

pub mod dev_session {
    #[cfg(feature = "broker")]
    pub mod broker;
    #[cfg(feature = "dev-socket")]
    mod socket;
    #[cfg(feature = "dev-socket")]
    pub use socket::DevSocket;
    pub mod compat;
    pub mod log_files;
    #[cfg(feature = "broker")]
    pub mod select;
    pub mod session_test;

    use super::{ControlRequest, ControlResponse};
    use serde::{Deserialize, Serialize};
    use std::collections::BTreeMap;

    /// Newest dev-session protocol this build speaks. A peer may still speak
    /// an older one, down to [`compat::MIN_DEV_SESSION_PROTOCOL_VERSION`].
    pub const DEV_SESSION_PROTOCOL_VERSION: u32 = 3;
    /// The `hello` version a companion speaks. Separate from
    /// [`DEV_SESSION_PROTOCOL_VERSION`], which runtimes and clients speak:
    /// version 3 requires [`DevSessionPrepareParams::env`], so a companion
    /// that predates it fails the hello instead of serving a local backend
    /// to a session in another env.
    pub const DEV_COMPANION_PROTOCOL_VERSION: u32 = 3;
    /// A test poll can carry 24 MiB of base64 artifacts plus an 8 MiB result.
    pub const DEV_SESSION_MAX_MESSAGE_BYTES: usize = 40 * 1024 * 1024;

    pub mod capabilities {
        pub const REQUESTS: &str = "requests";
        pub const LOG_EVENTS: &str = "events.log";
        /// A companion that answers scenario `function` rules: it handles
        /// [`crate::scenario::companion`] requests.
        pub const SCENARIO_FUNCTION: &str = "scenario.function";
        /// A companion that selects mock or real Function handlers: it
        /// handles [`crate::mock::companion`] requests and reads
        /// [`super::DevSessionPrepareParams::mock`].
        pub const MOCK: &str = "mock";
        /// A runtime that books shown system dialog answers and so may send
        /// the runtime-peer `session.operator.*` methods.
        pub const SYSTEM_DIALOGS_SHOWN: &str = "systemDialogs.shown";
    }

    /// A session counted ready after its grace without its home on screen.
    pub const UNPRESENTED_NOTE: &str = "home has not presented after 60 s; the app may be stuck on its launch screen (screen locked, render error)";

    pub mod event_kinds {
        pub const LOG: &str = "log";
        /// One live network feed event (`session.network.watch`).
        pub const NETWORK: &str = "network";
        /// The app went to the background or came back (`{"foreground": bool}`).
        pub const APP_STATE: &str = "app_state";
        /// The home lxapp's first render is on screen; sent once per connection.
        pub const PRESENTED: &str = "presented";
    }

    /// Extract the session auth token from a dev websocket URL's `?token=` query.
    pub fn token_from_ws_url(ws_url: &str) -> Option<String> {
        let (_, query) = ws_url.split_once('?')?;
        query.split('&').find_map(|pair| {
            let (key, value) = pair.split_once('=')?;
            (key == "token" && !value.is_empty()).then(|| value.to_string())
        })
    }

    /// Where the dev server at `dev_ws_url` serves bundles over HTTP, under the same token.
    pub fn bundle_base_url(dev_ws_url: &str) -> Option<String> {
        let rest = dev_ws_url
            .strip_prefix("ws://")
            .or_else(|| dev_ws_url.strip_prefix("wss://"))?;
        let scheme = if dev_ws_url.starts_with("wss://") {
            "https"
        } else {
            "http"
        };
        let (authority_and_path, query) = rest
            .split_once('?')
            .map(|(base, query)| (base, Some(query)))
            .unwrap_or((rest, None));
        let authority = authority_and_path
            .split('/')
            .next()
            .filter(|authority| !authority.is_empty())?;
        let mut url = format!("{scheme}://{authority}/__lingxia/dev");
        if let Some(query) = query.filter(|query| !query.is_empty()) {
            url.push('?');
            url.push_str(query);
        }
        Some(url)
    }

    /// Append a `?token=` query to a dev websocket URL.
    pub fn ws_url_with_token(ws_url: &str, token: &str) -> String {
        if ws_url.contains('?') {
            return format!("{ws_url}&token={token}");
        }
        let has_path = ws_url
            .split_once("://")
            .is_some_and(|(_, rest)| rest.contains('/'));
        let separator = if has_path { "?" } else { "/?" };
        format!("{ws_url}{separator}token={token}")
    }

    /// Deterministic USB reverse port (`39000..=39999`) derived from an app key
    /// (`applicationId` or project root) and platform name. Shared by CLI and
    /// Android/HarmonyOS dev hosts so USB reverse needs no baked port in `app.json`.
    pub fn dev_port(app_key: &str, platform: &str) -> u16 {
        const FNV_OFFSET: u32 = 0x811c_9dc5;
        const FNV_PRIME: u32 = 0x0100_0193;
        let mut hash = FNV_OFFSET;
        for byte in app_key
            .as_bytes()
            .iter()
            .chain(std::iter::once(&b':'))
            .chain(platform.as_bytes())
        {
            hash ^= u32::from(*byte);
            hash = hash.wrapping_mul(FNV_PRIME);
        }
        39_000 + (hash % 1000) as u16
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum DevSessionRole {
        Runtime,
        Controller,
        Companion,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum DevSessionLogLevel {
        Verbose,
        Debug,
        Info,
        Warn,
        Error,
    }

    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct DevSessionLog {
        pub level: DevSessionLogLevel,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub appid: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub path: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub target: Option<String>,
        pub message: String,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        pub attributes: BTreeMap<String, serde_json::Value>,
    }

    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct DevSessionEvent {
        pub timestamp_ms: u64,
        /// Open producer-defined identifier used for filtering and routing.
        pub origin: String,
        pub kind: String,
        #[serde(default)]
        pub data: serde_json::Value,
    }

    impl DevSessionEvent {
        pub fn log(
            timestamp_ms: u64,
            origin: impl Into<String>,
            log: DevSessionLog,
        ) -> Result<Self, serde_json::Error> {
            Ok(Self {
                timestamp_ms,
                origin: origin.into(),
                kind: event_kinds::LOG.to_string(),
                data: serde_json::to_value(log)?,
            })
        }

        /// A live network feed event; `data` is the event.
        pub fn network(timestamp_ms: u64, data: serde_json::Value) -> Self {
            Self {
                timestamp_ms,
                origin: event_kinds::NETWORK.to_string(),
                kind: event_kinds::NETWORK.to_string(),
                data,
            }
        }

        /// The app's foreground state, from a host whose OS freezes it in the background.
        pub fn app_state(timestamp_ms: u64, foreground: bool) -> Self {
            Self {
                timestamp_ms,
                origin: event_kinds::APP_STATE.to_string(),
                kind: event_kinds::APP_STATE.to_string(),
                data: serde_json::json!({ "foreground": foreground }),
            }
        }

        /// The home lxapp's first render reached the screen.
        pub fn presented(timestamp_ms: u64) -> Self {
            Self {
                timestamp_ms,
                origin: event_kinds::PRESENTED.to_string(),
                kind: event_kinds::PRESENTED.to_string(),
                data: serde_json::Value::Null,
            }
        }

        pub fn is_presented(&self) -> bool {
            self.kind == event_kinds::PRESENTED
        }

        /// Whether an [`app_state`](Self::app_state) event reports the foreground.
        pub fn as_app_state(&self) -> Option<bool> {
            if self.kind != event_kinds::APP_STATE {
                return None;
            }
            self.data.get("foreground")?.as_bool()
        }

        pub fn as_log(&self) -> Result<Option<DevSessionLog>, serde_json::Error> {
            if self.kind != event_kinds::LOG {
                return Ok(None);
            }
            serde_json::from_value(self.data.clone()).map(Some)
        }
    }

    /// `session.prepare` params a companion receives.
    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    pub struct DevSessionPrepareParams {
        /// The session's mock baseline (`lingxia dev --mock`), over the
        /// companion's own configured selection; absent means its own.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub mock: Option<crate::mock::MockMode>,
        /// The app env the session runs (`lingxia dev --env`): `dev` or
        /// `prod`. A companion serving a local backend for `dev` stays out
        /// of any other env: it answers `active: false`.
        pub env: String,
    }

    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct DevSessionPrepareResult {
        pub active: bool,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        pub runtime_env: BTreeMap<String, String>,
        /// Capabilities known only once prepared; added to the `hello` ones.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub capabilities: Vec<String>,
    }

    /// `session.watch.pause` arguments.
    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    pub struct WatchPauseArgs {
        /// Client-chosen lease id; pausing again with it renews the lease.
        pub lease: String,
        /// How long the lease lasts without a renewal.
        pub ttl_ms: u64,
        /// The test run the lease belongs to: its terminal state, as the
        /// server relays it, releases the lease.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub run_id: Option<String>,
    }

    /// `session.watch.resume` arguments.
    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    pub struct WatchResumeArgs {
        pub lease: String,
    }

    /// The watcher after a pause or resume.
    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    pub struct WatchStatus {
        /// Whether any lease still holds the watcher.
        pub paused: bool,
        /// Live leases.
        pub leases: usize,
    }

    /// Which build a runtime peer runs, sent in its `hello`.
    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    pub struct PeerBuild {
        /// The LingXia runtime crate version (`0.19.0`).
        pub version: String,
        /// [`DEV_SESSION_PROTOCOL_VERSION`] the peer speaks.
        pub protocol: u32,
        /// The GPU View wire it renders; none from a build without a View.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub view: Option<ViewWire>,
    }

    /// A GPU View contract: its View ABI and the hash of the schema it was built from. A compiled
    /// page runs only on a View of the identical contract.
    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct ViewWire {
        pub view_abi: u32,
        pub contract: String,
    }

    impl ViewWire {
        /// Whether a View with this contract runs pages compiled for `need`.
        pub fn renders(&self, need: &ViewWire) -> bool {
            self == need
        }
    }

    /// `6/3f2a…`: View ABI, then the contract hash.
    impl std::fmt::Display for ViewWire {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "{}/{}", self.view_abi, self.contract)
        }
    }

    impl PeerBuild {
        /// This build of the LingXia control runtime, rendering `view`.
        pub fn current(view: Option<ViewWire>) -> Self {
            Self {
                version: env!("CARGO_PKG_VERSION").to_string(),
                protocol: DEV_SESSION_PROTOCOL_VERSION,
                view,
            }
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum AuthMode {
        DeviceToken,
        Bootstrap,
    }

    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(tag = "type", rename_all = "snake_case")]
    pub enum DevSessionMessage {
        Hello {
            version: u32,
            role: DevSessionRole,
            #[serde(default, skip_serializing_if = "Vec::is_empty")]
            capabilities: Vec<String>,
            /// A runtime peer's build; other peers send none.
            #[serde(default, skip_serializing_if = "Option::is_none")]
            build: Option<PeerBuild>,
        },
        EventBatch {
            events: Vec<DevSessionEvent>,
        },
        Request(ControlRequest),
        Response(ControlResponse),
        /// Mobile dev-bridge mutual auth: client initiates with its device identity and nonce.
        AuthInit {
            version: u32,
            device_id: String,
            device_name: String,
            platform: String,
            client_nonce: String,
            mode: AuthMode,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            cli_id: Option<String>,
        },
        /// Server proves its CLI Ed25519 identity over both nonces and device_id.
        AuthChallenge {
            cli_id: String,
            cli_key: String,
            server_nonce: String,
            signature: String,
        },
        /// Client proves possession of deviceToken or single-use bootstrap token.
        AuthProof {
            proof: String,
        },
        /// Server accepts or rejects auth; on bootstrap rotation, delivers AEAD-encrypted deviceToken.
        AuthResult {
            ok: bool,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            encrypted_device_token: Option<String>,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            aead_nonce: Option<String>,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            error: Option<String>,
            /// True when the server permanently rejected the presented credential (e.g. unpaired/revoked).
            #[serde(default, skip_serializing_if = "std::ops::Not::not")]
            revoked: bool,
        },
        /// SPAKE2 pairing: client starts with its device metadata and SPAKE2 message A.
        PairInit {
            version: u32,
            device_id: String,
            device_name: String,
            platform: String,
            spake2_msg: String,
        },
        /// Server answers with SPAKE2 message B and key-confirmation MAC.
        PairChallenge {
            spake2_msg: String,
            server_confirm: String,
        },
        /// Client sends its key-confirmation MAC.
        PairConfirm {
            client_confirm: String,
        },
        /// Server delivers AEAD-encrypted signed PairGrant or error.
        PairResult {
            ok: bool,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            encrypted_grant: Option<String>,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            aead_nonce: Option<String>,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            error: Option<String>,
        },
    }

    impl DevSessionMessage {
        pub fn success(id: impl Into<String>, result: Option<serde_json::Value>) -> Self {
            Self::Response(ControlResponse::success(id, result))
        }

        pub fn error(
            id: impl Into<String>,
            code: impl Into<String>,
            message: impl Into<String>,
        ) -> Self {
            Self::Response(ControlResponse::error(id, code, message))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dev_session::*;
    use std::collections::BTreeMap;

    #[test]
    fn bundles_are_served_beside_the_socket_under_its_token() {
        assert_eq!(
            bundle_base_url("ws://127.0.0.1:39000").as_deref(),
            Some("http://127.0.0.1:39000/__lingxia/dev")
        );
        assert_eq!(
            bundle_base_url("ws://192.168.1.20:39000/?token=abc").as_deref(),
            Some("http://192.168.1.20:39000/__lingxia/dev?token=abc")
        );
    }

    #[test]
    fn token_appends_with_path_separator_on_authority_only_urls() {
        let url = ws_url_with_token("ws://192.168.1.20:39142", "abc");
        assert_eq!(url, "ws://192.168.1.20:39142/?token=abc");
        assert_eq!(token_from_ws_url(&url).as_deref(), Some("abc"));
    }

    #[test]
    fn token_round_trips_with_existing_path_and_query() {
        assert_eq!(
            ws_url_with_token("ws://h:1/x", "t"),
            "ws://h:1/x?token=t".to_string()
        );
        assert_eq!(
            ws_url_with_token("ws://h:1/x?a=b", "t"),
            "ws://h:1/x?a=b&token=t".to_string()
        );
        assert_eq!(
            token_from_ws_url("ws://h:1/x?a=b&token=t").as_deref(),
            Some("t")
        );
        assert_eq!(token_from_ws_url("ws://h:1/x?a=b"), None);
        assert_eq!(token_from_ws_url("ws://h:1"), None);
    }

    #[test]
    fn prepare_params_require_the_session_env() {
        let params = DevSessionPrepareParams {
            mock: Some(crate::mock::MockMode::All),
            env: "prod".to_string(),
        };
        assert_eq!(
            serde_json::to_value(&params).unwrap(),
            serde_json::json!({ "mock": "all", "env": "prod" })
        );
        let parsed: DevSessionPrepareParams =
            serde_json::from_value(serde_json::json!({ "env": "dev" })).unwrap();
        assert_eq!(parsed.mock, None);
        assert_eq!(parsed.env, "dev");
        assert!(
            serde_json::from_value::<DevSessionPrepareParams>(
                serde_json::json!({ "mock": "none" })
            )
            .is_err()
        );
    }

    #[test]
    fn hello_declares_version_role_and_capabilities() {
        let hello: DevSessionMessage = serde_json::from_str(
            r#"{"type":"hello","version":3,"role":"controller","capabilities":["requests"]}"#,
        )
        .unwrap();
        let DevSessionMessage::Hello {
            version,
            role,
            capabilities,
            build,
        } = hello
        else {
            panic!("expected hello");
        };
        assert_eq!(version, DEV_SESSION_PROTOCOL_VERSION);
        assert_eq!(role, DevSessionRole::Controller);
        assert_eq!(capabilities, [capabilities::REQUESTS]);
        assert_eq!(build, None);
    }

    #[test]
    fn a_peer_build_without_a_view_reads_as_none_and_a_view_round_trips() {
        let old: PeerBuild =
            serde_json::from_value(serde_json::json!({ "version": "0.27.0", "protocol": 3 }))
                .unwrap();
        assert_eq!(old.view, None);
        let wire = ViewWire {
            view_abi: 1,
            contract: "a1b2".into(),
        };
        let build = PeerBuild::current(Some(wire.clone()));
        let json = serde_json::to_value(&build).unwrap();
        assert_eq!(
            json["view"],
            serde_json::json!({ "viewAbi": 1, "contract": "a1b2" })
        );
        assert_eq!(serde_json::from_value::<PeerBuild>(json).unwrap(), build);
        let need = |view_abi, contract: &str| ViewWire {
            view_abi,
            contract: contract.into(),
        };
        assert!(wire.renders(&need(1, "a1b2")));
        assert!(!wire.renders(&need(1, "c3d4")));
        assert!(!wire.renders(&need(2, "a1b2")));
    }

    #[test]
    fn app_state_event_round_trips_and_ignores_other_kinds() {
        let event = DevSessionEvent::app_state(7, false);
        let decoded: DevSessionEvent =
            serde_json::from_str(&serde_json::to_string(&event).unwrap()).unwrap();
        assert_eq!(decoded.as_app_state(), Some(false));
        assert_eq!(
            DevSessionEvent::network(7, serde_json::json!({})).as_app_state(),
            None
        );
    }

    #[test]
    fn log_event_round_trips_open_origin_and_attributes() {
        let mut attributes = BTreeMap::new();
        attributes.insert("request.id".to_string(), serde_json::json!("req-1"));
        let event = DevSessionEvent::log(
            42,
            "runtime.console",
            DevSessionLog {
                level: DevSessionLogLevel::Info,
                appid: Some("com.example".to_string()),
                path: Some("pages/home".to_string()),
                target: Some("console".to_string()),
                message: "ready".to_string(),
                attributes,
            },
        )
        .unwrap();
        let encoded = serde_json::to_string(&event).unwrap();
        let decoded: DevSessionEvent = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded.origin, "runtime.console");
        let log = decoded.as_log().unwrap().unwrap();
        assert_eq!(log.message, "ready");
        assert_eq!(log.attributes["request.id"], "req-1");
    }

    #[test]
    fn response_error_is_structured() {
        let response = ControlResponse::error("7", "unknown_method", "not supported");
        let encoded = serde_json::to_value(ControlMessage::Response(response.clone())).unwrap();
        assert_eq!(encoded["type"], "response");
        assert_eq!(encoded["id"], "7");
        assert_eq!(encoded["error"]["code"], "unknown_method");
        assert!(encoded.get("result").is_none());

        let dev_encoded = serde_json::to_value(DevSessionMessage::Response(response)).unwrap();
        assert_eq!(dev_encoded, encoded);
    }

    #[test]
    fn product_and_dev_request_wires_are_identical() {
        let request = ControlRequest {
            id: "9".to_string(),
            method: methods::ECHO.to_string(),
            params: Some(serde_json::json!({"a": 1})),
        };
        let product = serde_json::to_value(ControlMessage::Request(request.clone())).unwrap();
        let dev = serde_json::to_value(DevSessionMessage::Request(request)).unwrap();
        assert_eq!(product, dev);
        assert_eq!(
            product,
            serde_json::json!({"type":"request","id":"9","method":"echo","params":{"a":1}})
        );
    }
}

#[cfg(test)]
mod desktop_method_tests {
    use super::methods::desktop;

    #[test]
    fn method_names_are_unique_and_namespaced() {
        let mut seen = std::collections::HashSet::new();
        for name in desktop::ALL {
            assert!(
                name.starts_with("desktop."),
                "{name} is dispatched by prefix and would never be reached"
            );
            assert!(seen.insert(*name), "{name} is declared twice");
        }
    }
}
