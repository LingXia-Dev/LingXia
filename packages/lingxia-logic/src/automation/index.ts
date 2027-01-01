/**
 * In-process UI/runtime automation — `automation()`.
 *
 * Two roots share one runtime object:
 *
 * - {@link Automation} is what app Logic may call. Selecting the calling lxapp
 *   requires the `automation` security privilege; cross-lxapp and host
 *   surfaces require `host`. A session holds one only when the privilege
 *   class is allowed for the app (the app registry, or its unrestricted
 *   default) and the native host seals a matching session grant — from a
 *   product `HostAddon`, or a devtools host such as the Runner, which grants
 *   the allowed automation privileges and nothing beyond them. Neither
 *   `lingxia dev` nor the Runner widens what app Logic is allowed.
 * - {@link HostRunAutomation} is the root of a host automation run
 *   (`lxdev test`). That context carries the host's own authority, so every
 *   selector is available without a grant, and it adds the test-run-only
 *   members: `network`, nav `waitUntil: 'ready'`, and eval call tracing.
 *
 * This mirrors the devtool (`lxdev`) automation surface as a privilege-scoped,
 * product-side API.
 */

import type { TerminalSettingsValue } from '../internal/terminal-settings.js';
import type { PluginFlowResult } from '../plugin.js';

// ============================ factory ============================

/**
 * The automation root for this Logic context. Selecting a driver needs no
 * privilege; each driver call checks the caller's.
 * @supports automation
 * @throws {E_NOT_SUPPORTED} This build carries no automation.
 */
export function automation(): Automation {
  // The runtime mounts the driver on `lx`, which the `Lx` type leaves out; a
  // plugin bundle binds its own `lx`, where the driver is shadowed.
  const scoped = typeof __lx_scope__ !== 'undefined' ? __lx_scope__ : (globalThis as { lx?: unknown }).lx;
  return (scoped as { automation(): Automation }).automation();
}

declare const __lx_scope__: unknown;

// ============================ errors ============================

/**
 * Stable `code`s of automation driver rejections. A failure the framework has a
 * code for takes it, with a `reason` where the code is shared. Match on the
 * code, not the message.
 */
export const AUTOMATION_ERROR_CODES = [
  /** The driver itself went wrong; nothing more specific describes the failure. */
  'E_INTERNAL',
  /** A scenario changed only partially or its outcome is unknown; the run is revoked. */
  'E_SCENARIO_STATE_UNKNOWN',
  /** The caller lacks the `automation`/`host` privilege the call needs. */
  'E_AUTOMATION_PRIVILEGE',
  /** The target page is not the active instance: not open, or replaced. `data: { page, instanceId?, current? }`. */
  'E_PAGE_NOT_ACTIVE',
  /** The page has no WebView or current page to act on yet. */
  'E_PAGE_NOT_READY',
  /** The page failed before it was ready (a GPU page before its first frame, a WebView before its runtime); the message carries the error. Waiting does not help. */
  'E_PAGE_FAILED',
  /** A page action (`page.action`) rejected without a code of its own. `data: { action, cause }`. */
  'E_PAGE_ACTION',
  /**
   * No element matched the selector at dispatch: `reason` `'elementNotFound'`; no desktop window,
   * display, process or node matched, or its handle (a window id, a browser tab or element ref)
   * expired: `'staleTarget'`; a page name the lxapp does not declare: `'pageNotFound'`.
   */
  'E_NOT_FOUND',
  /** A GPU page cannot answer this selector form; the message lists the forms it can. */
  'E_SELECTOR_UNSUPPORTED',
  /** The page cannot do this (a GPU page without the operation, a key it has no meaning for), or the desktop backend cannot. */
  'E_NOT_SUPPORTED',
  /** The element matched but cannot take the input (disabled, not editable, …). */
  'E_ELEMENT_NOT_INTERACTABLE',
  /** A GPU page dropped a queued act: its control or option went away before it ran, so nothing happened. */
  'E_ACT_DROPPED',
  /**
   * A driver or desktop wait (`waitFor`, `waitUntil: 'ready'`, …) ran out of time: `reason`
   * `'automationWaitTimedOut'`; an evaluation that did not settle within its `timeoutMs`: `'evalTimedOut'`.
   */
  'E_TIMEOUT',
  /** The evaluated script threw. */
  'E_EVAL_SCRIPT',
  /** Profile rollback outside an isolated run (`lxdev test --profile`), or for an lxapp the run does not isolate. */
  'E_PROFILE_NOT_ISOLATED',
  /** A test clock call needs an installed clock and none is; an app that reopened is back on real time. */
  'E_CLOCK_NOT_INSTALLED',
  /** `clock.install()` while this lxapp's Logic already runs on a test clock. */
  'E_CLOCK_INSTALLED',
  /** A call's arguments are invalid; a desktop `match` that resolved to more than one target: `reason` `'ambiguousTarget'`. */
  'E_INVALID_ARG',
  /**
   * The call cannot run now: a `<webview>` has not drawn (`reason` `'webviewNotReady'`), a desktop
   * backend, display or app is not there (`'desktopUnavailable'`), the call works only inside a live
   * `lxdev test` run (`'hostRunRequired'`), or the lxapp refused it (its own `reason`).
   */
  'E_INVALID_STATE',
  /** The OS denied a permission or privilege a desktop call needs (accessibility, screen recording). */
  'E_PERMISSION_DENIED',
  /** A desktop OS call failed on a resolved target: an input event, a capture, an accessibility action. */
  'E_IO',
] as const;

/**
 * Every `code` an automation driver rejects with, but for the browser's
 * `BrowserFailureKind`: the drivers' own, and the framework codes they share.
 */
export type AutomationErrorCode = (typeof AUTOMATION_ERROR_CODES)[number];

/**
 * Why a browser page action failed, as `lxdev browser` reports it. A
 * rejected `BrowserDriver` call carries it as `code`; see `BrowserDriver`.
 */
export const BROWSER_FAILURE_KINDS = [
  /** Nothing matched (`data.reason: 'tab_not_found'` for a missing tab). */
  'not_found',
  /** The ref is gone; `data.reason: 'navigated'` when the document was replaced. */
  'stale_ref',
  /** The element never became visible. */
  'not_visible',
  /** The element stayed disabled. */
  'disabled',
  /** Another element takes the pointer; `data.coveredBy` names it. */
  'covered',
  /** The element cannot take text. */
  'not_editable',
  /** The element never stopped moving, or a navigation never came. */
  'timeout',
  /** The call was malformed. */
  'usage',
  /** The browser cannot do this. */
  'unsupported',
  /** The host refused, such as a file path it may not read. */
  'permission',
  /** Anything else. */
  'failed',
] as const;

/** Why a browser page action failed: the `code` of a `BrowserDriver` rejection. */
export type BrowserFailureKind = (typeof BROWSER_FAILURE_KINDS)[number];

/** A page as automation error `data` names it. */
export interface AutomationPageRef {
  /** Configured page name, else its path. */
  page?: string;
  /** The page instance the call resolved to, when it still resolves. */
  instanceId?: string;
  /** The page that was current when the call failed. */
  current?: {
    /** Configured page name, or null for an unnamed page. */
    name: string | null;
    /** Page path. */
    path: string;
    /** Its live instance. */
    instanceId: string;
  };
}

/**
 * Automation root as app Logic sees it (`automation()` in Logic). It grants
 * no capability until one is selected. Reading a driver property never throws:
 * each driver method checks the caller and rejects with
 * `E_AUTOMATION_PRIVILEGE` when it is not allowed.
 */
export interface Automation {
  /**
   * Drive the calling lxapp. Requires the `automation` privilege. Evaluating
   * the calling Logic runtime itself (`eval`) rejects.
   */
  lxapp(): LogicLxAppDriver;
  /** Drive a specific running lxapp. Requires the `host` privilege. */
  lxapp(appId: string): LogicLxAppDriver;
  /** Cross-lxapp lifecycle and host-window capture. Requires `host`. */
  readonly lxapps: LxAppManager;
  /** The host app's browser tabs. Requires `host`. */
  readonly browser: BrowserDriver;
  /** Persisted host-shell shortcuts for deterministic test setup/assertion. Requires `host`. */
  readonly shell: ShellDriver;
  /** Simulated-device selection in a host runner. Requires `host`. */
  readonly device: DeviceDriver;
  /** Hold the phone in a pose for its sensors, or shake it. Requires `host`. */
  readonly sensors: SensorDriver;
  /**
   * Session-less local-OS desktop automation (`lxdev desktop`). Windows/macOS
   * only. Gated by the `host` privilege alone, and present only in hosts
   * built with desktop automation (the Runner, or a product that enables the
   * `desktop-automation` feature); elsewhere reading it throws. It drives the
   * whole OS, beyond the app sandbox — grant `host` only to lxapps you trust
   * with that.
   */
  readonly desktop: DesktopDriver;
  /** Native terminal workspace state and pane actions. Requires `host`. */
  readonly terminal: TerminalDriver;
  /**
   * Plugin pages opened as host native code opens them. Requires `automation` from the
   * lxapp that declares the plugin, `host` from any other.
   */
  readonly plugin: PluginDriver;
}

/**
 * Automation root of a host automation run — `rawAutomation()` (and, traced,
 * `t.automation`) from `@lingxia/test` in an `lxdev test` program. The run
 * carries host authority, so no selector needs a privilege grant, and the
 * selected lxapp driver adds the test-run-only members.
 */
export interface HostRunAutomation extends Automation {
  /** Drive the host's current lxapp. */
  lxapp(): LxAppDriver;
  /** Drive a specific running lxapp. */
  lxapp(appId: string): LxAppDriver;
  /** What went wrong on any page of any lxapp, and every host error log record, while the run is active. */
  readonly pageEvents: PageEventDriver;
}

/** A kind of page event the host records during a run. */
export type PageEventKind =
  /** A page's View failed and shows the recovery panel or banner. */
  | 'page_failed'
  | 'webview_crashed'
  | 'webview_load_failed'
  /** A visible page had a frame requested and none presented for over 1 s. */
  | 'frame_gap'
  /** A page was shown with nothing of its own drawn for over 50 ms: revealed before its first frame. */
  | 'blank_page'
  /**
   * An error-level record reached the host log (native, Logic or page console). A page's
   * recovery panel is its `page_failed` event, not also an `error_log`.
   */
  | 'error_log';

/** One page event. */
export interface PageEvent {
  /** Increasing within the run. */
  seq: number;
  /** Host milliseconds since the run started. */
  atMs: number;
  /** What happened. */
  kind: PageEventKind;
  /** Absent for a host `error_log` record no app wrote. */
  appId?: string;
  /** Page path, when the event belongs to a page. */
  page?: string;
  /** The page instance, when the event belongs to one. */
  instance?: string;
  /** Overlay or surface id. */
  surface?: string;
  /** The error code, e.g. `VIEW_TIMEOUT`, when there is one. */
  code?: string;
  /** What the host or the page reported. */
  message: string;
  /** `frame_gap`: how long the frame was owed; `blank_page`: how long the page showed blank; in ms. */
  gapMs?: number;
  /** `error_log`: who wrote it: `Native`, `LXLogic` (Logic console) or `LXView` (page console). */
  source?: string;
  /** `error_log`: the log target, when it has one. */
  target?: string;
}

/** The run's page events; every call rejects with `E_INVALID_STATE` (`reason` `'hostRunRequired'`) outside a host test run. */
export interface PageEventDriver {
  /** Events after `since` (a `seq`), oldest first; `dropped` counts events lost to the bound. */
  read(options?: { since?: number }): Promise<{ events: PageEvent[]; dropped: number }>;
  /**
   * Pages (by name) opened from now on never get their first state from Logic, so they show the
   * slow-load panel; `[]` ends it, as does the run. `@lingxia/test` sets it from `holdFirstState`.
   */
  holdFirstState(pages: string[]): Promise<void>;
}

// ========================== terminal tier ==========================

/** Where a new terminal pane opens beside the focused one. */
export type TerminalSplitDirection = 'left' | 'right' | 'up' | 'down';

/** Names the terminal surface a call acts on. */
export interface TerminalSurfaceRef {
  /** Runtime surface id, looked up in `surfaceLayout().identities`. */
  surface: string;
}

/** Names a pane of a terminal surface. */
export interface TerminalPaneRef extends TerminalSurfaceRef {
  /** The pane, from `snapshot`; the focused one when absent. */
  paneId?: string;
}

/** One terminal pane as the native host laid it out. */
export interface TerminalPaneSnapshot {
  /** Stable id of the pane. */
  paneId: string;
  /** The terminal session behind it; 0 until it starts. */
  session: number;
  /** Whether the pane has focus within its tab. */
  active: boolean;
  /** Whether the pane is on screen. */
  visible: boolean;
  /** Its box within the surface, in points. */
  frame: {
    /** Left edge. */
    x: number;
    /** Top edge. */
    y: number;
    /** Width. */
    width: number;
    /** Height. */
    height: number;
  };
  /** Its cell grid and cursor. */
  grid: {
    /** Columns of cells. */
    cols: number;
    /** Rows of cells. */
    rows: number;
    /** Increments on every change to the grid's cells. */
    generation: number;
    /** Increments on every change to its images. */
    imageGeneration: number;
    /** Images the grid holds. */
    imageCount: number;
    /** Places those images are drawn. */
    imagePlacementCount: number;
    /** Text colour of a cell that sets none. */
    defaultForeground: number;
    /** Background colour of a cell that sets none. */
    defaultBackground: number;
    /** Cursor row, from 0. */
    cursorRow: number;
    /** Cursor column, from 0. */
    cursorCol: number;
    /** Whether the cursor is drawn. */
    cursorVisible: boolean;
    /** How the cursor is drawn. */
    cursorStyle: 'block' | 'bar' | 'underline' | 'block-hollow';
  };
}

/** A tab's panes: one pane, or a split of two subtrees. */
export type TerminalPaneTree =
  | {
    /** A single pane. */
    kind: 'leaf';
    /** The pane. */
    pane: TerminalPaneSnapshot;
  }
  | {
    /** Two subtrees side by side or stacked. */
    kind: 'split';
    /** `horizontal` places children left/right; `vertical` stacks them. */
    axis: 'horizontal' | 'vertical';
    children: TerminalPaneTree[];
  };

/** One terminal tab. */
export interface TerminalTabSnapshot {
  /** Stable id of the tab. */
  id: string;
  /** Whether it is the shown tab. */
  active: boolean;
  /** Its focused pane. */
  activePaneId?: string;
  /** Panes it holds. */
  paneCount: number;
  /** How its panes are split. */
  tree?: TerminalPaneTree;
}

/** Semantic state published by the native terminal host after layout. */
export interface TerminalWorkspaceSnapshot {
  /** Runtime surface id of the terminal. */
  surfaceId: string;
  /** Whether it is the main surface or an aside. */
  presentation: 'main' | 'aside';
  /** Whether the surface is on screen. */
  visible: boolean;
  /** Expanded to the full content area rather than its docked size. */
  maximized: boolean;
  /** The shown tab. */
  activeTabId?: string;
  /** Tabs it holds. */
  tabCount: number;
  /** Panes across every tab. */
  paneCount: number;
  /** Increments when its settings change. */
  configGeneration: number;
  /** Increments when what it draws changes. */
  visualGeneration: number;
  /** Its settings as applied. */
  config: TerminalSettingsValue;
  /** Resolved chrome colours, each `#rrggbb`. */
  chrome: {
    /** Surface background. */
    surface: string;
    /** Tab header background. */
    header: string;
    /** Pane separators. */
    separator: string;
    /** Text. */
    text: string;
    /** Secondary text. */
    textMuted: string;
    /** The cursor. */
    cursor: string;
    /** Selected text background. */
    selectionBackground: string;
    /** Selected text. */
    selectionForeground: string;
  };
  /** Its tabs, in order. */
  tabs: readonly TerminalTabSnapshot[];
}

/** Options of `split`. */
export interface TerminalSplitOptions extends TerminalSurfaceRef {
  /** Side of the focused pane the new pane opens on. */
  direction: TerminalSplitDirection;
}

/**
 * Native terminal automation. Requires the `host` privilege from app Logic
 * (a host automation run needs none) and a host with a native terminal.
 */
export interface TerminalDriver {
  /**
   * Read the terminal surface's current state.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_NOT_SUPPORTED} The host has no native terminal.
   * @throws {E_NOT_FOUND} No terminal is on `surface`.
   */
  snapshot(options: TerminalSurfaceRef): Promise<TerminalWorkspaceSnapshot>;
  /**
   * Send text to a pane, as if typed into its PTY.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_NOT_SUPPORTED} The host has no native terminal.
   * @throws {E_NOT_FOUND} No terminal is on `surface`.
   */
  input(options: TerminalInputOptions): Promise<TerminalWorkspaceSnapshot>;
  /**
   * Split the focused pane and focus the new one. Resolves with the snapshot that follows.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_NOT_SUPPORTED} The host has no native terminal.
   * @throws {E_NOT_FOUND} No terminal is on `surface`.
   */
  split(options: TerminalSplitOptions): Promise<TerminalWorkspaceSnapshot>;
  /**
   * Open a tab and activate it. Resolves with the snapshot that follows.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_NOT_SUPPORTED} The host has no native terminal.
   * @throws {E_NOT_FOUND} No terminal is on `surface`.
   */
  newTab(options: TerminalSurfaceRef): Promise<TerminalWorkspaceSnapshot>;
  /**
   * Expand to the full content area, or return to the docked size.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_NOT_SUPPORTED} The host has no native terminal.
   * @throws {E_NOT_FOUND} No terminal is on `surface`.
   */
  setMaximized(options: TerminalMaximizeOptions): Promise<TerminalWorkspaceSnapshot>;
  /**
   * Read a pane's text, and what runs in it.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_NOT_SUPPORTED} The host has no native terminal.
   * @throws {E_NOT_FOUND} No terminal is on `surface`, or it has no such pane.
   */
  read(options: TerminalReadOptions): Promise<TerminalText>;
  /**
   * Type a command at a pane's prompt and wait for it to end. A command that fails still
   * resolves: check `exitCode`. Needs a shell with integration: bash, zsh, fish or PowerShell.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_NOT_SUPPORTED} The host has no native terminal.
   * @throws {E_NOT_FOUND} No terminal is on `surface`, or it has no such pane.
   * @throws {E_INVALID_STATE} Another command is still running.
   * @throws {E_TIMEOUT} No prompt appeared, or the command did not end, within `timeoutMs`.
   */
  run(options: TerminalRunOptions): Promise<TerminalCommandResult>;
  /**
   * Wait for the command a pane is running; the last one is reported when none is.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_NOT_SUPPORTED} The host has no native terminal.
   * @throws {E_NOT_FOUND} No terminal is on `surface`, or it has no such pane.
   * @throws {E_INVALID_STATE} No command has run in the pane.
   * @throws {E_TIMEOUT} The command did not end within `timeoutMs`.
   */
  waitForCommand(options: TerminalWaitOptions): Promise<TerminalCommandResult>;
  /**
   * Close a pane without asking, and its tab with the last pane. What runs in it ends.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_NOT_SUPPORTED} The host has no native terminal.
   * @throws {E_NOT_FOUND} No terminal is on `surface`, or it has no such pane.
   */
  closePane(options: TerminalPaneRef): Promise<void>;
}

/** Options of `read`. */
export interface TerminalReadOptions extends TerminalPaneRef {
  /**
   * Read everything the pane keeps, not only what is on screen.
   * @default false
   */
  scrollback?: boolean;
}

/** What a program in a terminal says it is doing (OSC 7501). */
export interface TerminalProgramStatus {
  /** A path such as `build/test`; empty for the program itself. */
  id: string;
  /** What it is doing; `blocked` waits for the user. */
  state: 'idle' | 'working' | 'done' | 'blocked' | 'error';
  /** What a blocked program waits for. */
  blockedOn?: 'permission' | 'question' | 'auth';
  /** Percent done. */
  progress?: number;
  /** Stable name of the program, such as `cargo`. */
  app?: string;
  /** Label of this part of its work. */
  title?: string;
  /** What it does, waits for or finished. */
  message?: string;
}

/** A pane's text. */
export interface TerminalText {
  /** Its rows joined with `\n`, without trailing blank ones. */
  text: string;
  /** The shell's directory, or `null` when it is not known. */
  cwd: string | null;
  /** The program in front of the shell, or `null` at a prompt. */
  running: string | null;
  /** What its programs say they are doing. */
  programs: readonly TerminalProgramStatus[];
}

/** Options of `run`. */
export interface TerminalRunOptions extends TerminalPaneRef {
  /** One line, without the Enter. */
  command: string;
  /**
   * Longest wait for the command to end.
   * @default 30000
   */
  timeoutMs?: number;
}

/** Options of `waitForCommand`. */
export interface TerminalWaitOptions extends TerminalPaneRef {
  /**
   * Longest wait for the command to end.
   * @default 30000
   */
  timeoutMs?: number;
}

/** A command that ended. */
export interface TerminalCommandResult {
  /** What it printed. */
  output: string;
  /** What was typed, when the shell says so. */
  command?: string;
  /** The directory it ran in. */
  cwd?: string;
  /** Its exit code, when the shell says so. */
  exitCode?: number;
  /** How long it ran. */
  durationMs?: number;
}

/** Options of `input`. */
export interface TerminalInputOptions extends TerminalPaneRef {
  /** Text to send; `\r` is Enter. */
  text: string;
}

/** Options of `setMaximized`. */
export interface TerminalMaximizeOptions extends TerminalSurfaceRef {
  /** `true` to fill the content area, `false` for the docked size. */
  maximized: boolean;
}

// ============================ plugin tier ============================

/**
 * How a native-opened plugin page is presented: `'cover'` fills the window and
 * only the page or its opener ends it; `'sheet'` (height ratio 0.9 unless
 * given) and `'drawer'` (420 points wide on the left edge unless given) cancel
 * the flow when the user dismisses them.
 */
export type NativePluginPlacement =
  | 'cover'
  | 'sheet'
  | 'drawer'
  | {
      /** A sheet from the bottom edge. */
      sheet: {
        /** The sheet's share of the window height, 0 to 1. */
        heightRatio?: number;
      };
    }
  | { drawer: { width?: number } };

/** Which plugin page {@link PluginDriver.openNative} opens, and how. */
export interface NativePluginOpenOptions {
  /** Page name or path inside the plugin; the plugin's first page when absent. */
  page?: string;
  /** Page params, encoded as `lx.plugin.open` encodes them. */
  params?: Record<string, string | number | boolean>;
  /**
   * How the page is presented.
   * @default 'sheet'
   */
  placement?: NativePluginPlacement;
}

/**
 * A plugin page opened by {@link PluginDriver.openNative}. Collecting the
 * handle never closes the page: it stays until `close()`, the user, the page
 * itself, or the end of the JS context that opened it.
 */
export interface NativePluginPageHandle<Result = unknown> {
  /** The lxapp hosting the page. */
  readonly appId: string;
  /** The page's instance id in that lxapp: the `page` target of its page driver. */
  readonly instanceId: string;
  /**
   * Settles once as `lx.plugin.open` does: `{ status: 'ok', value }` with what the
   * page passed to `lx.plugin.close(value)`, or `{ status: 'canceled' }`. Every read
   * is the same promise.
   */
  readonly result: Promise<PluginFlowResult<Result>>;
  /**
   * Close the page; an unsettled flow resolves `{ status: 'canceled' }`.
   * Resolves once the page is gone, so the plugin can be opened again at once.
   * Never rejects.
   */
  close(): Promise<void>;
}

/** Opens plugin pages the way host native code does (cover, sheet, drawer). */
export interface PluginDriver {
  /**
   * Open a page of plugin `pluginId` (declared by the home lxapp) over
   * whatever is in front; resolves once the page is open. `pluginId` is the
   * lxPluginId, not the lxapp.json alias. One page per plugin at a time.
   * @throws {E_INVALID_ARG} `options` are malformed.
   * @throws {E_NOT_FOUND} The plugin is not declared, or has no such page.
   * @throws {E_INVALID_STATE} A page of the plugin is already open.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `automation` or `host` privilege it needs.
   */
  openNative<Result = unknown>(
    pluginId: string,
    options?: NativePluginOpenOptions,
  ): Promise<NativePluginPageHandle<Result>>;
  /**
   * End plugin `pluginId`'s open native page, whoever opened it, as its
   * native opener does once done with it (a host closing its sign-in page
   * after committing the identity); its flow resolves `{ status: 'canceled' }`.
   * `false` when none is open.
   */
  closeNative(pluginId: string): boolean;
  /** End every open native plugin page, whoever opened it; answers how many were open. */
  closeAllNative(): number;
  /**
   * Embed a web flow in the front native plugin page. Pass `source` to its `<webview>`.
   * In a route mock, use `ctx.embedWebFlow` for the calling page.
   * @throws {E_INVALID_ARG} `callbackUrl` cannot end it, or `url` is not `https:`. A dev session
   * also takes `http:`, on Apple systems only to an IP address or a local name.
   * @throws {E_INVALID_STATE} No native plugin page is open.
   * @throws {E_NOT_SUPPORTED} The page is a WebView page, or the host has no WebView.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `automation` or `host` privilege it needs.
   */
  embedWebFlow(url: string | URL, options: WebFlowOptions): WebFlow;
}

/** A web flow embedded in one page. */
export interface WebFlow {
  /** The `src` of the page's `<webview>`. Only this page may show it. */
  readonly source: string;
  /**
   * The first navigation to `callbackUrl`, query included. Every read is the same promise.
   * @throws {E_ABORT} The page left or removed its `<webview>`, or the caller used `close()`.
   * @throws {E_INVALID_STATE} The process that rendered it died.
   * @throws {E_NOT_SUPPORTED} The device could not show it.
   */
  readonly result: Promise<string>;
  /** End the flow if it is still active. */
  close(): void;
}

/** Where a {@link WebFlow} ends. */
export interface WebFlowOptions {
  /** The first navigation to this URL settles `result`. */
  callbackUrl: string | URL;
}

// ============================ shell tier ============================

/** One ordered shortcut in the host shell's persisted Pin collection. */
export type AutomationShellPin =
  | {
    /** A host workspace shortcut; activation opens/focuses the app as main. */
    kind: 'lxapp';
    /** Installed lxapp id. This is not a page name or route. */
    key: string;
  }
  | {
    /** A website shortcut opened/focused as a main browser tab. */
    kind: 'site';
    /** Stable site Pin id. */
    id: string;
    /** Target http/https URL. */
    url: string;
    /** Display title shown in tooltips and accessibility labels. */
    title: string;
  };

/** One Pin and whether it should be kept. */
export type SetAutomationShellPinOptions = AutomationShellPin & {
  pinned: boolean;
};

/**
 * Host-shell state for test setup and end-to-end assertions. This does not
 * customize the production shell; use `lx.control` for app behavior.
 */
export interface ShellDriver {
  /**
   * Ordered shortcuts exactly as projected into the host sidebar.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_NOT_SUPPORTED} The host has no shell.
   */
  pins(): Promise<readonly AutomationShellPin[]>;
  /**
   * Submit every current Pin exactly once, in the desired mixed order.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} `items` is not every current Pin exactly once.
   * @throws {E_NOT_SUPPORTED} The host has no shell.
   */
  reorderPins(items: readonly AutomationShellPin[]): Promise<readonly AutomationShellPin[]>;
  /**
   * Idempotently persist or remove one shortcut. New Pins append to the
   * existing order; adding beyond the host limit rejects without mutation.
   * Returns the resulting complete order.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_STATE} Adding would pass the host's limit.
   * @throws {E_NOT_SUPPORTED} The host has no shell.
   */
  setPin(options: SetAutomationShellPinOptions): Promise<readonly AutomationShellPin[]>;
}

// ============================ page tier ============================

/** Fields common to every page action; `page` defaults to the current page. */
export interface PageRef {
  /** Configured page name or live instance id; the current page when absent. */
  page?: string;
}

/** Options of `screenshot`. */
export interface PageScreenshotOptions extends PageRef {
  /**
   * Take the picture while a `<webview>` has not drawn its content yet, showing its
   * placeholder. Without it, the capture waits for every web view, and the call fails
   * when one never draws.
   */
  allowNotReady?: boolean;
}

/** Options of `eval`. */
export interface PageEvalOptions extends PageRef {
  /** JavaScript expression or function body evaluated in the page WebView. */
  script: string;
  /** Milliseconds the script may take. */
  timeoutMs?: number;
}

/** Options of `action`. */
export interface PageActionOptions extends PageRef {
  /** Name of a unary action of the page; stream (generator) actions are refused. */
  name: string;
  /** The action's one JSON argument, passed as is; omit for none. */
  payload?: unknown;
  /**
   * Milliseconds for the page to become ready and the action to settle.
   * @default 5000
   */
  timeoutMs?: number;
}

/** Options of `query`. */
export interface PageQueryOptions extends PageRef {
  /** CSS selector. */
  css: string;
  /** Target the nth match (single-element mode). */
  index?: number;
  /** Return every match as `{ total, items }` instead of a single element. */
  all?: boolean;
  /**
   * Longest text and value returned, in characters.
   * @default 4096
   */
  maxText?: number;
  /** Return untruncated text/value (ignores `maxText`). */
  full?: boolean;
}

/** Selects one element: the nth match of a CSS selector. */
export interface PageSelectorOptions extends PageRef {
  /** CSS selector. */
  css: string;
  /** Target the nth match. */
  index?: number;
}

/** Options of `type`. */
export interface PageTypeOptions extends PageSelectorOptions {
  /** Text to type. */
  text: string;
}

/** Options of `click`. */
export interface PageClickOptions extends PageSelectorOptions {
  /**
   * Dispatch to the element itself, without the in-viewport and hit-test
   * checks; it must still exist and be enabled. For content no scroll can
   * bring under the pointer, such as the lower part of an overflowing sheet.
   */
  force?: boolean;
}

/** Options of `hit`: the match to check, and a point of the page. */
export interface PageHitOptions extends PageSelectorOptions {
  /** Horizontal position, page points. */
  x: number;
  /** Vertical position, page points. */
  y: number;
}

/** What a press at a point reaches. */
export interface PageHit {
  /** The node a finger's down picks there; null over nothing that takes a press. */
  node: {
    /** The node's stable id in the page's tree. */
    identity: string;
    /** Its `data-testid`, when it has one. */
    testId?: string;
    /** Its element tag. */
    tag: string;
  } | null;
  /** The node is the match, or inside it. */
  inside: boolean;
}

/** Options of `settle`: the input count read before the press. */
export interface PageSettleOptions {
  /** The page instance; the current page when absent. */
  page?: string;
  /** `inputSeq()` as read before the press. */
  after: number;
}

/** Options of `fill`. */
export interface PageFillOptions extends PageTypeOptions {
  /** Write without the in-viewport check; see `PageClickOptions.force`. */
  force?: boolean;
}

/** Options of `selectOption`. */
export interface PageSelectOptionOptions extends PageRef {
  /** CSS selector of the `<select>`. */
  css: string;
  /** Option value, else label. */
  value: string;
  /**
   * Which match.
   * @default 0
   */
  index?: number;
}

/** Options of `press`. */
export interface PagePressOptions extends PageRef {
  /** Key name, e.g. `Enter`, `Escape`, `Tab`. */
  key: string;
  /** Focus this CSS selector before pressing; otherwise use the current focus. */
  css?: string;
  /** Target the nth selector match. Requires `css`. */
  index?: number;
}

/** Options of `scroll`. */
export interface PageScrollOptions extends PageRef {
  /** Horizontal delta in CSS pixels. */
  dx?: number;
  /** Vertical delta in CSS pixels (positive scrolls down). */
  dy?: number;
}

/** Options of `scrollTo`. */
export interface PageScrollToOptions extends PageRef {
  /** CSS selector of the element to reveal. */
  css: string;
  /**
   * Which match to reveal; a WebView page reveals only the first.
   * @default 0
   */
  index?: number;
}

/** One node of a page's accessibility tree; states appear only when the node has them. */
export interface PageTreeNode {
  /** ARIA role. */
  role: string;
  /** Accessible name. */
  name: string;
  /** Its `data-testid`. */
  testId?: string;
  /** Left, top, width, height in page logical pixels. */
  bounds: readonly [number, number, number, number];
  /** Present when it is disabled. */
  disabled?: true;
  /** Present when it has focus. */
  focused?: true;
  /** Present when it lies outside the viewport. */
  offscreen?: true;
  /** Checked state of a checkbox, radio or switch. */
  checked?: boolean;
  /** Pressed state of a toggle button. */
  pressed?: boolean;
  /** Selected state of an option or tab. */
  selected?: boolean;
  /** Expanded state of a disclosure. */
  expanded?: boolean;
  /** Present while it is busy. */
  busy?: boolean;
  /** Heading level. */
  level?: number;
  /** The text `aria-describedby` names. */
  description?: string;
  /** Test ids of the mounted nodes `aria-controls` names. */
  controls?: readonly string[];
  /** `'list'` when it offers suggestions in a list. */
  autocomplete?: 'list';
  /** The keyboard an editor asks for, as `getAttribute('inputmode')` reads it; plain text has none. */
  inputmode?: 'numeric' | 'decimal' | 'tel' | 'email' | 'search';
  /** Current value of a control. */
  value?: string | number;
  /** Scroll offset and its maximum along the region's axis. */
  scroll?: readonly [number, number];
  /** Child nodes in reading order. */
  children?: readonly PageTreeNode[];
}

/** `page.tree()`: roots in reading order. */
export interface PageTree {
  /** `'gpu'` on a native View page; absent on a WebView page. */
  renderer?: 'gpu';
  /** Root nodes. */
  nodes: readonly PageTreeNode[];
}

/** `page.uiFrame()`: a GPU page's presentation counters. */
export interface PageUiFrame {
  /** Always `'gpu'`: only a GPU page reports frames. */
  renderer: 'gpu';
  /** How the View core was compiled. */
  profile: 'debug' | 'release';
  /** The page reported on. */
  page: string;
  /** The View commit it presents. */
  commit: number;
  /** Milliseconds since the page opened; `null` until it first presents. */
  firstPresentAt: number | null;
  /** The first present on the device's wall clock (Unix ms, as Logic's `Date.now()`). */
  firstPresentEpochMs: number | null;
  /** `lastPresentAt` on the same wall clock as `firstPresentEpochMs`. */
  lastPresentEpochMs: number | null;
  /** The page clear of system bars and host chrome, in page points, and the floor colour (`#rrggbb`) it shows there when empty. */
  contentArea: {
    /** The area, in page points. */
    area: PageArea;
    /** The floor colour, `#rrggbb`. */
    canvas: string;
  } | null;
  /** Milliseconds since the page opened to its latest present; `null` until it first presents. */
  lastPresentAt: number | null;
  /** Frames presented since the page opened. */
  frames: number;
  /** A shown page still owes a frame (a state write or an environment push not yet drawn). */
  owed: boolean;
  /** Microseconds frames waited for the View worker. */
  workerQueueUs: {
    /** The latest frame's wait. */
    last: number;
    /** The median wait. */
    p50: number;
    /** The longest wait. */
    max: number;
  };
  /** Milliseconds spent evaluating the page's View code per frame. */
  evalMs: {
    /** The latest frame's. */
    last: number;
    /** The longest. */
    max: number;
  };
  /** Bytes the page's decoded images hold. */
  imageCacheBytes: number;
  /** Decoded images the page holds. */
  imageCacheEntries: number;
  /** Bytes the page's live `ImageBitmap`s hold, inside their 256 MiB budget. */
  imageBitmapBytes: number;
  /** The page's WebGPU; `null` when it never requested a device. */
  webgpu: PageWebGpu | null;
  /** Frames in the last second that showed declarative animation values. */
  animationFrames: number;
  /** Frames in the last second that ran `requestAnimationFrame` or canvas `onFrame` callbacks. */
  frameCallbacks: number;
  /** Times the View worker woke for this page. */
  wakeups: number;
  /** How the page came on screen. */
  reveal: {
    /** Reveals that waited for a busy first frame until its deadline. */
    deadlines: number;
    /** Reveals the watchdog forced. */
    watchdogs: number;
    /** Other windows hide the page; it stays live. */
    windowCovered: boolean;
    /** Returns shown under the host's snapshot of the last frame. */
    covers: number;
    /** A snapshot is up now. */
    snapshotShown: boolean;
    /** Milliseconds the last snapshot stayed up. */
    lastCoverMs: number | null;
    /** Times the page showed with no frame of its own. */
    blanks: number;
    /** Milliseconds the last of those lasted. */
    lastBlankMs: number | null;
    /** Why and when, since the page opened, it was last revealed. */
    lastReveal: {
      /** What revealed it. */
      reason: string;
      /** Milliseconds since the page opened. */
      atMs: number;
    } | null;
  };
  /** Frames dropped since the page loaded for finishing past the View budget. */
  budget: {
    /** Frames that finished past the budget. */
    overruns: number;
  };
  /** The frame-statistics HUD is drawn over the page. */
  hud: boolean;
  /** Nodes the presented frame laid out; `null` before the first frame. */
  nodes: number | null;
  /** The host-bar snapshot generation the presented frame draws under its top layer; 0 when none. */
  chromeSnapshot: number;
  /** Frames shown in the last `windowMs`. */
  pacing: PageFramePacing;
  /** The presented frame's composition work; `null` when it drew without composition. */
  composite: PageCompositeStats | null;
  /** Backdrop images filtered so far and those held for later frames; `null` without composition. */
  backdropCache: PageBackdropCache | null;
  /** Median preparation cost of the frames presented in `windowMs`; `null` when none presented. */
  stagesMs: PageStageMedians | null;
  /** The host's latest push or pop slide of this page; `null` before one. */
  transition: PageTransition | null;
  /** The page's primary pointer environment; `null` before the page has one. */
  pointer: 'fine' | 'coarse' | null;
}

/** A host push or pop slide, timed on the same clock as `firstPresentAt`. */
export interface PageTransition {
  /** Whether a page was pushed on or popped off. */
  kind: 'push' | 'pop';
  /** Start to end of the slide; `null` while it runs. */
  durationMs: number | null;
  /** Display frames sampled during the slide, and those where the page had moved. */
  frames: number;
  /** Of those, the frames where the page had moved. */
  movingFrames: number;
  /** Start to the first frame that moved the page; `null` if none did. */
  firstMoveMs: number | null;
  /** Milliseconds from the page opening to the slide's start. */
  atMs: number;
}

/** Per-stage medians, ms, of presented frames: `build` is the presenter's scene encode. */
export interface PageStageMedians {
  /** Frames the medians are over. */
  frames: number;
  /** A frame's whole preparation. */
  total: number;
  /** Running the View. */
  view: number;
  /** Of `view`, evaluating the page's View code. */
  viewEval: number;
  /** Time spent transferring View records, when reported. */
  viewTransfer?: number;
  /** Time spent decoding View records, when reported. */
  viewDecode?: number;
  /** Adjacent presentations within the stage window, grouped by Logic revision.
   * The first sample is excluded. An empty group has no worker p95. */
  byRevision?: {
    /** Frames with a different Logic revision from the preceding presentation. */
    changed: {
      /** Number of frames in this group. */
      frames: number;
      /** 95th percentile of worker time in milliseconds, or `null` for an empty group. */
      workerP95: number | null;
    };
    /** Frames with the same Logic revision as the preceding presentation. */
    repeated: {
      /** Number of frames in this group. */
      frames: number;
      /** 95th percentile of worker time in milliseconds, or `null` for an empty group. */
      workerP95: number | null;
    };
  };
  /** Layout. */
  layout: number;
  /** Text shaping. */
  text: number;
  /** Composing the scene. */
  compose: number;
  /** Encoding the scene. */
  build: number;
  /** View passes per frame. */
  viewPasses: number;
  /** Layout passes per frame. */
  layoutPasses: number;
  /** Scheduling to the worker starting, the worker's whole frame, prepared to vsync, and vsync
   *  to the end of the main thread's present: where a frame's time goes outside its stages. */
  queue: number;
  /** The worker's whole frame. */
  worker: number;
  /** Prepared to vsync. */
  wait: number;
  /** Vsync to the end of the main thread's present. */
  main: number;
}

/** One composited frame's work: counts, device pixels and CPU microseconds. */
export interface PageCompositeStats {
  /** Scene draws, each one renderer pass and one queue submit, and their target pixels. */
  draws: number;
  /** Pixels those draws covered. */
  drawPixels: number;
  /** Building the content scene. */
  contentSceneUs: number;
  /** Building the composite scene. */
  compositeSceneUs: number;
  /** Encoding command buffers. */
  encodeUs: number;
  /** Submitting to the queue. */
  submitUs: number;
  /** Queue submits besides the draws': clears, copies, saturation. */
  submits: number;
  /** Clears submitted. */
  clears: number;
  /** Copies submitted. */
  copies: number;
  /** Pixels those copies moved. */
  copyPixels: number;
  /** Backdrops served from the cache. */
  backdropHits: number;
  /** Backdrops captured anew. */
  backdropMisses: number;
  /** Pixels missed backdrops captured, and blurred at the filter's resolution. */
  capturePixels: number;
  /** Pixels blurred at the filter's resolution. */
  filterPixels: number;
  /** Nested groups the texture budget drew flattened; nonzero is a visual downgrade. */
  flattened: number;
}

/** Filtered backdrop images of a GPU page. */
/** A GPU page's WebGPU, from its first `requestDevice` on. */
export interface PageWebGpu {
  /** Live devices. */
  devices: number;
  /** Bytes the devices' live buffers and textures hold. */
  allocatedBytes: number;
  /** Devices the page heard as lost since it opened; its own `destroy()` is not a loss. */
  lostTotal: number;
  /** Each canvas that presented. */
  canvases: readonly PageWebGpuCanvas[];
}

/** A canvas that presented, and how often. */
export interface PageWebGpuCanvas {
  /** Its `data-testid`, else its `aria-label`, else `null`. */
  name: string | null;
  /** Frames it presented in the window. */
  frames: number;
}

/** Backdrop filtering work and the images it keeps. */
export interface PageBackdropCache {
  /** Backdrop images filtered so far. */
  filtered: number;
  /** Images held for later frames. */
  cached: number;
  /** Bytes those images hold. */
  cachedBytes: number;
}

/** Nearest-rank percentiles, in ms. */
export interface PagePercentiles {
  /** The median. */
  p50: number;
  /** The 95th percentile. */
  p95: number;
  /** The 99th percentile. */
  p99: number;
  /** The largest sample. */
  max: number;
}

/** A box in page points. */
export interface PageArea {
  /** Left edge. */
  left: number;
  /** Top edge. */
  top: number;
  /** Width. */
  width: number;
  /** Height. */
  height: number;
}

/**
 * Frames a GPU page showed in a window. A frame time is the gap between two frames shown back to
 * back; a frame after idle has none. `dropped` counts skipped display refreshes, `jank` frame
 * times over twice the refresh interval, `late` frames shown after the refresh they were meant
 * for. `null` where the window holds no sample.
 */
export interface PageFramePacing {
  /** Milliseconds the window reaches back. */
  windowMs: number;
  /** Frames shown in the window. */
  frames: number;
  /** Frame times in the window. */
  samples: number;
  /** The display's refresh interval. */
  refreshMs: number | null;
  /** Frame times. */
  frameTimeMs: PagePercentiles | null;
  /** Derived from the frame times. */
  fps: number | null;
  /** Display refreshes skipped. */
  dropped: number;
  /** Frame times over twice the refresh interval. */
  jank: number;
  /** Frames shown after the refresh they were meant for. */
  late: number;
  /** View worker time per frame: View, layout, encode and submit. */
  cpuMs: PagePercentiles | null;
  /** Scheduling a frame to the worker starting it. */
  queueMs: PagePercentiles | null;
  /** `null` where the backend reports no GPU time. */
  gpuMs: PagePercentiles | null;
  /** Pointer, wheel and key input until the frame showing it. */
  inputToPresent: {
    /** Inputs measured. */
    count: number;
    /** The latest one's latency. */
    lastMs: number | null;
    /** Their latencies. */
    ms: PagePercentiles | null;
  };
  /** The latest reveal's wait for a frame; 0 when its frame was already on the surface. */
  firstPresentMs: number | null;
  /** `frame` when the reveal waited for a new frame, `current` when the one on the surface served. */
  firstPresentReason: 'frame' | 'current' | null;
  /** Reveals in the window. */
  reveals: number;
  /** Each reveal's wait for a frame, over the window. */
  revealMs: PagePercentiles | null;
}

/** `page.uiFrame()` options. */
export interface PageFrameOptions extends PageRef {
  /**
   * Milliseconds `pacing` reaches back.
   * @default 5000
   */
  windowMs?: number;
}

/**
 * Raw `page.waitFor` states check the first match of `css`:
 * - `attached`: at least one match.
 * - `detached`: no match (also while the page is not yet active).
 * - `visible`: the first match is rendered (a non-empty box, not
 *   `display:none` or `visibility:hidden`, at any opacity), in the viewport or
 *   scrolled out of it.
 * - `hidden`: the first match exists and is not rendered; no match does not
 *   satisfy it (wait for `detached`).
 * - `enabled` / `editable`: the first match exists and is enabled / editable.
 * `@lingxia/test` locators apply stricter, uniqueness-aware states.
 */
export type PageWaitState =
  | 'attached'
  | 'detached'
  | 'visible'
  | 'hidden'
  | 'enabled'
  | 'editable';

/** Options of `waitFor`. */
export interface PageWaitForOptions extends PageRef {
  /** CSS selector. */
  css: string;
  /**
   * Condition to await.
   * @default 'visible'
   */
  state?: PageWaitState;
  /**
   * Milliseconds to wait, at most 60000.
   * @default 30000
   */
  timeoutMs?: number;
}

/**
 * An element's viewport rectangle (viewport-relative CSS pixels).
 *  Windows LingXia WebViews use a 1:1 CSS-to-child-window rasterization scale,
 *  so combine this with that WebView's desktop bounds without multiplying by
 *  `DesktopWindowInfo.scale`.
 */
export interface ElementRect {
  /** Left edge. */
  left: number;
  /** Top edge. */
  top: number;
  /** Width. */
  width: number;
  /** Height. */
  height: number;
  /** Right edge. */
  right: number;
  /** Bottom edge. */
  bottom: number;
  /** Horizontal centre. */
  centerX: number;
  /** Vertical centre. */
  centerY: number;
  /** The viewport's width. */
  viewportWidth: number;
  /** The viewport's height. */
  viewportHeight: number;
}

/** A matched element. Uses JavaScript field names. */
export interface PageElement {
  /** Always `true` for a match. */
  exists: true;
  /** `gpu` on a native View page; absent on a WebView page. */
  renderer?: 'gpu';
  /** Its position among the selector's matches. */
  index: number;
  /** Total number of matches for the selector. */
  total: number;
  /** Tag name, lowercase. */
  tag: string;
  /** `<input>` type, else null. */
  type: string | null;
  /** Its `id`, else null. */
  id: string | null;
  /** Its `name`, else null. */
  name: string | null;
  /** Its ARIA role, else null. */
  role: string | null;
  /** Its `aria-label`, else null. */
  ariaLabel: string | null;
  /** Its `placeholder`, else null. */
  placeholder: string | null;
  /**
   * Rendered: a non-empty box that is not `display:none` or
   * `visibility:hidden`, at any opacity, wherever it is scrolled.
   */
  visible: boolean;
  /** Rendered and intersecting the viewport. */
  inViewport: boolean;
  /** As drawn, 0 to 1: its own, its ancestors' and a running transition's opacity multiplied. */
  opacity: number;
  /** Neither disabled nor inside a disabled control. */
  enabled: boolean;
  /** Takes typed text. */
  editable: boolean;
  /** Its text, cut to `maxText`. */
  text: string;
  /** `text` was cut. */
  textTruncated: boolean;
  /** Its form value, cut to `maxText`; null for an element without one. */
  value: string | null;
  /** `value` was cut. */
  valueTruncated: boolean;
  /** Its box in the viewport. */
  rect: ElementRect;
  /** On a GPU page: the part of `rect` a finger reaches, past scroll clips and host bars; null when none. */
  visibleRect?: PageArea | null;
  /** On a GPU page: the box a finger reaches when nothing else lies under it. A control smaller than the platform's touch target is grown to it around its centre; the drawn box otherwise, and for a mouse. */
  targetRect?: PageArea;
  /** On a GPU page: a focused editor's selection as `[start, end]` offsets into its value, equal at a caret, or a selectable text's selected range; null or absent otherwise. */
  selection?: readonly [number, number] | null;
}

/** Returned when no element matches (single-element mode). */
export interface PageElementMiss {
  /** Always `false` for a miss. */
  exists: false;
  /** The match position asked for. */
  index: number;
  /** Matches the selector has. */
  total: number;
  /** Always `false` for a miss. */
  visible: false;
  /** Always `false` for a miss. */
  inViewport: false;
  /** Always `false` for a miss. */
  enabled: false;
  /** Always `false` for a miss. */
  editable: false;
}

/** One element, or the miss when none matches. */
export type PageQueryResult = PageElement | PageElementMiss;

/** Returned by `query` when `all: true`. */
export interface PageQueryAll {
  /** Matches the selector has. */
  total: number;
  /** Every match, in document order. */
  items: readonly PageElement[];
}

/** A PNG picture. */
export interface Screenshot {
  /** Always `'png'`. */
  format: 'png';
  /** Base64-encoded PNG bytes. */
  base64: string;
  /** Width in pixels. */
  width: number;
  /** Height in pixels. */
  height: number;
}

/** `page.environment()`: the pin in force and what a visual baseline records. */
export interface PageTestEnvironment {
  /** Pinned appearance; `null` follows the device. */
  appearance: "light" | "dark" | null;
  /** Motion is stilled: reduced motion on, caret steady. */
  still: boolean;
  /** Pinned contrast; `null` follows the device. */
  contrast: "standard" | "high" | null;
  /** The pinned clock, epoch ms; `null`: the wall clock (or, with `still`, stopped where it was). */
  now: number | null;
  /** The platform's text-size curve, `[authored, rendered]` rows; `null` at the default size. */
  textScale: ReadonlyArray<readonly [number, number]> | null;
  /** The page's `env.language`. */
  language: string | null;
  /** The theme's fonts for `sans`, `serif` and `mono`: files by content, a family, or `null` for the system's; `null` with none. */
  fonts: ReadonlyArray<readonly string[] | string | null> | null;
  /** What glass is held to; `null`: the device's choice. */
  glass: "solid" | "glass" | null;
}

/** Model state of the window feedback overlay (`toast`, `dialog`, `blocksInput`, `focused`). */
export interface FeedbackState {
  /** The toast showing, or `null`. */
  toast: {
    /** Changes with each toast shown. */
    key: number;
    /** Its text. */
    title: string;
    /** It blocks taps on the page. */
    modal: boolean;
    /** Its tone. */
    tone: 'neutral' | 'success' | 'danger';
    /** Shown with a spinner. */
    loading: boolean;
    /** Where it shows. */
    position: 'top' | 'center' | 'bottom';
  } | null;
  /** The open dialog's model, or `null`. */
  dialog: Record<string, unknown> | null;
  /** True while a dialog or `modal` toast blocks taps on the page below. */
  blocksInput: boolean;
  /** True while a dialog holds window keyboard focus. */
  focused: boolean;
}

/**
 * The window feedback layer: toasts and dialogs drawn over every page. With
 * no layer open a query matches nothing; other calls reject `E_PAGE_NOT_READY`.
 */
export type FeedbackDriver = Pick<PageDriver, "query" | "click" | "dblclick" | "hit" | "inputSeq" | "settle" | "blur" | "semanticAction" | "type" | "fill" | "press" | "selectOption" | "scrollTo" | "tree" | "uiFrame" | "screenshot"> & {
  /** Read the feedback layer's model state (`toast`, `dialog`, `blocksInput`, `focused`). */
  state(): Promise<FeedbackState>;
};

/** System UI dialog kinds whose platform edge can be answered in dev test builds. */
export type SystemDialogKind =
  | 'pick.file'
  | 'pick.file.readwrite'
  | 'pick.saveFile'
  | 'openFile'
  | 'pick.media'
  | 'pick.capture'
  | 'pick.code'
  | 'share'
  | 'openExternal';

/** Booked answer for a system UI dialog (`t.app.system.answer`). */
export interface SystemDialogAnswer {
  /** Files a picker answers with. */
  files?: readonly string[];
  /** The person cancels. */
  cancel?: boolean;
  /** The platform denies access. */
  denied?: boolean;
  /** The pick passes the limit the app set. */
  overLimit?: boolean;
  /** Text a code scanner answers with. */
  text?: string;
  /** Inline fixture payload for pickers (`'empty'` stages a 0-byte temp file). */
  data?: 'empty';
}

/** A fixture file the system pickers list (`t.app.system.documents.create`). Plain and frozen; the dev session mints `id`. */
export interface SystemDocument {
  /** The dev session's id for it, valid only in the test that created it. */
  readonly id: string;
  /** Its file name, as the picker lists it. */
  readonly name: string;
}

/** Fixture documents the system pickers list; each is removed when the test that created it ends. */
export interface SystemDocuments {
  /**
   * Create a document holding `text`, named `name` (one path component).
   * @throws {E_INVALID_ARG} `name` is not one safe path component, or `text` is over 1 MiB.
   * @throws {E_INVALID_STATE} Outside a test that declares `requires: { systemDialogs: true }`.
   * @throws {E_NOT_SUPPORTED} This platform has no fixture documents for its pickers.
   */
  create(name: string, text: string): Promise<SystemDocument>;
  /**
   * Replace the document's text.
   * @throws {E_INVALID_STATE} The document was not created by this test.
   */
  write(doc: SystemDocument, text: string): Promise<void>;
  /**
   * Remove the document now rather than at the test's end.
   * @throws {E_INVALID_STATE} The document was not created by this test.
   */
  remove(doc: SystemDocument): Promise<void>;
}

/** Normalized native request captured right before presenting a system UI dialog. */
export interface RecordedSystemRequest {
  /** The dialog kind. */
  kind: SystemDialogKind | (string & {});
  /** The platform that recorded it. */
  platform: string;
  /** The request as the native side received it. */
  request: Record<string, unknown>;
}

/** Dev-only platform-edge system dialog booking & request inspection (`t.app.system`). */
export interface SystemDialogDriver {
  /**
   * Show the app's next save dialog and have the dev session's operator answer it on screen:
   * save under the app's suggested name (`{}`), under `files[0]`, or cancel. Inside a test that
   * declares `requires: { systemDialogs: true }`.
   * @throws {E_INVALID_ARG} A name that is not one safe path component, or more than one file.
   * @throws {E_INVALID_STATE} The test does not declare `requires: { systemDialogs: true }`, or has ended.
   * @throws {E_NOT_SUPPORTED} This platform cannot show this answer.
   */
  answer(kind: 'pick.saveFile', answer: { files?: readonly [string] } | { cancel: true }, options: { shown: true }): Promise<void>;
  /**
   * Show the app's next read-write pick and have the operator choose a fixture document, or cancel.
   * @throws {E_INVALID_ARG} A path where a `SystemDocument` belongs.
   * @throws {E_INVALID_STATE} The document is not this test's, or the test lacks `requires: { systemDialogs: true }`.
   * @throws {E_NOT_SUPPORTED} This platform cannot show this answer.
   */
  answer(kind: 'pick.file.readwrite', answer: { files: readonly [SystemDocument] } | { cancel: true }, options: { shown: true }): Promise<void>;
  /**
   * Book the answer the next `kind` dialog gets, at the platform edge: no dialog appears.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `automation` privilege.
   * @throws {E_INVALID_ARG} A `SystemDocument` in a booked answer, or an unknown field.
   * @throws {E_NOT_SUPPORTED} The host was built without dev dialog booking.
   */
  answer(kind: SystemDialogKind, answer: SystemDialogAnswer, options?: { shown?: false }): Promise<void>;
  /**
   * Requests recorded so far, of `kind` or every kind; `clear` empties the record.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `automation` privilege.
   * @throws {E_NOT_SUPPORTED} The host was built without dev dialog booking.
   */
  requests(kind?: SystemDialogKind, options?: { clear?: boolean }): Promise<RecordedSystemRequest[]>;
  /**
   * Drop this test's booked answers and recorded requests.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `automation` privilege.
   * @throws {E_NOT_SUPPORTED} The host was built without dev dialog booking.
   */
  clear(): Promise<void>;
  /** Fixture documents for shown picks. */
  readonly documents: SystemDocuments;
}

/** Options of `semanticAction`. */
export interface PageSemanticActionOptions extends PageClickOptions {
  /** The action: an `aria-actions` control's name, `increment`, `decrement` or `dismiss`. */
  name: string;
}

/** Options of `hud`. */
export interface PageHudOptions extends PageRef {
  /** `true` to draw the HUD, `false` to stop. */
  on: boolean;
}

/** Options of `loseDevice`. */
export interface PageLoseDeviceOptions extends PageRef {
  /** The canvas whose device is lost; every device of the page when left out. */
  css?: string;
  /** Its position among the selector's matches. */
  index?: number;
}

/** What `loseDevice` lost. */
export interface PageLostDevices {
  /** Devices lost. */
  devices: number;
  /** Each ended canvas's `data-testid`, else its `aria-label`, else `null`. */
  canvases: readonly (string | null)[];
}

/** Options of `refuseWebGPU`. */
export interface PageRefuseWebGPUOptions {
  /** `'adapter'`: `requestAdapter()` resolves null; `'device'`: `requestDevice()` rejects; left out lifts it. */
  refuse?: "adapter" | "device";
}

/** What `hud` left in force. */
export interface PageHudState {
  /** The HUD is drawn. */
  hud: boolean;
}

/** Options of `environment` that pin the page. */
export interface PageEnvironmentPin extends PageRef {
  /** Appearance to draw in. */
  appearance?: "light" | "dark";
  /** Still motion: reduced motion on, caret steady. */
  still?: boolean;
  /** Text size, as a multiple of the default. */
  textScale?: number;
  /** Contrast to draw in. */
  contrast?: "standard" | "high";
  /** Clock to show, epoch ms. */
  now?: number;
  /** What the page's and its tab bar's glass is drawn as, whatever the device would choose. A theme's `solid`, accessibility, a page too large for glass and the CPU renderer still draw it solid. Dev builds only. */
  glass?: "solid" | "glass";
}

/** Options of `environment`: a pin, `{ clear: true }` to lift it, or `{ read: true }` to read it. */
export type PageEnvironmentOptions =
  | PageEnvironmentPin
  | (PageRef & {
    /** Lift the pin. */
    clear: true;
  })
  | (PageRef & {
    /** Read the pin with the page's text scale and language. */
    read: true;
  });

/** Options of `pinState`. */
export interface PagePinStateOptions extends PageRef {
  /** CSS selector. */
  css: string;
  /** Which match. */
  index?: number;
  /** `true` to hold it hovered, `false` to lift it. */
  hover: boolean;
}

/** Options of `advanceMotion`: milliseconds to move the animation clock by, or `{ clear: true }`. */
export type PageAdvanceMotionOptions = (PageRef & {
  /** Milliseconds to advance by. */
  ms: number;
}) | (PageRef & {
  /** Back to real time. */
  clear: true;
});

/** Options of `advanceFrames`. */
export interface PageAdvanceFramesOptions extends PageRef {
  /** Canvas frames to run, 1 to 600. */
  frames: number;
  /** Milliseconds between them, 0 to 1000. */
  deltaMs: number;
}

/** Options of `advanceTime`. */
export interface PageAdvanceTimeOptions extends PageRef {
  /** Milliseconds to move by. */
  ms: number;
}

/**
 * Element-level automation of the selected lxapp's pages. Every call needs
 * the `automation` privilege for the caller's own lxapp and `host` for another
 * (`E_AUTOMATION_PRIVILEGE`), and rejects with `E_PAGE_NOT_ACTIVE` when
 * `page` is not open.
 */
export interface PageDriver {
  /**
   * Evaluate in the page WebView. T describes the expected JSON result; it is not runtime validation.
   * @throws {E_EVAL_SCRIPT} The script threw.
   * @throws {E_TIMEOUT} It did not settle within `timeoutMs`: `reason` `'evalTimedOut'`.
   * @throws {E_PAGE_NOT_READY} The page has no WebView yet.
   */
  eval<T = unknown>(options: PageEvalOptions): Promise<T>;
  /**
   * Invoke a page action as the View would and resolve to its JSON result.
   * Waits for the page's runtime within `timeoutMs`. A rejection keeps the
   * action's own `code` and message (`data.cause` has what it rejected with).
   * @throws {E_PAGE_NOT_READY} The page never loaded its actions.
   * @throws {E_TIMEOUT} The action did not settle in time.
   * @throws {E_PAGE_ACTION} The action rejected without a code of its own.
   */
  action<T = unknown>(options: PageActionOptions): Promise<T>;
  /**
   * Query one element's info.
   * @throws {E_SELECTOR_UNSUPPORTED} A GPU page cannot answer this selector form.
   * @throws {E_PAGE_NOT_READY} The page has nothing to query yet.
   */
  query(options: PageQueryOptions & {
    /** Off: one element. */
    all?: false;
  }): Promise<PageQueryResult>;
  /**
   * Query every matching element.
   * @throws {E_SELECTOR_UNSUPPORTED} A GPU page cannot answer this selector form.
   * @throws {E_PAGE_NOT_READY} The page has nothing to query yet.
   */
  query(options: PageQueryOptions & {
    /** Every match. */
    all: true;
  }): Promise<PageQueryAll>;
  /**
   * Query one element, or every match with `all: true`.
   * @throws {E_SELECTOR_UNSUPPORTED} A GPU page cannot answer this selector form.
   * @throws {E_PAGE_NOT_READY} The page has nothing to query yet.
   */
  query(options: PageQueryOptions): Promise<PageQueryResult | PageQueryAll>;
  /**
   * Single dispatch; test locators provide actionability waiting.
   * @throws {E_NOT_FOUND} Nothing matches `css`: `reason` `'elementNotFound'`.
   * @throws {E_ELEMENT_NOT_INTERACTABLE} The match is disabled, off screen or covered.
   * @throws {E_ACT_DROPPED} A GPU page dropped it: the control went away first.
   */
  click(options: PageClickOptions): Promise<void>;
  /**
   * Double-click: on text and editors, select the word at the element's center.
   * @throws {E_NOT_FOUND} Nothing matches `css`: `reason` `'elementNotFound'`.
   * @throws {E_ELEMENT_NOT_INTERACTABLE} The match is disabled, off screen or covered.
   */
  dblclick(options: PageClickOptions): Promise<void>;
  /**
   * What a press at a page point reaches on a GPU page: the node a finger's down picks
   * there, and whether it is the match or inside it.
   * @throws {E_NOT_FOUND} Nothing matches `css`: `reason` `'elementNotFound'`.
   * @throws {E_NOT_SUPPORTED} A WebView page: its check is a DOM hit test.
   */
  hit(options: PageHitOptions): Promise<PageHit>;
  /**
   * How many pointer inputs a GPU page has accepted. A real press reads it before it taps,
   * then waits on `settle`.
   * @throws {E_NOT_SUPPORTED} A WebView page.
   */
  inputSeq(options?: {
    /** The page instance; the current page when absent. */
    page?: string;
  }): Promise<number>;
  /**
   * Waits for the press past `after` to end and its effects to commit. A release
   * taken by another view holds the page for at most 300 ms.
   * @throws {E_TIMEOUT} No input reached the page, or it did not settle.
   * @throws {E_NOT_SUPPORTED} A WebView page.
   */
  settle(options: PageSettleOptions): Promise<void>;
  /**
   * Take keyboard focus from the element when it holds it; an editor hears its blur.
   * @throws {E_NOT_FOUND} Nothing matches `css`: `reason` `'elementNotFound'`.
   */
  blur(options: PageSelectorOptions): Promise<void>;
  /**
   * A semantic action by name, as assistive tech performs it (GPU pages).
   * @throws {E_NOT_FOUND} Nothing matches `css`: `reason` `'elementNotFound'`.
   * @throws {E_NOT_SUPPORTED} A WebView page, or a control without that action.
   */
  semanticAction(options: PageSemanticActionOptions): Promise<void>;
  /**
   * Type text into an element without clearing existing content.
   * @throws {E_NOT_FOUND} Nothing matches `css`: `reason` `'elementNotFound'`.
   * @throws {E_ELEMENT_NOT_INTERACTABLE} The match is disabled or takes no text.
   */
  type(options: PageTypeOptions): Promise<void>;
  /**
   * Replace an element's current value.
   * @throws {E_NOT_FOUND} Nothing matches `css`: `reason` `'elementNotFound'`.
   * @throws {E_ELEMENT_NOT_INTERACTABLE} The match is disabled or takes no text.
   */
  fill(options: PageFillOptions): Promise<void>;
  /**
   * Press a key on the focused element, or on `css` after focusing it.
   * @throws {E_NOT_FOUND} Nothing matches `css`: `reason` `'elementNotFound'`.
   * @throws {E_NOT_SUPPORTED} The key has no meaning on a GPU page.
   */
  press(options: PagePressOptions): Promise<void>;
  /**
   * Scroll the first matching element into view.
   * @throws {E_NOT_FOUND} Nothing matches `css`: `reason` `'elementNotFound'`.
   */
  scrollTo(options: PageScrollToOptions): Promise<void>;
  /**
   * Choose a `<select>` option by value, else by label, as the user would.
   * @throws {E_NOT_FOUND} Nothing matches `css`: `reason` `'elementNotFound'`.
   * @throws {E_ELEMENT_NOT_INTERACTABLE} The `<select>` is disabled, or has no such option.
   */
  selectOption(options: PageSelectOptionOptions): Promise<void>;
  /**
   * Scroll the page DOM by a pixel delta (nearest scrollable container).
   * @throws {E_PAGE_NOT_READY} The page has nothing to scroll yet.
   */
  scroll(options?: PageScrollOptions): Promise<void>;
  /**
   * Poll until the selector reaches `state`, else reject on timeout.
   * @throws {E_TIMEOUT} `state` was not reached in `timeoutMs`: `reason` `'automationWaitTimedOut'`.
   */
  waitFor(options: PageWaitForOptions): Promise<void>;
  /**
   * Picture the page as a PNG.
   * @throws {E_PAGE_NOT_READY} The page has not drawn yet.
   * @throws {E_INVALID_STATE} A `<webview>` never drew and `allowNotReady` is off: `reason` `'webviewNotReady'`.
   */
  screenshot(options?: PageScreenshotOptions): Promise<Screenshot>;
  /**
   * The page's accessibility tree: role, name, test id, state and bounds in reading order.
   * @throws {E_PAGE_NOT_READY} The page has nothing to read yet.
   */
  tree(options?: PageRef): Promise<PageTree>;
  /**
   * A GPU page's presentation counters.
   * @throws {E_NOT_SUPPORTED} A WebView page.
   */
  uiFrame(options?: PageFrameOptions): Promise<PageUiFrame>;
  /**
   * Draw the renderer's frame-statistics HUD over a GPU page, or stop.
   * @throws {E_NOT_SUPPORTED} A WebView page.
   */
  hud(options: PageHudOptions): Promise<PageHudState>;
  /**
   * Lose a GPU page's WebGPU devices as a driver loss would, or only the one the `css` canvas
   * draws with; that ends every canvas on the device, and each reopens when the page next shows.
   * @throws {E_NOT_SUPPORTED} A WebView page.
   * @throws {E_INVALID_ARG} `css` matches no WebGPU canvas.
   */
  loseDevice(options?: PageLoseDeviceOptions): Promise<PageLostDevices>;
  /**
   * Refuse WebGPU to every page for this test run, pages opened later included; the
   * attempt's end and the run's end lift it. Only inside a host automation run.
   * @throws {E_INVALID_ARG} `refuse` is neither `'adapter'` nor `'device'`.
   * @throws {E_INVALID_STATE} Another automation run refuses it.
   */
  refuseWebGPU(options?: PageRefuseWebGPUOptions): Promise<null>;
  /**
   * Pin a GPU page's appearance and still its motion (reduced motion on, caret steady)
   * for this test run, or `clear`; device settings are untouched. The attempt's
   * end and the run's end clear it. Only inside a host automation run, except `{ read: true }`.
   * @throws {E_NOT_SUPPORTED} A WebView page.
   * @throws {E_INVALID_STATE} A pin or `clear` outside a host automation run: `reason` `'hostRunRequired'`; or another automation run holds the pin.
   */
  environment(options: PageEnvironmentOptions): Promise<PageTestEnvironment>;
  /**
   * Hold the `index`th match of `css` on a GPU page hovered, as a resting pointer would (its
   * `hover:` look, an `interestFor` hint after the usual rest), or lift it with `hover: false`.
   * The attempt's end and the run's end lift it. Only inside a host automation run.
   * @throws {E_NOT_FOUND} Nothing matches `css`: `reason` `'elementNotFound'`.
   * @throws {E_NOT_SUPPORTED} A WebView page, or a host built without pointer pinning.
   */
  pinState(options: PagePinStateOptions): Promise<void>;
  /**
   * Freeze and advance the GPU page's animation clock by `ms`, or restore real time (`clear: true`).
   * @throws {E_NOT_SUPPORTED} A WebView page.
   */
  advanceMotion(options: PageAdvanceMotionOptions): Promise<void>;
  /**
   * On a still GPU page, run `frames` canvas frames `deltaMs` apart; resolves once the last presented.
   * @throws {E_NOT_SUPPORTED} A WebView page.
   * @throws {E_INVALID_ARG} `frames` or `deltaMs` is out of range.
   * @throws {E_INVALID_STATE} Outside a host automation run: `reason` `'hostRunRequired'`.
   */
  advanceFrames(options: PageAdvanceFramesOptions): Promise<void>;
  /**
   * On a still GPU page, move its timers, clock and `closeAfterMs` countdowns by `ms`; resolves once the last timer's frame presented.
   * @throws {E_NOT_SUPPORTED} A WebView page.
   * @throws {E_INVALID_STATE} Outside a host automation run: `reason` `'hostRunRequired'`.
   */
  advanceTime(options: PageAdvanceTimeOptions): Promise<void>;
  /** App-window pointer input at page coordinates (`lxdev host pointer`). */
  readonly pointer: PagePointer;
  /** App-window keyboard input (`lxdev host key`). */
  readonly key: PageKey;
  /** Real pointer gestures through the host input path (`lxdev host gesture`). */
  readonly gesture: PageGesture;
}

// ============================ nav tier ============================

/**
 * When a nav action resolves. `'commit'` (default) resolves once the page
 * stack changed, before the landed page is ready. `'ready'` also waits for its
 * `onReady` and rejects if the page is disposed or replaced first (e.g. by the
 * app's own `lx.nav.reset`); it is available only in a host automation run
 * ({@link NavDriver}), since app Logic awaiting its own `onReady` would
 * deadlock. The `@lingxia/test` fixture's `t.app.nav` defaults to `'ready'`.
 */
export type NavWaitUntil = 'commit' | 'ready';

/** Nav wait options available to app Logic: only `'commit'`. */
export interface LogicNavWaitOptions {
  /** When the call resolves; only `'commit'` from app Logic. */
  waitUntil?: 'commit';
}

/** Nav wait options of a host automation run. */
export interface NavWaitOptions {
  /** When the call resolves. */
  waitUntil?: NavWaitUntil;
  /**
   * Milliseconds `waitUntil: 'ready'` waits, at most 60000.
   * @default 15000
   */
  timeoutMs?: number;
}

/** A navigation bar button `nav.press` can press. */
export type NavButton = 'back' | 'home';

/** A configured page (from lxapp.json) with its params, or a tab. */
export type NavDriverTarget =
  | {
    /** Configured page name. */
    page: string;
    /** Its query params. */
    params?: Record<string, unknown>;
  }
  | {
    /** Tab bar page name. */
    tab: string;
  };

/** `replace: true` replaces the current page; a tab cannot replace one. */
export interface LogicNavGoOptions extends LogicNavWaitOptions {
  /** Replace the current page instead of pushing. */
  replace?: boolean;
}
/** Options of a host run's `nav.go`. */
export interface NavGoOptions extends NavWaitOptions {
  /** Replace the current page instead of pushing. */
  replace?: boolean;
}

/** A page's runtime position. */
export interface PageInfo {
  /** Page path. */
  path: string;
  /** Configured page name, if the path maps to one. */
  name: string | null;
  /**
   * The page instance. Navigation that replaces a page (even with the same
   * path) gives it a new id. `null` when no live instance backs a stack
   * entry.
   */
  instanceId: string | null;
  /** It is the current page. */
  current: boolean;
  /** It holds a place in the page stack. */
  inStack: boolean;
  /** Whether the page has dispatched `onReady` (what `waitUntil: 'ready'` awaits). */
  ready: boolean;
  /** Whether the page currently has an attached WebView; precedes `ready`. */
  webviewAttached: boolean;
}

/**
 * Page-stack navigation for the selected lxapp, as app Logic sees it, with
 * the `lx.nav` verbs: `go` pushes, replaces or switches tabs, `reset` starts
 * a new stack, `back` pops; `current`/`stack` read. Unlike `lx.nav`,
 * this returns the landed page. It resolves once the stack changed, before the
 * destination is ready.
 */
export interface LogicNavDriver {
  /**
   * Open `target`: push a page, replace the current one, or switch to a tab. Resolves with the landed page.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the privilege the target lxapp needs.
   * @throws {E_NOT_FOUND} `target` names no configured page or tab: `reason` `'pageNotFound'`.
   * @throws {E_INVALID_ARG} `target` is not `{ page, params? }` or `{ tab, params? }`, or a tab would replace a page.
   * @throws {E_INVALID_STATE} The lxapp refused the navigation.
   */
  go(target: NavDriverTarget, options?: LogicNavGoOptions): Promise<PageInfo>;
  /**
   * Unload every page (cached tab pages included) and open a fresh instance of the target.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the privilege the target lxapp needs.
   * @throws {E_NOT_FOUND} `target` names no configured page or tab: `reason` `'pageNotFound'`.
   * @throws {E_INVALID_ARG} `target` is not `{ page, params? }` or `{ tab, params? }`, or a tab would replace a page.
   * @throws {E_INVALID_STATE} The lxapp refused the navigation.
   */
  reset(target: NavDriverTarget, options?: LogicNavWaitOptions): Promise<PageInfo>;
  /**
   * Pop `n` pages programmatically, as `lx.nav.back(n)`; a leave guard is not asked.
   * @default 1
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the privilege the target lxapp needs.
   * @throws {E_INVALID_STATE} The lxapp refused the navigation, or it is at the root of the home lxapp.
   */
  back(n?: number, options?: LogicNavWaitOptions): Promise<PageInfo>;
  /**
   * Press a navigation bar button as the user does. A page holding the leave
   * guard stays and is asked, so this resolves to the same page.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the privilege the target lxapp needs.
   * @throws {E_INVALID_ARG} `button` is not `back` or `home`.
   */
  press(button: NavButton, options?: LogicNavWaitOptions): Promise<PageInfo>;
  /**
   * The current page.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the privilege the target lxapp needs.
   * @throws {E_PAGE_NOT_READY} No page is open yet.
   */
  current(): Promise<PageInfo>;
  /**
   * Status of a configured page by name; omit `page` for the current page.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the privilege the target lxapp needs.
   * @throws {E_PAGE_NOT_ACTIVE} `page` is not open.
   */
  info(options?: PageRef): Promise<PageInfo>;
  /**
   * The page stack, root first.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the privilege the target lxapp needs.
   */
  stack(): Promise<readonly PageInfo[]>;
}

/**
 * Page-stack navigation in a host automation run. Same verbs as
 * {@link LogicNavDriver}; pass `waitUntil: 'ready'` to also wait for the
 * landed page's `onReady`.
 */
export interface NavDriver extends LogicNavDriver {
  /**
   * Open `target`; `waitUntil: 'ready'` also waits for the landed page's `onReady`.
   * @throws {E_TIMEOUT} `onReady` did not come within `timeoutMs`: `reason` `'automationWaitTimedOut'`.
   * @throws {E_PAGE_NOT_ACTIVE} The landed page was disposed or replaced before it was ready.
   */
  go(target: NavDriverTarget, options?: NavGoOptions): Promise<PageInfo>;
  /**
   * Start a new stack at `target`; `waitUntil: 'ready'` also waits for its `onReady`.
   * @throws {E_TIMEOUT} `onReady` did not come within `timeoutMs`: `reason` `'automationWaitTimedOut'`.
   * @throws {E_PAGE_NOT_ACTIVE} The landed page was disposed or replaced before it was ready.
   */
  reset(target: NavDriverTarget, options?: NavWaitOptions): Promise<PageInfo>;
  /**
   * Pop `n` pages; `waitUntil: 'ready'` also waits for the landed page's `onReady`.
   * @default 1
   * @throws {E_TIMEOUT} `onReady` did not come within `timeoutMs`: `reason` `'automationWaitTimedOut'`.
   */
  back(n?: number, options?: NavWaitOptions): Promise<PageInfo>;
  /**
   * Press a navigation bar button; `waitUntil: 'ready'` also waits for the landed page's `onReady`.
   * @throws {E_TIMEOUT} `onReady` did not come within `timeoutMs`: `reason` `'automationWaitTimedOut'`.
   */
  press(button: NavButton, options?: NavWaitOptions): Promise<PageInfo>;
}

// ============================ lxapp driver ============================

/** The lxapp in front and its page. */
export interface LxAppSummary {
  /** Its id. */
  appId: string;
  /** Its current page path, or `null` before one opens. */
  currentPage: string | null;
}

/** A page `lxapp.json` declares. */
export interface LxAppPageConfig {
  /** Configured page name. */
  name: string;
  /** Page path. */
  path: string;
}

/**
 * Envelope `eval` resolves to with `captureCalls: true`.
 *
 * For the test runner's report; the `@lingxia/test` fixture
 * unwraps it, and tests never see it.
 */
export interface LxAppEvalTrace<T = unknown> {
  /** Marks the envelope. */
  __lxEval: 1;
  /** What the script resolved to. */
  value: T;
  /** The `lx.*` members it reached. */
  calls: readonly string[];
}

/** Logic-runtime eval options available to app Logic. */
export interface LogicLxAppEvalOptions {
  /** JavaScript expression or function body run in the selected Logic runtime. */
  script: string;
  /**
   * Milliseconds the script may take.
   * @default 5000
   */
  timeoutMs?: number;
}

/** Logic-runtime eval options of a host automation run. */
export interface LxAppEvalOptions extends LogicLxAppEvalOptions {
  /**
   * Resolve to `{ value, calls }`, where `calls` lists the `lx.*` members the
   * script reached, instead of the bare value.
   *
   * For the test runner, so a report can tell a capability a
   * test exercised from one it merely declared. Only the evaluated script is
   * observed — the lxapp's own concurrent work is not.
   */
  captureCalls?: boolean;
}

/** The window's size class, the same two classes content reads from `page.env` and the View's `env`. */
export type SurfaceLayoutSizeClass = 'compact' | 'regular';
/** How the host shows the main-surface switcher. */
export type SurfaceLayoutSwitcherForm = 'none' | 'sidebar' | 'rail';
/** How the host lays a main and its asides side by side. */
export type SurfaceLayoutSplitForm = 'none' | 'split' | 'collapsible' | 'fullScreen';
/** A window edge; `start` and `end` follow the display language, as `SurfaceEdge` does. */
export type SurfaceLayoutEdge = 'start' | 'end' | 'top' | 'bottom';

/** A switcher item's icon: built in, a resource, or a provider's asset. */
export type SurfaceLayoutIcon =
  | {
    /** A built-in icon. */
    source: 'builtIn';
    /** Its name. */
    name: string;
  }
  | {
    /** An image resource. */
    source: 'resource';
    /** Where it is. */
    uri: string;
  }
  | {
    /** An asset an icon provider serves. */
    source: 'providerAsset';
    /** The provider. */
    provider: string;
    /** The asset's key. */
    key: string;
  };

/** Resolved content identity carried by one host switcher item. */
export type SurfaceSwitcherContent =
  | {
    /** An lxapp. */
    kind: 'lxapp';
    /** Its id. */
    appId: string;
  }
  | {
    /** A page of an lxapp. */
    kind: 'page';
    /** The lxapp's id. */
    appId: string;
  }
  | {
    /** A browser tab. */
    kind: 'browser';
  }
  | {
    /** A native host view. */
    kind: 'native';
    /** The capability that draws it, such as `terminal`. */
    capability: string;
  };

/** One item of the host's main-surface switcher. */
export interface SurfaceSwitcherItem {
  /** Runtime surface id. */
  surfaceId: string;
  /** What the item shows. */
  target: SurfaceSwitcherContent;
  /** Its title, when it has one. */
  title?: string;
  /** Its icon, when it has one. */
  icon?: SurfaceLayoutIcon;
  /** It is the shown main. */
  active: boolean;
  /** It is the root main, which cannot close. */
  root: boolean;
  /** The user may close it. */
  closable: boolean;
  /** The user may rename it. */
  renameable: boolean;
  /** The user renamed it. */
  titleOverridden: boolean;
}

/** Ordered semantic model behind the host's main-surface switcher. */
export interface SurfaceSwitcherSnapshot {
  /** Monotonically changes when the host surface model changes. */
  revision: number;
  /** The root main, when there is one. */
  rootSurfaceId?: string;
  /** The shown main. */
  activeSurfaceId?: string;
  /** Items in switcher order. */
  items: readonly SurfaceSwitcherItem[];
}

/** An aside docked beside the main. */
export interface SurfaceLayoutAside {
  /** Runtime surface id. */
  id: string;
  /** The edge it docks to. */
  edge?: SurfaceLayoutEdge;
  /** The size it asks for, in points. */
  preferredSize?: number;
}

/** A docked region holding asides as tabs. */
export interface SurfaceLayoutAsideSlot {
  /** `panel`: the side panel (lxapp pages and browser tabs); `native`: host views such as the terminal. */
  kind: 'panel' | 'native';
  /** The edge it docks to. */
  edge?: SurfaceLayoutEdge;
  /** Stable tab order within this slot. */
  children: readonly string[];
  /** The shown tab. */
  activeChild?: string;
  /** The region is on screen. */
  visible: boolean;
  /** It draws over the main instead of beside it. */
  overlay: boolean;
  /** The user collapsed the region; its children stay open. */
  collapsed?: boolean;
  /** The user maximized the region over the main (also `overlay`). */
  maximized?: boolean;
}

/** What a float is placed against. */
export type SurfaceLayoutFloatAnchor =
  | {
    /** The screen. */
    to: 'screen';
  }
  | {
    /** A surface. */
    to: 'surface';
    /** Its runtime id. */
    surfaceId: string;
  };

/** A surface floating over the layout. */
export interface SurfaceLayoutFloat {
  /** Runtime surface id. */
  id: string;
  /** What it is placed against. */
  anchor: SurfaceLayoutFloatAnchor;
  /** A tap outside closes it, or only the app does. */
  dismiss: 'tapOutside' | 'manual';
  /** It blocks input to what lies under it. */
  modal: boolean;
  /** It shows a close button. */
  closeButton: boolean;
}

/** Who owns a surface in the layout: an app, or a declaration and its key. */
export interface SurfaceLayoutIdentity {
  /** The owning lxapp. */
  appId?: string;
  /** The surface declaration it was opened from. */
  declaration?: string;
  /** The key it was opened with. */
  key?: string;
}

/** Id-only surface tree emitted by the shared layout core. */
export type SurfaceLayoutTree =
  | {
    /** One surface. */
    kind: 'leaf';
    /** Its runtime id. */
    surfaceId: string;
  }
  | {
    /** Subtrees side by side or stacked. */
    kind: 'split';
    /** `horizontal` places children left to right; `vertical` stacks them. */
    axis: 'horizontal' | 'vertical';
    /** The subtrees. */
    children: readonly SurfaceLayoutTree[];
    /** Each child's share of the space. */
    weights: readonly number[];
  }
  | {
    /** Surfaces as tabs. */
    kind: 'tabs';
    /** The shown tab. */
    activeId: string;
    /** Tab order. */
    children: readonly string[];
  }
  | {
    /** A surface placed freely. */
    kind: 'freeform';
    /** Its runtime id. */
    surfaceId: string;
  };

/**
 * Read-only automation snapshot of the exact render plan consumed by the host
 * skin. Use this for end-to-end assertions; production lxapp behavior should
 * depend on `SurfaceHandle`, not host layout internals.
 */
export interface SurfaceLayoutSnapshot {
  /** The window's size class. */
  sizeClass: SurfaceLayoutSizeClass;
  /** Always `'app'`: the app owns the bottom edge. */
  bottomOwner: 'app';
  /** How the switcher shows. */
  switcherForm: SurfaceLayoutSwitcherForm;
  /** How the main and its asides share the window. */
  splitForm: SurfaceLayoutSplitForm;
  /** Main surfaces, in order. */
  mains: readonly string[];
  /** The shown main. */
  activeMainId?: string;
  /** The main-surface switcher. */
  mainSwitcher: SurfaceSwitcherSnapshot;
  /** Docked asides. */
  asides: readonly SurfaceLayoutAside[];
  /** Docked regions and their tabs. */
  asideSlots: readonly SurfaceLayoutAsideSlot[];
  /** Floating surfaces. */
  floats: readonly SurfaceLayoutFloat[];
  /** The surface tree, when the host has one. */
  tree?: SurfaceLayoutTree;
  /** Owner identity of every surface above, keyed by surface id. */
  identities: Record<string, SurfaceLayoutIdentity>;
}

// ======================= test network routing =======================

/**
 * Which Logic `fetch` requests a route handles: a URL glob from the scheme on
 * (`**` any characters, `*` any except `/`, `{a,b}` alternatives). A glob
 * without `?` matches whatever the query is; with one it covers the query too
 * (`/a?page=1`; `/a?` is `/a` without a query). Or a `RegExp` searched like
 * `RegExp.test` (Rust regex syntax: no lookaround or backreferences), or
 * either plus a method and a match budget.
 */
export type NetworkRoutePattern =
  | string
  | RegExp
  | {
    url: string | RegExp;
    /** Case-insensitive HTTP method; omit or `'*'` for any. */
    method?: string;
    /** Remove the route after this many matched requests. */
    times?: number;
  };

type NetworkRouteFulfillKey =
  | 'status'
  | 'statusText'
  | 'headers'
  | 'contentType'
  | 'body'
  | 'json'
  | 'delayMs';
type NetworkRouteForbid<K extends string> = Partial<Record<K, never>>;

/** The status line, headers and timing of a fulfilled answer. */
interface NetworkRouteFulfillFields {
  /**
   * HTTP status, 200..=599.
   * @default 200
   */
  status?: number;
  /** Reason phrase. */
  statusText?: string;
  /** Response headers. */
  headers?: Record<string, string>;
  /** Sets `content-type` unless `headers` already has one. */
  contentType?: string;
  /**
   * Milliseconds to wait before the response resolves, 0..=30000; an
   * `AbortSignal` passed to `fetch` still rejects it early.
   */
  delayMs?: number;
}

/**
 * Answer the request without touching the network. The body is either `body`
 * (text or bytes, sent verbatim) or `json` (serialized, implies
 * `content-type: application/json`), never both.
 */
export type NetworkRouteFulfill = NetworkRouteFulfillFields &
  NetworkRouteForbid<'abort' | 'continue' | 'patchJson' | 'hang' | 'sse' | 'sequence'> &
  (
    | {
      /** Body text or bytes, sent verbatim. */
      body?: string | ArrayBuffer | Uint8Array;
      json?: never;
    }
    | {
      /** Serialized as the JSON body. */
      json: unknown;
      body?: never;
    }
  );

/**
 * Reject the `fetch` like a transport failure (`TypeError: fetch failed`).
 * `'failed'` is the only failure the wrapper emulates.
 */
export type NetworkRouteAbort = {
  /** The failure to emulate. */
  abort: 'failed';
} &
  NetworkRouteForbid<NetworkRouteFulfillKey | 'continue' | 'patchJson' | 'hang' | 'sse' | 'sequence'>;

/**
 * Let the request reach the network, shadowing older matching routes. With
 * `patchJson`, the real response's JSON body is rewritten host-side by that
 * RFC 7396 merge patch: object keys merge, `null` deletes a key, and any
 * other value (arrays included) replaces what it patches. Status and headers
 * stay the real ones. A body that is not JSON rejects the `fetch` with a
 * `TypeError` naming the URL; an empty body passes through. The patched
 * body is re-serialized, so object keys come back sorted.
 */
export type NetworkRouteContinue = {
  /** Let it through. */
  continue: true;
  /** Merge patch for the real JSON body. */
  patchJson?: unknown;
} &
  NetworkRouteForbid<NetworkRouteFulfillKey | 'abort' | 'hang' | 'sse' | 'sequence'>;

/**
 * Never answer: the `fetch` stays pending until the route is removed (the
 * test ends, `unroute()`, or the run ends), then rejects like a transport
 * failure. An `AbortSignal` passed to `fetch` still rejects it early. For
 * loading states and client-side timeouts. `times` limits which requests are
 * held, not how long.
 */
export type NetworkRouteHang = {
  /** Never answer. */
  hang: true;
} &
  NetworkRouteForbid<NetworkRouteFulfillKey | 'abort' | 'continue' | 'patchJson' | 'sse' | 'sequence'>;

/**
 * One item of an SSE answer, played in order: an event (`data` that is not a
 * string is sent as JSON; multi-line data becomes several `data:` lines), a
 * `comment` line, a pause of `delayMs` (0..=30000), or `drop`, which closes
 * the stream as a server dropping the connection would and must come last.
 */
export type NetworkSseItem =
  | {
    /** Event name; the default `message` when absent. */
    event?: string;
    /** Event data. */
    data: unknown;
    /** Event id, sent back as `Last-Event-ID` on reconnect. */
    id?: string;
    /** Reconnect delay the client is told, in ms. */
    retry?: number;
  }
  | {
    /** Comment line text. */
    comment: string;
  }
  | {
    /** Milliseconds to pause. */
    delayMs: number;
  }
  | {
    /** Drop the connection. */
    drop: true;
  };

/**
 * Answer with a `text/event-stream` (status 200) that plays `sse`. Without a
 * final `{ drop: true }` the stream stays open after its last item, like a
 * live server, until the route is removed. `lx.network.sse` receives the
 * events and, after a drop, reconnects with `Last-Event-ID`, which the next
 * answer of a `sequence` can serve. `delayMs` (0..=30000) holds the response
 * before it opens.
 */
export type NetworkRouteSse = {
  /** Items to play, in order. */
  sse: readonly NetworkSseItem[];
  /** Response headers. */
  headers?: Record<string, string>;
  /** Milliseconds to hold the response before it opens. */
  delayMs?: number;
} & NetworkRouteForbid<
  'status' | 'statusText' | 'contentType' | 'body' | 'json' | 'abort' | 'continue' | 'patchJson' | 'hang' | 'sequence'
>;

/** Exactly one of fulfill, abort, continue, hang, or sse. */
export type NetworkRouteAnswer =
  | NetworkRouteFulfill
  | NetworkRouteAbort
  | NetworkRouteContinue
  | NetworkRouteHang
  | NetworkRouteSse;

/**
 * Answers served in call order: the first matched request gets the first
 * answer, and the last answer repeats. Answers take text or `json` bodies,
 * not bytes. Combine with a pattern's `times` to stop matching.
 */
export type NetworkRouteSequence = {
  /** Answers in call order; the last repeats. */
  sequence: readonly NetworkRouteAnswer[];
} &
  NetworkRouteForbid<NetworkRouteFulfillKey | 'abort' | 'continue' | 'patchJson' | 'hang' | 'sse'>;

/**
 * One answer, or a `sequence` of them. String values may contain
 * relative-time templates rendered each time the answer is served:
 * `{{now}}`, `{{now-2h}}`, `{{now+30m}}` (ISO-8601 UTC, like
 * `Date.prototype.toISOString`; units `ms`, `s`, `m`, `h`, `d`) and
 * `{{nowMs}}` (epoch milliseconds, as text).
 */
export type NetworkRouteHandler = NetworkRouteAnswer | NetworkRouteSequence;

/** `bodyBase64` answers: bytes in a file, instead of `body` or `json`. */
export type ScenarioHttpBinary = NetworkRouteFulfillFields & {
  /** The body bytes, base64. */
  bodyBase64: string;
} &
  NetworkRouteForbid<'body' | 'json'>;

/**
 * A `match` value: objects match when every listed key is present and
 * matches (other keys are ignored), arrays match element by element with the
 * same length, a `"/regex/flags"` string (flags among `imsu`) matches a
 * scalar whose text it finds, and any other value matches an equal value.
 */
export type ScenarioMatchValue = unknown;

/** Fields every rule may have. */
type ScenarioRuleCommon = {
  /** Answer this many matching calls, then stand aside. */
  times?: number;
  /** Free text, ignored. */
  note?: string;
};

/**
 * A rule for the app's Logic `fetch` / `lx.network.sse`: `http` is
 * `"METHOD url-glob"` (`*` for any method; the URL may be `/regex/flags`),
 * and the answer is a route handler (or `bodyBase64`).
 */
export type ScenarioHttpRule = ScenarioRuleCommon & {
  /** `"METHOD url-glob"`. */
  http: string;
  function?: never;
  /** Match the request's JSON body. */
  match?: {
    /** What the JSON body must match. */
    json: ScenarioMatchValue;
  };
} & (NetworkRouteHandler | ScenarioHttpBinary);

/** How a `function` rule answers one call. */
export type ScenarioFunctionAnswer = {
  /** Milliseconds before the answer. */
  delayMs?: number;
} & (
  | {
    /** The Function's return value. */
    result: unknown;
    error?: never;
    fault?: never;
  }
  | {
    /** A declared business error, delivered as the Function would. */
    error: { code: string; [key: string]: unknown };
    result?: never;
    fault?: never;
  }
  | {
    /** `notRun`: the call fails before the Function runs; `unknown`: its outcome is lost after it ran. */
    fault: 'notRun' | 'unknown';
    result?: never;
    error?: never;
  }
);

/**
 * A rule for a Worker Function call, answered by the dev session's
 * companion: `result`, a declared `error`, or a transport `fault`.
 */
export type ScenarioFunctionRule = ScenarioRuleCommon & {
  /** The Function's name. */
  function: string;
  http?: never;
  /** Match the call's arguments. */
  match?: {
    /** What the arguments must match. */
    args: ScenarioMatchValue;
  };
} & (
  | (ScenarioFunctionAnswer & { sequence?: never })
  | {
    /** Answers in call order; the last repeats. */
    sequence: readonly ScenarioFunctionAnswer[];
    result?: never;
    error?: never;
    fault?: never;
    delayMs?: never;
  }
);

/** How a `native` rule answers one call: its result (after a stream route's events), or its error. */
export type ScenarioNativeAnswer = {
  /** Milliseconds before the answer. */
  delayMs?: number;
} & (
  | {
    /** The route's result. */
    result: unknown;
    /** Events a stream route sends first. */
    events?: readonly unknown[];
    error?: never;
  }
  | {
    /** The route's error. */
    error: { code: string; reason?: string; message?: string; data?: unknown };
    result?: never;
    events?: never;
  }
);

/** A rule for a native route call: `native` is a route glob (`notes.*`). */
export type ScenarioNativeRule = ScenarioRuleCommon & {
  /** Route glob. */
  native: string;
  http?: never;
  function?: never;
  /** Match the route's input. */
  match?: {
    /** What the input must match. */
    input: ScenarioMatchValue;
  };
} & (
  | (ScenarioNativeAnswer & { sequence?: never })
  | {
    /** Answers in call order; the last repeats. */
    sequence: readonly ScenarioNativeAnswer[];
    result?: never;
    error?: never;
    events?: never;
    delayMs?: never;
  }
);

/** One scenario rule: for `fetch`, a native route, or a Worker Function. */
export type ScenarioRule = ScenarioHttpRule | ScenarioNativeRule | ScenarioFunctionRule;

/**
 * A scenario file: rules tried in file order (the first match answers;
 * nothing matched goes to the mock selection), and named variants whose rules
 * go before the shared ones. Unknown fields are rejected.
 */
export type ScenarioDefinition = {
  /** The schema an editor validates the file with. */
  $schema?: string;
  /** Its name in reports. */
  name?: string;
  /** What it sets up. */
  description?: string;
  /** Rules every variant shares. */
  rules?: readonly ScenarioRule[];
  /** Named variants, each with rules tried before the shared ones. */
  variants?: Record<string, {
    /** What the variant sets up. */
    description?: string;
    /** Its rules. */
    rules: readonly ScenarioRule[];
  }>;
};

/**
 * What `scenario()` accepts: a typed definition, or an imported JSON file,
 * whose literal types TypeScript widens. Either is validated by the host.
 */
export type ScenarioInput =
  | ScenarioDefinition
  | { readonly rules: readonly object[]; readonly [key: string]: unknown }
  | { readonly variants: { readonly [variant: string]: { readonly rules: readonly object[] } }; readonly [key: string]: unknown };

/** One rule of an installed scenario. */
export interface ScenarioRuleInfo {
  /** 1-based, in precedence order (the variant's rules first). */
  index: number;
  /** `GET **\/wifi/main`, `native notes.list`, `function orders.submit`. */
  target: string;
  /** What the rule answers. */
  kind: 'http' | 'native' | 'function';
  /** Calls it answered (`http` and `native` rules); `null` for `function` rules. */
  hits: number | null;
}

/** One call that reached a scenario. */
export interface ScenarioCall {
  /**
   * Increasing and never reused within its log: the scenario's for `http`
   * calls, the dev companion's for `function` calls. Calls in one
   * millisecond differ by it.
   */
  seq: number;
  /** Epoch milliseconds. */
  time: number;
  /** What was called. */
  kind: 'http' | 'native' | 'function';
  /** `native`: the route; `outcome` is `result` or `error`. */
  route?: string;
  /** `native`: the route's input. */
  input?: unknown;
  /** `http`: upper-case method. */
  method?: string;
  /** `http`: the URL. */
  url?: string;
  /** `http`: the request body, parsed when it is JSON. */
  body?: unknown;
  /** `http`: the answered status, `null` for abort/continue/hang or no answer. */
  status?: number | null;
  /** `function`: its name, arguments, and `result`/`error`/`fault`/`default`. */
  function?: string;
  /** `function`: its arguments. */
  args?: unknown;
  /** `native` and `function`: how it was answered. */
  outcome?: string;
  /** The rule that answered, or `null` when none did. */
  rule: number | null;
  /** `rule 2 (name:variant)`, `real`, or `companion default`. */
  answeredBy: string;
  /** Why no rule matched, when rules targeted the call. */
  noMatch?: string;
}

/** `calls()` filter: one rule's target, or its number. */
export type ScenarioCallFilter =
  | {
    /** An `http` rule's target. */
    http: string;
  }
  | {
    /** A `native` rule's target. */
    native: string;
  }
  | {
    /** A `function` rule's target. */
    function: string;
  }
  | {
    /** The rule's number. */
    rule: number;
  };

/**
 * Calls of one bounded log with a `seq` above the one asked for, oldest
 * first. The logs drop their oldest entries first: `droppedThrough` is the
 * highest `seq` a trim took (0 when none), so a reader whose last `seq` is
 * below it may have missed calls.
 */
export interface CallWindow<T> {
  /** The calls, oldest first. */
  calls: readonly T[];
  /** The highest `seq` a trim took; 0 when none. */
  droppedThrough: number;
}

/** `mock.reset()` result. */
export interface MockResetResult {
  /** The app's new handler generation; `null` when it has no mocks loaded. */
  generation: number | null;
  /**
   * The companion's answer for the run's Functions, `null` when it does not
   * switch mocks.
   */
  function: {
    /** The companion started over. */
    reset: boolean;
    /** Why it did not, when it did not. */
    reason?: string;
  } | null;
}

/** Scenario files and mock state of the selected lxapp, in a host run. */
export interface MockDriver {
  /**
   * Install a scenario file (with one of its variants) for the host run:
   * `http` rules answer Logic `fetch` before the mock selection, `function`
   * rules go to the dev session's companion. Validated as a whole; it
   * replaces the scenario the run installed before (including another app), and the
   * run's end removes it. Routes added with `network.route()` take
   * precedence over it.
   */
  use(definition: ScenarioInput, variant?: string): Promise<Scenario>;
  /**
   * Start the app's mock handler state over: the next intercepted call
   * evaluates `mocks/index.ts` again. A companion that switches mocks is
   * asked to do the same for the run.
   */
  reset(): Promise<MockResetResult>;
}

/** Handle returned by `mock.use()`. */
export interface Scenario {
  /** The file's `name`, or `null`. */
  readonly name: string | null;
  /** The variant installed, or `null`. */
  readonly variant: string | null;
  /** Its rules with their hit counts, read when accessed. */
  readonly rules: readonly ScenarioRuleInfo[];
  /** Calls that reached the scenario since it was installed, oldest first. */
  calls(filter?: ScenarioCallFilter): Promise<ScenarioCall[]>;
  /**
   * Calls to one target with a `seq` above `after`. `droppedThrough` counts
   * the log the target's kind reads (HTTP: the scenario's 200 calls;
   * Function: the companion's log, across every Function).
   */
  callsAfter(target: ScenarioCallFilter, after: number): Promise<CallWindow<ScenarioCall>>;
  /** Remove the scenario; resolves how many rules were still installed. */
  unroute(): Promise<number>;
}

/** One request a route handled, as the app sent it. */
export interface NetworkRouteRequest {
  /**
   * Increasing across the host's request log and never reused: requests in
   * one millisecond differ by it, and a trim leaves a gap.
   */
  seq: number;
  /** The route that handled it. */
  routeId: number;
  /** The route's glob or `/source/flags`. */
  pattern: string;
  /** Upper-case method. */
  method: string;
  /** The request URL. */
  url: string;
  /** Request headers with lower-case names. */
  headers: Record<string, string>;
  /**
   * Request body as UTF-8 text, cut to 64 KiB. `null` when there is none or
   * it cannot be read without consuming it: a stream, `Blob`, `FormData`, or
   * the body of a `Request` object passed as `fetch`'s first argument.
   */
  body: string | null;
  /** `body` was cut to the 64 KiB (65536-byte) limit. */
  bodyTruncated: boolean;
  /**
   * `continue` also covers a `patchJson` pass-through; `fulfill` also covers
   * an `sse` answer.
   */
  action: 'fulfill' | 'abort' | 'continue' | 'hang';
  /** Fulfilled status (200 for `sse`); `null` for abort/continue/hang. */
  status: number | null;
  /** Epoch milliseconds. */
  timestamp: number;
}

/** A route `network.route()` installed. */
export interface NetworkRoute {
  /** Its id. */
  readonly id: number;
  /** Its glob or `/source/flags`. */
  readonly pattern: string;
  /** Resolves `false` when the route already expired or was removed. */
  unroute(): Promise<boolean>;
  /** Requests this route handled, oldest first. */
  requests(): Promise<NetworkRouteRequest[]>;
  /**
   * Requests this route handled with a `seq` above `after`; `droppedThrough`
   * is the highest `seq` of this route's requests the host log (1000
   * entries, 16 MiB of bodies, shared by every app and run) dropped.
   */
  requestsAfter(after: number): Promise<{ requests: NetworkRouteRequest[]; droppedThrough: number }>;
}

/**
 * One Logic `fetch` response recorded by `NetworkDriver.captureResponses()`.
 * Headers are never recorded, and `url` keeps only scheme, host and path.
 *
 * For the test runner's `lxdev test --openapi`.
 */
export interface NetworkResponseRecord {
  /** Increasing across the run; pass it as `since` to read only newer ones. */
  seq: number;
  /** Upper-case method. */
  method: string;
  /** `scheme://host[:port]/path`: userinfo, query and fragment removed. */
  url: string;
  /**
   * `route`: a route fulfilled it. `patch`: the real server answered and a
   * route merge-patched the body. `network`: the real server answered.
   */
  source: 'route' | 'patch' | 'network';
  /** The route's pattern for `route` and `patch`. */
  pattern: string | null;
  /** HTTP status. */
  status: number;
  /** Its `content-type`, or `null`. */
  contentType: string | null;
  /** JSON body text, cut to `maxBodyBytes`; `null` for other content types. */
  body: string | null;
  /** `body` was cut to `maxBodyBytes`. */
  bodyTruncated: boolean;
  /** Epoch milliseconds. */
  timestamp: number;
}

/** `NetworkDriver.captureResponses()` options, for the test runner. */
export interface NetworkCaptureOptions {
  /**
   * Body bytes kept per response, 1..=1048576.
   * @default 262144
   */
  maxBodyBytes?: number;
}

/**
 * Test-only routing of the selected lxapp's Logic `fetch` and `lx.network.sse`.
 * Available only in a host automation run (`lxdev test`); every route is
 * removed when that run ends. The newest matching route handles a request; unmatched requests are
 * untouched. A fulfillment never answers a host the app's network policy
 * refuses — the request goes to the real `fetch`, which rejects it.
 * WebView page requests are not routed.
 */
export interface NetworkDriver {
  /** Route the app's matching requests to `handler`; the newest matching route answers. */
  route(pattern: NetworkRoutePattern, handler: NetworkRouteHandler): Promise<NetworkRoute>;
  /** Remove every route this run installed for the app; resolves the count. */
  unrouteAll(): Promise<number>;
  /**
   * Run-scoped: requests any route of this automation run handled for the
   * app, oldest first, across every test. `t.app.network.calls()` narrows
   * this to the current test.
   */
  requests(): Promise<NetworkRouteRequest[]>;
  /**
   * Record the app's Logic `fetch` responses — status, content type and
   * JSON body, never headers — until the run ends. A buffered body is read
   * from a clone without delaying the app's fetch; a streamed one (no or a
   * large Content-Length) is read once and the app gets an equivalent
   * buffered `Response`.
   *
   * For the test runner's `lxdev test --openapi`.
   */
  captureResponses(options?: NetworkCaptureOptions): Promise<void>;
  /**
   * Responses captured for the app in this run, oldest first; `since` skips
   * records up to that `seq`. `waitMs` (0..3000) first waits for captures
   * already in flight; one still unfinished is returned by a later read.
   * Rejects once when unread responses were lost. At most 500 records and
   * 8 MiB of bodies are kept; the oldest go first.
   *
   * For the test runner's `lxdev test --openapi`.
   */
  responses(options?: { since?: number; waitMs?: number }): Promise<NetworkResponseRecord[]>;
  /**
   * Wait until the app has no `fetch` on the wire for `quietMs` (0..1000,
   * default 200) running, at most `timeoutMs` (0..10000, default 3000). An
   * open SSE connection does not count. Never rejects for a busy app: `idle`
   * is false and `pending` names what is still running.
   *
   * The test runner waits for it after it relaunches the app for a spec, so
   * start-up reads land before the spec's routes.
   */
  idle(options?: { timeoutMs?: number; quietMs?: number }): Promise<NetworkIdle>;
}

/** `NetworkDriver.idle()`: whether the app's network went quiet in time. */
export interface NetworkIdle {
  /** The network stayed quiet for `quietMs` before the timeout. */
  idle: boolean;
  /** How long the call waited, in milliseconds. */
  waitedMs: number;
  /** The `fetch`es still on the wire, oldest first; URLs carry no credentials. */
  pending: readonly PendingRequest[];
}

/** A `fetch` still on the wire when `NetworkDriver.idle()` returned. */
export interface PendingRequest {
  /** The request's HTTP method. */
  method: string;
  /** The request's URL, without credentials. */
  url: string;
  /** How long the request has been on the wire, in milliseconds. */
  ageMs: number;
}

/**
 * Checkpoint and roll back the isolated data profile of a host automation run
 * (`lxdev test --profile`). Each call rejects with `E_PROFILE_NOT_ISOLATED`
 * unless the selected lxapp runs on this run's profile, so it can never touch
 * the app's real data.
 *
 * `checkpoint` and `restore` close the app, copy or swap its closed data and
 * reopen it at its initial page: a driver selected before the call is bound to
 * the closed instance, so select the lxapp again afterwards.
 */
export interface ProfileDriver {
  /** Snapshot the profile; resolves the checkpoint id. */
  checkpoint(): Promise<string>;
  /**
   * Replace the profile with checkpoint `id`. With `keep`, the storage keys
   * those globs match keep their current values across the rollback.
   */
  restore(id: string, options?: ProfileRestoreOptions): Promise<ProfileRestoreResult>;
  /** Discard checkpoint `id`; the app keeps running. */
  drop(id: string): Promise<void>;
}

/** `ProfileDriver.restore` options. */
export interface ProfileRestoreOptions {
  /**
   * `lx.storage` keys whose current state survives the rollback: globs
   * over the whole key, `*` any run of characters (dots included), `?` one
   * character, anything else literal (at most 64 patterns). A matching key
   * keeps its current value, one added since the checkpoint stays, and one
   * deleted since stays deleted. Files (`lx://userdata`, …) always roll back.
   */
  keep?: readonly string[];
}

/** What `restore` carried over. */
export interface ProfileRestoreResult {
  /** Kept keys that currently exist and were carried into the restored data. */
  kept: readonly string[];
}

// ============================ test clock ============================

/** A time for the test clock: epoch milliseconds, a `Date.parse` string, or a `Date`. */
export type ClockTime = number | string | Date;

/** Options of `install`. */
export interface ClockInstallOptions {
  /** What Logic's `Date` reads at install; the real current time when absent. */
  now?: ClockTime;
}

/** Options of `runAll`. */
export interface ClockRunAllOptions {
  /**
   * Reject once this many timers fired and more are pending.
   * @default 1000
   */
  maxTimers?: number;
}

/** Logic's test time after a clock call. */
export interface ClockState {
  /** Logic's `Date.now()` afterwards. */
  now: number;
  /** Timers still scheduled on the test clock. */
  pendingCount: number;
}

/** What `tick` / `runAll` did. */
export interface ClockAdvance extends ClockState {
  /** Timers fired by this call. */
  fired: number;
}

/** What `uninstall` did. */
export interface ClockUninstallResult {
  /** `false` when no clock was installed (never, or the app reopened since). */
  uninstalled: boolean;
  /** Timers still pending on the test clock; they are discarded, never fired. */
  dropped: number;
}

/**
 * Test clock for the selected lxapp's Logic context, scoped to the host
 * automation run (`lxdev test`); outside one every call rejects with
 * `E_INVALID_STATE` (`reason` `'hostRunRequired'`). While installed, Logic's `Date` (no-argument
 * construction, `Date()`, `Date.now()`), `setTimeout` / `setInterval` and
 * their `clear*`, and `performance.now()` read test time, and those timers
 * fire only from `tick` / `runAll`, in time order. The page WebView, native
 * work, real network requests, test route `delayMs` / `hang` and timers started
 * before `install` keep real time. The run's end, or the app reopening,
 * returns the app to real time.
 */
export interface ClockDriver {
  /**
   * Put Logic on test time; resolves its state (`pendingCount` is 0: timers
   * started before `install` keep real time).
   * @throws {E_CLOCK_INSTALLED} A clock is already installed.
   */
  install(options?: ClockInstallOptions): Promise<ClockState>;
  /**
   * Advance by `ms`, firing each timer due on the way at its own time. After
   * every firing, promise chains the callback started settle before the next
   * timer fires.
   * @throws {E_CLOCK_NOT_INSTALLED} No clock is installed.
   */
  tick(ms: number): Promise<ClockAdvance>;
  /**
   * Fire timers, including those they schedule, until none is left; rejects
   * once `maxTimers` fired (an interval never lets the queue empty).
   */
  runAll(options?: ClockRunAllOptions): Promise<ClockAdvance>;
  /**
   * Change what `Date` reads without firing timers; timer due times and
   * `performance.now()` are unaffected. Resolves the new state.
   */
  setSystemTime(time: ClockTime): Promise<ClockState>;
  /** Return Logic to real time; pending test timers are dropped. */
  uninstall(): Promise<ClockUninstallResult>;
}

// ============================== dialogs ==============================

/** A toast Logic presented while watched; the host drew it as usual. */
export interface ToastRecord {
  /** Its text. */
  message: string;
  /** Its tone. */
  tone: 'default' | 'success' | 'danger';
  /** Shown with a spinner. */
  loading: boolean;
  /** Blocked taps on the page while it showed. */
  modal: boolean;
  /** Milliseconds the toast asked to stay. */
  durationMs: number;
  /** Epoch milliseconds it was presented. */
  at: number;
}

/** How a queued modal answer closes the modal. */
export interface ModalAnswer {
  /** `true` confirms, `false` cancels. */
  confirm: boolean;
}

/**
 * A modal Logic opened while watched: drawn (`drawn: true`) until the test
 * queued a modal answer, answered from the queue after.
 */
export interface ModalRecord {
  /** Its title. */
  title: string;
  /** Detail below the title. */
  message: string;
  /** Only when the app set it; the default label is localized. */
  confirmText?: string;
  /** Only when the modal has a cancel button and the app set its text. */
  cancelText?: string;
  /**
   * The queued answer it got, or the user's choice when drawn. `null`: a
   * drawn one still open or that failed to present, or (answering) no answer
   * was queued, so the call rejected and the test failed.
   */
  answer: ModalAnswer | null;
  /** Drawn for the user, not answered from the queue. */
  drawn?: true;
}

/** `{ index }` picks that item; `{ cancel: true }` dismisses the sheet. */
export type ActionSheetAnswer =
  | {
    /** The item to pick. */
    index: number;
  }
  | {
    /** Dismiss the sheet. */
    cancel: true;
  };

/** An `lx.ui.actionSheet` while watched: drawn, or answered like dialogs. */
export interface ActionSheetRecord {
  /** Item labels, in order. */
  items: readonly string[];
  /** The queued answer it got, or the user's choice when drawn; `null` like `ModalRecord.answer`. */
  answer: ActionSheetAnswer | null;
  /** Drawn for the user, not answered from the queue. */
  drawn?: true;
}

/** What `unwatch` left unused. */
export interface DialogUnwatchResult {
  /** Modal answers queued that no modal used. */
  modalAnswers: number;
  /** Action sheet answers queued that no sheet used. */
  actionSheetAnswers: number;
}

/**
 * The dialogs the selected lxapp's Logic opens while a test of a host
 * automation run (`lxdev test`) watches it; outside one every call rejects
 * with `E_INVALID_STATE` (`reason` `'hostRunRequired'`). Toasts, dialogs (`lx.ui.alert`, `confirm`) and
 * `lx.ui.actionSheet` are recorded and drawn. A queued answer applies once;
 * later dialogs are drawn unless strict mode explicitly requires an answer.
 * An unwatched app presents every dialog as usual.
 */
export interface DialogDriver {
  /** Start watching for the open test attempt, with nothing recorded or queued. */
  watch(): void;
  /** Stop watching; returns the queued answers no dialog used. */
  unwatch(): DialogUnwatchResult;
  /** The first dialog that found no answer, or `null` once the watch ends. */
  unanswered(): Promise<string | null>;
  /** Toasts presented since the watch started, oldest first. */
  toasts(): ToastRecord[];
  /** Modals opened since the watch started, oldest first. */
  modals(): ModalRecord[];
  /** Action sheets opened since the watch started, oldest first. */
  actionSheets(): ActionSheetRecord[];
  /** Queue the answer the next modal gets. */
  answerNextModal(answer: ModalAnswer): void;
  /** Queue the answer the next action sheet gets. */
  answerNextActionSheet(answer: ActionSheetAnswer): void;
  /** Strict mode refuses an unqueued dialog; returns the previous modes. */
  setAnswerMode(mode: { modals?: "draw" | "strict"; actionSheets?: "draw" | "strict" }):
    { modals: "draw" | "strict"; actionSheets: "draw" | "strict" };
}

/** Options of `setAsideCollapsed`. */
export interface AsideCollapseOptions {
  /** `true` collapses the slot, `false` restores it. */
  collapsed: boolean;
}

/** Capability for one selected running lxapp, as app Logic sees it. */
export interface LogicLxAppDriver {
  /** The selected lxapp's pages. */
  readonly page: PageDriver;
  /** The selected lxapp's page stack. */
  readonly nav: LogicNavDriver;
  /**
   * Complete runtime snapshot of the selected lxapp.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks `automation` for its own lxapp, or `host` for another.
   */
  info(): Promise<LxAppRuntimeInfo>;
  /**
   * Configured pages of the selected lxapp.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks `automation` for its own lxapp, or `host` for another.
   */
  pages(): Promise<readonly LxAppPageConfig[]>;
  /**
   * Authoritative host surface render plan, for end-to-end assertions.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks `automation` for its own lxapp, or `host` for another.
   * @throws {E_NOT_SUPPORTED} The host has no surface layout.
   */
  surfaceLayout(): Promise<SurfaceLayoutSnapshot>;
  /**
   * Collapse or restore a shell aside slot (`"panel"` or `"native"`); resolves whether the slot changed.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks `automation` for its own lxapp, or `host` for another.
   */
  setAsideCollapsed(slot: 'panel' | 'native', options: AsideCollapseOptions): Promise<boolean>;
  /**
   * Logic-runtime eval of another lxapp; evaluating the calling Logic runtime
   * itself rejects. `T` describes the expected JSON result; it is not
   * runtime validation.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks `automation` for its own lxapp, or `host` for another.
   * @throws {E_EVAL_SCRIPT} The script threw.
   * @throws {E_TIMEOUT} It did not settle within `timeoutMs`: `reason` `'evalTimedOut'`.
   * @throws {E_INVALID_ARG} The script would evaluate in the calling Logic runtime itself.
   */
  eval<T = unknown>(options: LogicLxAppEvalOptions): Promise<T>;
}

/**
 * Capability for one selected running lxapp in a host automation run
 * (`HostRunAutomation.lxapp()`): the Logic driver plus test-run-only members.
 */
export interface LxAppDriver extends LogicLxAppDriver {
  /** The selected lxapp's page stack; `waitUntil: 'ready'` waits for `onReady`. */
  readonly nav: NavDriver;
  /** The window feedback layer over the app's window (toast, dialogs), driven as a GPU page; no `page` option. */
  readonly feedback: FeedbackDriver;
  /** Dev-only system dialog answer booking and native request recording. */
  readonly system?: SystemDialogDriver;
  /**
   * Test-only Logic `fetch` routing, scoped to the host automation run.
   *
   * Reading the property always works; its calls reject outside a host test
   * run (`lxdev test`): from app Logic, or in a host built without the
   * automation runtime.
   */
  readonly network: NetworkDriver;
  /**
   * The app's mocks in the host run: scenario states on top of the mock
   * selection, and a fresh handler state.
   *
   * Reading the property always works; its calls reject outside a host test
   * run (`lxdev test`).
   */
  readonly mock: MockDriver;
  /**
   * Isolated data profile rollback, scoped to the host automation run.
   *
   * Reading the property always works; its calls reject outside an isolated
   * run.
   */
  readonly profile: ProfileDriver;
  /**
   * Test clock for the selected lxapp's Logic, scoped to the host automation
   * run.
   *
   * Reading the property always works; its calls reject outside a host test
   * run (`lxdev test`).
   */
  readonly clock: ClockDriver;
  /**
   * The dialogs this lxapp's Logic opens while a test watches it.
   *
   * Reading the property always works; its calls reject outside a host test
   * run (`lxdev test`).
   */
  readonly dialogs: DialogDriver;
  /** Logic-runtime eval resolving to the call-trace envelope, for the test runner. */
  eval<T = unknown>(options: LxAppEvalOptions & { captureCalls: true }): Promise<LxAppEvalTrace<T>>;
  /**
   * Logic-runtime eval; evaluating the calling Logic runtime itself rejects.
   * `T` describes the expected JSON result; it is not runtime validation.
   */
  eval<T = unknown>(options: LxAppEvalOptions & { captureCalls?: false }): Promise<T>;
  /** Logic-runtime eval, resolving to the value or, with `captureCalls`, the call-trace envelope. */
  eval<T = unknown>(options: LxAppEvalOptions): Promise<T | LxAppEvalTrace<T>>;
}

// ======================= lxapp manager (host) =======================

/** One configured page in a runtime info payload. */
export interface LxAppPageEntry {
  /** Configured page name. */
  name: string;
  /** Page path. */
  path: string;
}

/** Runtime snapshot of a running lxapp. */
export interface LxAppRuntimeInfo {
  /** Its id. */
  appId: string;
  /** Its display name. */
  appName: string;
  /** Its version, from `lxapp.json`. */
  version: string;
  /** The channel it was installed from. */
  releaseType: string;
  /** The session it runs in; a reopen starts a new one. */
  sessionId: number;
  /** Its lifecycle state. */
  status: string;
  /** True while the lxapp holds a place in the host's page stack. */
  inStack: boolean;
  /** The host's home lxapp. */
  home: boolean;
  /** Its current page path, or `null`. */
  currentPage: string | null;
  /** The page it opens at. */
  initialRoute: string;
  /** Pages `lxapp.json` declares. */
  pagesCount: number;
  /** Those pages. */
  pageEntries: readonly LxAppPageEntry[];
  /** The page stack, root first. */
  pageStack: readonly string[];
  /** Its tab bar, or `null` without one. */
  tabBar: LxAppRuntimeTabBarInfo | null;
  /** Its navigation bar, or `null` without one. */
  navigationBar: LxAppRuntimeNavigationBarInfo | null;
  /** Where its package is unpacked. */
  lxappDir: string;
  /** Its data directory. */
  dataDir: string;
  /** Its cache directory. */
  cacheDir: string;
  /** Supported features keyed by Logic context id. */
  logicFeatures: Record<string, readonly string[]>;
}

/** Runtime NavigationBar state exposed for deterministic host-level assertions. */
export interface LxAppRuntimeNavigationBarInfo {
  /** The title shown. */
  title: string;
  /** The home button preference. */
  homeButton: 'auto' | 'hidden';
  /** Whether the home button shows. */
  homeButtonVisible: boolean;
}

/** Runtime TabBar state exposed for deterministic host-level assertions. */
export interface LxAppRuntimeTabBarInfo {
  /** How the bar is drawn. */
  presentation: 'standard' | 'immersive';
  /** The visibility preference. */
  visibility: 'auto' | 'visible' | 'hidden';
  /** Whether the bar shows. */
  effectiveVisible: boolean;
  /** The selected tab. */
  selectedIndex: number;
  /** Its tabs, in order. */
  items: ReadonlyArray<{
    /** Its position. */
    index: number;
    /** Its label. */
    label: string | null;
    /** Its icon path. */
    icon: string | null;
    /** Text in a badge, `true` for a dot without text, or `null`. */
    badge: string | true | null;
  }>;
}

/** Selects a running lxapp by id; defaults to the current app. */
export interface LxAppRef {
  /**
   * LxApp id, or `"current"`.
   * @default 'current'
   */
  app?: string;
}

/** Options of `open`. */
export interface LxAppOpenOptions {
  /** The lxapp to open. */
  appId: string;
  /** Initial page/path. */
  path?: string;
  /** The channel to open it from. */
  channel?: 'release' | 'draft';
}

/** What `open` opened. */
export interface LxAppOpenResult {
  /** The lxapp. */
  appId: string;
  /** The page it opened at. */
  path: string;
}

/** Options of `applink`. */
export interface ApplinkOptions {
  /** `https://` AppLink URL. */
  url: string | URL;
}

/** What the host did with an App Link. */
export interface ApplinkResult {
  /** The host took it. */
  accepted: boolean;
  /** The host's answer: 1 when accepted. */
  code: number;
}

/**
 * Cross-lxapp lifecycle and host-window access. Requires the `host` privilege
 * from app Logic; a host automation run needs no grant.
 *
 * `close`, `restart`, and `uninstall` reject when they target the calling app
 * itself. Use `lx.control.exit()` to self-exit.
 */
export interface LxAppManager {
  /**
   * Every running lxapp.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   */
  list(): Promise<readonly LxAppRuntimeInfo[]>;
  /**
   * The lxapp in front.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   */
  current(): Promise<LxAppSummary>;
  /**
   * Open an lxapp, installing nothing; resolves where it landed.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_NOT_FOUND} It is not installed.
   * @throws {E_INVALID_STATE} The host refused to open it.
   */
  open(options: LxAppOpenOptions): Promise<LxAppOpenResult>;
  /**
   * Inject an App Link (`lxdev host applink`). App `onOpen` gets it as `link`.
   * Host must match `appLinks.hosts`. Resolves when accepted, not when
   * navigation finishes.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} Not an `https` URL, a host outside `appLinks.hosts`, or a malformed `/lxapp/*` path.
   */
  applink(options: ApplinkOptions): Promise<ApplinkResult>;
  /**
   * Close an lxapp.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} It is the calling app.
   * @throws {E_NOT_FOUND} It is not running.
   */
  close(options?: LxAppRef): Promise<void>;
  /**
   * Close and reopen an lxapp.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} It is the calling app.
   * @throws {E_NOT_FOUND} It is not running.
   */
  restart(options?: LxAppRef): Promise<void>;
  /**
   * Uninstall an lxapp and its data.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} It is the calling app.
   * @throws {E_NOT_FOUND} It is not installed.
   */
  uninstall(options?: LxAppRef): Promise<void>;
  /**
   * Enumerate the host app's top-level windows (`lxdev host windows`).
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_NOT_SUPPORTED} The platform cannot enumerate its windows.
   */
  windows(): Promise<readonly AppWindowInfo[]>;
  /** PNG of a host app window (`lxdev host screenshot`); the session's
   *  focused or main window when `window` is absent.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_NOT_FOUND} No such window.
   * @throws {E_NOT_SUPPORTED} The platform cannot capture it.
   */
  screenshot(options?: WindowRef): Promise<Screenshot>;
}

// ======================= device (host) =======================

/** A device preset the runner can simulate (raw payload, snake_case-free). */
export interface DeviceEntry {
  /** Preset id. */
  id: string;
  /** Display name. */
  name: string;
  /** Form-factor group: `phone` | `fold` | `tablet` | `desktop`. */
  group: string;
  /** Logical width in points. */
  width: number;
  /** Logical height in points. */
  height: number;
  /** Device pixels per point: a GPU page's screenshot is `width * pixelRatio` wide. */
  pixelRatio: number;
  /** True for the currently selected device. */
  current: boolean;
  /** A folding device's postures, each with its own screen size; absent on a flat one. */
  postures?: readonly {
    /** Posture id, as `set({ posture })` takes it. */
    id: string;
    /** Display name. */
    label: string;
    /** Logical width in points. */
    width: number;
    /** Logical height in points. */
    height: number;
  }[];
}

/** The active device selection. */
export interface DeviceState {
  /** Preset id. */
  id: string;
  /** Display name. */
  name: string;
  /** Form-factor group. */
  group: string;
  /** Logical width in points (accounts for orientation). */
  width: number;
  /** Logical height in points (accounts for orientation). */
  height: number;
  /** True when rotated to landscape. */
  landscape: boolean;
  /** Device pixels per point. */
  pixelRatio: number;
  /** Simulated system appearance of the device screen. */
  appearance: "auto" | "light" | "dark";
  /** Simulated system text size, a factor of the default. */
  textScale: number;
  /** Simulated system contrast. */
  contrast: "standard" | "high";
  /** Active posture of a folding device. */
  posture?: string;
}

/** Options of `set`. */
export interface DeviceSetOptions {
  /** Device preset id (see `list()`); omit to keep the current device. */
  id?: string;
  /** Adaptive preset instead of `id` (`phone` | `fold` | `trifold` | `pad` | `desktop`). */
  preset?: "phone" | "fold" | "trifold" | "pad" | "desktop";
  /** Posture of a folding device (`outer` | `open` | `dual` | `tabletop`); one it lacks is an error. */
  posture?: "open" | "dual" | "outer" | "tabletop";
  /** `portrait` | `landscape`, the same as `landscape`. */
  orientation?: "portrait" | "landscape";
  /** Force landscape (`true`) or portrait (`false`); omit to use the
   * runner's normal device-selection behavior. */
  landscape?: boolean;
  /** Simulated appearance; omit to keep. */
  appearance?: "auto" | "light" | "dark";
  /** Simulated system text size as a factor of the default, 0.5 to 3; omit to keep. */
  textScale?: number;
  /** Simulated system contrast; omit to keep. */
  contrast?: "standard" | "high";
}

/**
 * Simulated-device control (`lxdev simulate`). Only functional in a host
 * runner that registered a device controller; otherwise every call rejects.
 */
export interface DeviceDriver {
  /**
   * Device presets the runner offers.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_NOT_SUPPORTED} The host registered no device controller.
   */
  list(): Promise<readonly DeviceEntry[]>;
  /**
   * The device selected now.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_NOT_SUPPORTED} The host registered no device controller.
   */
  get(): Promise<DeviceState>;
  /**
   * Change the simulated device; resolves the new selection.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_NOT_SUPPORTED} No device controller, or a preset or posture the device lacks.
   * @throws {E_INVALID_ARG} An unknown preset, appearance or contrast, or values that disagree.
   */
  set(options: DeviceSetOptions): Promise<DeviceState>;
}

// ======================= sensors (host) =======================

/** How the phone is held, by the edges of its screen as shown now. An angle left out is 0. */
export interface SensorPose {
  /** Degrees from flat, positive with the top edge raised. With `rollDeg` at most 90 together. */
  pitchDeg?: number;
  /** Degrees from flat, positive with the right edge lowered. */
  rollDeg?: number;
  /** Where the top edge points, in degrees clockwise from magnetic north. */
  headingDeg?: number;
}

/**
 * Moves the phone for its sensors: motion, compass, acceleration and turning rate all follow.
 * In place of a phone's own sensors, and the only ones in the Runner, where it lies flat and
 * faces north at first. Development hosts only.
 */
export interface SensorDriver {
  /**
   * Turn the phone to a pose in 0.2 s and keep it there until the test ends.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_NOT_SUPPORTED} The host has no sensors, as most desktops.
   * @throws {E_INVALID_ARG} An unknown option, or a pose no phone can take.
   * @throws {E_INVALID_STATE} Outside a host test run, or another run holds the phone.
   */
  pose(pose: SensorPose): Promise<void>;
  /**
   * Shake the phone once; resolves after a second, once it has lain still and the default
   * `cooldownMs` of 800 is over. With a longer one, wait before the next shake.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_NOT_SUPPORTED} The host has no sensors, as most desktops.
   * @throws {E_INVALID_STATE} Outside a host test run, or another run holds the phone.
   */
  shake(): Promise<void>;
}

// ======================= browser (host) =======================

/** Selects a browser tab by id; defaults to the current tab. */
export interface BrowserTabRef {
  /**
   * Tab id, or `"current"`.
   * @default 'current'
   */
  tab?: string;
}

/** Options of `open`. */
export interface BrowserOpenOptions {
  /** The page to open. */
  url: string | URL;
  /** Reuse an existing tab id instead of opening a new one. */
  tab?: string;
}

/** Options of `eval`. */
export interface BrowserEvalOptions extends BrowserTabRef {
  /** JavaScript evaluated in the tab's page. */
  js: string;
  /** After the eval, wait for a navigation it triggers. */
  waitNavigation?: boolean;
  /** With `waitNavigation`: wait until the load completes. */
  complete?: boolean;
  /** Milliseconds the script and any navigation may take. */
  timeoutMs?: number;
}

/** Options of `query`. */
export interface BrowserQueryOptions extends BrowserTabRef {
  /** CSS selector. */
  css: string;
  /** Longest text and value returned, in characters. */
  maxText?: number;
  /** Return untruncated text/value (ignores `maxText`). */
  full?: boolean;
}

/** An element: a `ref` from `snapshot`, or a CSS selector with `index` among its matches (default 0). */
export type BrowserTarget =
  | {
    /** A ref from `snapshot`. */
    ref: string;
    css?: never;
    index?: never;
  }
  | {
    /** CSS selector. */
    css: string;
    /**
     * Which match.
     * @default 0
     */
    index?: number;
    ref?: never;
  };

/** A target where the element is optional (the whole page when omitted). */
export type BrowserOptionalTarget = BrowserTarget | { ref?: never; css?: never; index?: never };

/**
 * Options every page action takes. Actions auto-wait up to `timeoutMs`
 * (default 5000, max 60000) for the target to be attached, visible, enabled,
 * editable (text input), uncovered (pointer input) and stable.
 */
export type BrowserActionOptions = BrowserTabRef & BrowserTarget & {
  /**
   * Milliseconds to wait for the target, at most 60000.
   * @default 5000
   */
  timeoutMs?: number;
  /** Add a snapshot of the page after the action: what changed (`diff`) or all of it (`full`). */
  snapshot?: 'diff' | 'full';
};

/** After the action, wait for the navigation it starts (within `timeoutMs`); `complete` waits for its load. */
export interface BrowserNavigationOptions {
  /** Wait for the navigation the action starts. */
  waitNavigation?: boolean;
  /** With `waitNavigation`, wait for its load to complete. */
  complete?: boolean;
}

/** Options of `click`. */
export type BrowserClickOptions = BrowserActionOptions & BrowserNavigationOptions & {
  /**
   * Mouse button.
   * @default 'left'
   */
  button?: 'left' | 'right' | 'middle';
  /**
   * Clicks in the sequence; 2 double-clicks.
   * @default 1
   */
  clickCount?: number;
};

/** Options of `drag`. */
export type BrowserDragOptions = BrowserActionOptions & {
  /** Where to drop. */
  to: BrowserTarget;
};

/** Options of `fill`. */
export type BrowserFillOptions = BrowserActionOptions & {
  /** The value to set. */
  text: string;
};

/** Types key by key into the element; `clear` empties it first. */
export type BrowserTypeOptions = BrowserActionOptions & {
  /** Text to type. */
  text: string;
  /** Empty the field first. */
  clear?: boolean;
};

/** Without a target the key goes to the focused element. */
export type BrowserPressOptions = BrowserTabRef & BrowserOptionalTarget & BrowserNavigationOptions & {
  /** A key name (`Enter`, `ArrowDown`) or a chord (`Control+a`). */
  key: string;
  /**
   * Milliseconds to wait for the target, at most 60000.
   * @default 5000
   */
  timeoutMs?: number;
  /** Add a snapshot of the page after the key: what changed (`diff`) or all of it (`full`). */
  snapshot?: 'diff' | 'full';
};

/** One `<option>`: a bare string matches a value first, then a label. */
export type BrowserOptionChoice =
  | string
  | {
    /** The option's value. */
    value: string;
  }
  | {
    /** The option's label. */
    label: string;
  }
  | {
    /** The option's position. */
    index: number;
  };

/** Options of `selectOption`. */
export type BrowserSelectOptionOptions = BrowserActionOptions & {
  /** The options to select; several for a multiple `<select>`. */
  options: readonly BrowserOptionChoice[];
};

/** Host file paths for a file input; the host decides which paths it may read. */
export type BrowserSetInputFilesOptions = BrowserActionOptions & {
  /** Paths on the host. */
  files: readonly string[];
};

/** Options of `snapshot`. */
export type BrowserSnapshotOptions = BrowserTabRef & BrowserOptionalTarget & {
  /**
   * `text` is the indented outline; `json` the node tree; `both`.
   * @default 'text'
   */
  format?: 'text' | 'json' | 'both';
  /** Most nodes to report. */
  maxNodes?: number;
  /** Most characters of outline to report. */
  maxChars?: number;
  /** Report only what changed since the previous snapshot of the same scope in this document. */
  sinceLast?: boolean;
};

/** One snapshot node (`format: 'json'`). */
export interface BrowserSnapshotNode {
  /** ARIA role. */
  role: string;
  /** Accessible name. */
  name?: string;
  /** Ref an action can target, for an interactive node. */
  ref?: string;
  /** Heading level. */
  level?: number;
  /** A control's value. */
  value?: string;
  /** A link's target. */
  url?: string;
  /** It lies outside the viewport. */
  offscreen?: boolean;
  /** The frame it is in, for a node inside an iframe. */
  frame?: string;
  /** ARIA states it has, such as `checked` or `expanded`. */
  states?: Record<string, boolean | 'mixed'>;
  /** A `<select>`'s options. */
  options?: ReadonlyArray<{
    /** Its label. */
    label: string;
    /** Its value. */
    value?: string;
    /** It is selected. */
    selected?: boolean;
    /** It is disabled. */
    disabled?: boolean;
  }>;
  /** `options` was cut. */
  optionsTruncated?: boolean;
  /** Child nodes. */
  children?: readonly BrowserSnapshotNode[];
}

/** The tab's page as an accessibility outline. */
export interface BrowserSnapshot {
  /** The page URL. */
  url: string;
  /** The page title. */
  title: string;
  /** The outline (`format: 'text' | 'both'`), one `- role "name" [ref=e3]` line per node. */
  text?: string;
  /** The node tree (`format: 'json' | 'both'`). */
  nodes?: readonly BrowserSnapshotNode[];
  /** `maxNodes` or `maxChars` cut it. */
  truncated: boolean;
  /** Nodes reported. */
  nodeCount: number;
  /** Refs issued. */
  refCount: number;
  /** The document that issued the refs; a navigation starts a new one. */
  generation: string;
  /** The viewport, in CSS pixels. */
  viewport: {
    /** Width. */
    width: number;
    /** Height. */
    height: number;
    /** Horizontal scroll offset. */
    scrollX: number;
    /** Vertical scroll offset. */
    scrollY: number;
    /** Device pixels per CSS pixel. */
    devicePixelRatio: number;
  };
  /** With `sinceLast`: `null` when there was no previous snapshot (`diffReason` says why). */
  diff?: {
    /** Nothing changed. */
    unchanged: boolean;
    /** Outline lines added. */
    added: readonly string[];
    /** Outline lines removed. */
    removed: readonly string[];
    /** The change as text. */
    text: string;
  } | null;
  /** Why `diff` is `null`. */
  diffReason?: string;
}

/** A rect in viewport CSS pixels. */
export interface BrowserRect {
  /** Left edge. */
  x: number;
  /** Top edge. */
  y: number;
  /** Width. */
  width: number;
  /** Height. */
  height: number;
}

/** What an action did; each action sets the fields that apply to it. */
export interface BrowserActionResult {
  /** The element acted on. */
  ref?: string;
  /** Delivered as real browser input rather than synthesized DOM events. */
  trusted?: boolean;
  /** The field's value after `fill`/`type` (omitted for passwords). */
  value?: string;
  /** `selectOption`: the options now selected. */
  selected?: ReadonlyArray<{
    /** Its label. */
    label: string;
    /** Its value. */
    value: string;
    /** Its position. */
    index: number;
  }>;
  /** `check`/`uncheck`: the state after. */
  checked?: boolean;
  /** `check`/`uncheck`: the action changed the state. */
  changed?: boolean;
  /** `setInputFiles`: what the input now holds. */
  files?: ReadonlyArray<{
    /** File name. */
    name: string;
    /** Size in bytes. */
    size: number;
    /** MIME type. */
    type: string;
  }>;
  /** `drag`: the drop target's ref. */
  to?: string;
  /** `scrollTo`: the element's rect after scrolling. */
  rect?: BrowserRect;
  /** The document the action ran in. */
  generation?: string;
  /** With `snapshot`; `navigated` when the action led to another document (then a full snapshot). */
  snapshot?: BrowserSnapshot & {
    /** The action led to another document. */
    navigated?: boolean;
  };
  /** With `waitNavigation`. */
  navigation?: BrowserWaitResult;
}

/** Options of `text`. */
export type BrowserTextOptions = BrowserTabRef & BrowserOptionalTarget & {
  /** Most characters to return. */
  maxChars?: number;
  /** Include navigation, header, footer and sidebars, not just the main content. */
  all?: boolean;
};

/** A page's readable content as Markdown. */
export interface BrowserText {
  /** The content. */
  markdown: string;
  /** `maxChars` cut it. */
  truncated: boolean;
  /** Characters before the cut. */
  totalChars: number;
  /** The page URL. */
  url: string;
  /** The page title. */
  title: string;
}

/** One console entry of a tab. */
export interface BrowserConsoleEntry {
  /** Increases per tab; pass the last one seen as `since`. */
  seq: number;
  /** `log`, `warn`, `error`, … */
  level: string;
  /** The message. */
  text: string;
  /** The page that logged it. */
  url?: string;
  /** Epoch milliseconds. */
  timestampMs: number;
}

/** Options of `console.list`. */
export interface BrowserConsoleListOptions extends BrowserTabRef {
  /** Only entries after this `seq`. */
  since?: number;
  /** Only these levels. */
  levels?: readonly string[];
}

/** Entries `console.list` read. */
export interface BrowserConsoleList {
  /** The entries, oldest first. */
  entries: readonly BrowserConsoleEntry[];
  /** Entries pushed out of the per-tab ring before they were read. */
  dropped: number;
  /** Pass as `since` to read only newer entries. */
  nextSeq: number;
}

/** What the tab's pages logged and threw, kept across navigations. */
export interface BrowserConsole {
  /**
   * Entries recorded for the tab.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   */
  list(options?: BrowserConsoleListOptions): Promise<BrowserConsoleList>;
  /**
   * Drop the tab's entries.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   */
  clear(options?: BrowserTabRef): Promise<void>;
}

/** Options of `screenshot`. */
export type BrowserScreenshotOptions = BrowserTabRef & BrowserOptionalTarget & {
  /** The whole scrollable page, not just the viewport. */
  fullPage?: boolean;
  /** Draw each visible ref's box and label over a viewport capture and return them as `marks`. */
  annotate?: boolean;
  /** For an element target: how long to wait for it. */
  timeoutMs?: number;
};

/** A picture of a tab. */
export interface BrowserScreenshot extends Screenshot {
  /** What it pictures. */
  scope: 'viewport' | 'full_page' | 'element';
  /** `annotate`: the boxes drawn. */
  marks?: ReadonlyArray<{
    /** The node's ref. */
    ref: string;
    /** Its role. */
    role: string;
    /** Its name. */
    name?: string;
    /** Its box. */
    box: BrowserRect;
  }>;
  /** `marks` was cut. */
  marksTruncated?: boolean;
  /** The viewport, in CSS pixels. */
  viewport?: {
    /** Width. */
    width: number;
    /** Height. */
    height: number;
    /** Device pixels per CSS pixel. */
    devicePixelRatio: number;
  };
  /** `fullPage`: the page size. */
  page?: {
    /** Width. */
    width: number;
    /** Height. */
    height: number;
  };
  /** Element target: its ref. */
  ref?: string;
  /** Element target: its rect. */
  rect?: BrowserRect;
  /** Cut at a platform limit (very tall pages, elements larger than the viewport on Apple). */
  clipped?: boolean;
}

/** Options of `scroll`. */
export interface BrowserScrollOptions extends BrowserTabRef {
  /** Horizontal delta in CSS pixels. */
  dx?: number;
  /** Vertical delta in CSS pixels; positive scrolls down. */
  dy?: number;
}

/**
 * A browser wait condition — pass **exactly one** of the condition fields.
 * `navigation` may add `complete` to wait for load completion.
 */
interface BrowserWaitFields extends BrowserTabRef {
  /** Wait for page load. */
  loaded?: true;
  /** Wait for a selector to exist. */
  exists?: string;
  /** Wait for a selector to be visible. */
  visible?: string;
  /** Wait for a selector to be hidden. */
  hidden?: string;
  /** Wait for a selector to be editable. */
  editable?: string;
  /** Wait until a JS expression is truthy. */
  js?: string;
  /** Wait for the URL to equal this. */
  url?: string;
  /** Wait for the URL to contain this. */
  urlContains?: string;
  /** Wait for a navigation. */
  navigation?: true;
  /** With `navigation`: baseline URL to detect a change from (default: any
   *  navigation satisfies it). */
  fromUrl?: string;
  /** With `navigation`: wait until the load completes. */
  complete?: boolean;
  /**
   * Milliseconds to wait, at most 60000.
   * @default 10000
   */
  timeoutMs?: number;
}

type BrowserWaitConditionKey = 'loaded' | 'exists' | 'visible' | 'hidden' | 'editable' | 'js' | 'url' | 'urlContains' | 'navigation';

/** Exactly one condition; ambiguous and empty waits are rejected by the runtime. */
export type BrowserWaitOptions = Pick<BrowserWaitFields, 'tab' | 'timeoutMs' | 'fromUrl' | 'complete'> & {
  [K in BrowserWaitConditionKey]: Required<Pick<BrowserWaitFields, K>> &
    Partial<Record<Exclude<BrowserWaitConditionKey, K>, never>>;
}[BrowserWaitConditionKey];

/** Browser query payload; it does not carry lxapp-only identity/index fields. */
export interface BrowserElementInfo {
  /** Something matched. */
  exists: boolean;
  /** It is rendered. */
  visible: boolean;
  /** It is enabled. */
  enabled: boolean;
  /** It takes typed text. */
  editable: boolean;
  /** Its text, cut to `maxText`. */
  text?: string;
  /** `text` was cut. */
  textTruncated?: boolean;
  /** Its form value, cut to `maxText`. */
  value?: string;
  /** `value` was cut. */
  valueTruncated?: boolean;
  /** Its box in the viewport. */
  rect?: ElementRect;
}

/** What a browser wait saw when it was met. */
export interface BrowserWaitResult {
  /** Milliseconds it waited. */
  elapsedMs: number;
  /** The URL when it was met. */
  currentUrl?: string;
  /** The element, for a selector condition. */
  element?: BrowserElementInfo;
  /** The expression's value, for `js`. */
  value?: unknown;
}

/** What `eval` with `waitNavigation` resolves to. */
export interface BrowserEvalResult<T = unknown> {
  /** The script's value. */
  value: T;
  /** The navigation it waited for. */
  navigation: BrowserWaitResult;
}

/** One browser tab. */
export interface BrowserTab {
  /** Its id. */
  tabId: string;
  /** Its surface path. */
  path: string;
  /** Its session. */
  sessionId: number;
  /** The page URL. */
  currentUrl?: string;
  /** The page title. */
  title?: string;
  /** It has history to go back to. */
  canGoBack: boolean;
  /** It has history to go forward to. */
  canGoForward: boolean;
}

/** What `open` opened. */
export interface BrowserOpenResult {
  /** The tab id. */
  tab: string;
}

/** A cookie's `SameSite` policy. */
export type CookieSameSite = 'Lax' | 'Strict' | 'None';

/** Options of `cookies.set`. */
export interface CookieSetOptions extends BrowserTabRef {
  /** Cookie name. */
  name: string;
  /** Cookie value. */
  value: string;
  /** The URL the cookie belongs to; the tab's URL when absent. */
  url?: string | URL;
  /** Domain it is sent to. */
  domain?: string;
  /**
   * Cookie path.
   * @default '/'
   */
  path?: string;
  /** Only sent over HTTPS. */
  secure?: boolean;
  /** Hidden from page scripts. */
  httpOnly?: boolean;
  /** Expiry, epoch ms; a session cookie when absent. */
  expiresUnixMs?: number;
  /** `SameSite` policy. */
  sameSite?: CookieSameSite;
}

/** Options of `cookies.delete`. */
export interface CookieDeleteOptions extends BrowserTabRef {
  /** Cookie name. */
  name: string;
  /** Its domain. */
  domain: string;
  /**
   * Cookie path.
   * @default '/'
   */
  path?: string;
}

/** Options of `cookies.list`. */
export interface CookieListOptions extends BrowserTabRef {
  /** List cookies for every domain, not just the tab's URL. */
  all?: boolean;
}

/** A cookie from the WebView store. */
export interface BrowserCookie {
  /** Cookie name. */
  name: string;
  /** Cookie value. */
  value: string;
  /** Its domain. */
  domain: string;
  /** Its path. */
  path: string;
  /** Sent only to its exact host. */
  hostOnly?: boolean;
  /** Only sent over HTTPS. */
  secure: boolean;
  /** Hidden from page scripts. */
  httpOnly: boolean;
  /** Expires with the session. */
  session: boolean;
  /** Expiry, epoch ms. */
  expiresUnixMs?: number;
  /** `SameSite` policy. */
  sameSite?: CookieSameSite;
}

/** The tab's WebView cookie store. */
export interface BrowserCookies {
  /**
   * Cookies for the tab's URL, or every domain with `all`.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   */
  list(options?: CookieListOptions): Promise<readonly BrowserCookie[]>;
  /**
   * Set a cookie.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   */
  set(options: CookieSetOptions): Promise<void>;
  /**
   * Delete a cookie.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   */
  delete(options: CookieDeleteOptions): Promise<void>;
  /**
   * Delete every cookie.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   */
  clear(options?: BrowserTabRef): Promise<void>;
}

/**
 * The host app's browser tabs: the same page primitives as `lxdev browser`.
 * Take a `snapshot`, then act on its refs (or on a CSS selector).
 *
 * A failed page action rejects with `code` set to its `BrowserFailureKind`
 * and `data` saying how to recover; after `stale_ref`, take a new snapshot.
 *
 * `data` may carry `target` (the element), `available` (`selectOption`'s
 * choices), `hint` (an input's expected format), and `timedOut` +
 * `timeoutMs` when the action waited its whole budget.
 */
export interface BrowserDriver {
  /**
   * Open a URL in a new tab, or in `tab`.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   */
  open(options: BrowserOpenOptions): Promise<BrowserOpenResult>;
  /**
   * Every tab.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   */
  tabs(): Promise<readonly BrowserTab[]>;
  /**
   * The shown tab, or `null`.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   */
  current(): Promise<BrowserTab | null>;
  /**
   * Show a tab.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   */
  activate(options?: BrowserTabRef): Promise<BrowserTab>;
  /**
   * Close a tab.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   */
  close(options?: BrowserTabRef): Promise<void>;
  /**
   * Reload a tab.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   */
  reload(options?: BrowserTabRef): Promise<void>;
  /**
   * Go back in a tab's history.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   */
  back(options?: BrowserTabRef): Promise<void>;
  /**
   * Go forward in a tab's history.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   */
  forward(options?: BrowserTabRef): Promise<void>;
  /**
   * Evaluate JS; with `waitNavigation` resolves to `{ value, navigation }`.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   */
  eval<T = unknown>(options: BrowserEvalOptions & {
    /** Wait for a navigation the script triggers. */
    waitNavigation: true;
  }): Promise<BrowserEvalResult<T>>;
  /**
   * Evaluate JS; resolves to its value.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   */
  eval<T = unknown>(options: BrowserEvalOptions & {
    /** Off: resolve to the value alone. */
    waitNavigation?: false;
  }): Promise<T>;
  /**
   * Evaluate JS; resolves to its value, or with `waitNavigation` to `{ value, navigation }`.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   */
  eval<T = unknown>(options: BrowserEvalOptions): Promise<T | BrowserEvalResult<T>>;
  /**
   * Read an element's state.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   */
  query(options: BrowserQueryOptions): Promise<BrowserElementInfo>;
  /**
   * Wait for a condition (pass exactly one condition field).
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege. Other failures carry a `BrowserFailureKind` `code`.
   */
  wait(options: BrowserWaitOptions): Promise<BrowserWaitResult>;
  /**
   * The page's (or a subtree's) accessibility outline with element refs.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege. Other failures carry a `BrowserFailureKind` `code`.
   */
  snapshot(options?: BrowserSnapshotOptions): Promise<BrowserSnapshot>;
  /**
   * Click an element.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege. Other failures carry a `BrowserFailureKind` `code`.
   */
  click(options: BrowserClickOptions): Promise<BrowserActionResult>;
  /**
   * Rest the pointer on an element.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege. Other failures carry a `BrowserFailureKind` `code`.
   */
  hover(options: BrowserActionOptions): Promise<BrowserActionResult>;
  /**
   * Drag an element onto another.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege. Other failures carry a `BrowserFailureKind` `code`.
   */
  drag(options: BrowserDragOptions): Promise<BrowserActionResult>;
  /**
   * Set the field's value in one step.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege. Other failures carry a `BrowserFailureKind` `code`.
   */
  fill(options: BrowserFillOptions): Promise<BrowserActionResult>;
  /**
   * Type into an element key by key.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege. Other failures carry a `BrowserFailureKind` `code`.
   */
  type(options: BrowserTypeOptions): Promise<BrowserActionResult>;
  /**
   * Press a key or chord.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege. Other failures carry a `BrowserFailureKind` `code`.
   */
  press(options: BrowserPressOptions): Promise<BrowserActionResult>;
  /**
   * Scroll the viewport by `dx`/`dy` CSS pixels.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege. Other failures carry a `BrowserFailureKind` `code`.
   */
  scroll(options: BrowserScrollOptions): Promise<void>;
  /**
   * Scroll an element into view.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege. Other failures carry a `BrowserFailureKind` `code`.
   */
  scrollTo(options: BrowserActionOptions): Promise<BrowserActionResult>;
  /**
   * Select options of a `<select>`.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege. Other failures carry a `BrowserFailureKind` `code`.
   */
  selectOption(options: BrowserSelectOptionOptions): Promise<BrowserActionResult>;
  /**
   * Check a checkbox, radio or switch (or the one a label controls); a no-op when already checked.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege. Other failures carry a `BrowserFailureKind` `code`.
   */
  check(options: BrowserActionOptions): Promise<BrowserActionResult>;
  /**
   * Clear a checkbox or switch; a no-op when already clear.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege. Other failures carry a `BrowserFailureKind` `code`.
   */
  uncheck(options: BrowserActionOptions): Promise<BrowserActionResult>;
  /**
   * Set the files of a file input.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege. Other failures carry a `BrowserFailureKind` `code`.
   */
  setInputFiles(options: BrowserSetInputFilesOptions): Promise<BrowserActionResult>;
  /**
   * The page's main readable content (or an element's) as Markdown.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege. Other failures carry a `BrowserFailureKind` `code`.
   */
  text(options?: BrowserTextOptions): Promise<BrowserText>;
  /**
   * Picture the viewport, the whole page, or an element.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege. Other failures carry a `BrowserFailureKind` `code`.
   */
  screenshot(options?: BrowserScreenshotOptions): Promise<BrowserScreenshot>;
  /** The tabs' console logs. */
  readonly console: BrowserConsole;
  /** The tabs' cookies. */
  readonly cookies: BrowserCookies;
}

// ======================= page input (app window) =======================

/** Named host window target (`'main'`, `'focused'`, `'overlay'`) or concrete window id. */
export type HostWindowTarget = 'main' | 'focused' | 'overlay' | (string & {});

/** Targets a host window. Pointer/screenshot default to `'main'`; key defaults to `'focused'`. */
export interface WindowRef {
  /** Window target: `'main'`, `'focused'`, `'overlay'`, or a window id from `windows()`. */
  window?: HostWindowTarget;
}

/** One top-level window of the host app. */
export interface AppWindowInfo {
  /** Window id. */
  id: string;
  /** Its title. */
  title?: string;
  /** Width in points. */
  width?: number;
  /** Height in points. */
  height?: number;
  /** It has focus. */
  focused?: boolean;
  /** It is the main window. */
  main?: boolean;
  /** It is on screen. */
  visible?: boolean;
}

/** Result of a dispatched input action. */
export interface InputResult {
  /** The window the input went to. */
  windowId: string;
  /** The action kind that was dispatched. */
  action: string;
}

/** A mouse button. */
export type MouseButton = 'left' | 'right' | 'middle';

/** A coordinate as `[x, y]` (the `--at X,Y` flag form). */
export type Point = [number, number];

/** Options of `pointer.move`. */
export interface PointerAtOptions extends WindowRef {
  /** Target coordinate in page (CSS) pixels. */
  at: Point;
}

/** Options of `pointer.down` and `pointer.up`. */
export interface PointerButtonOptions extends PointerAtOptions {
  /**
   * The button.
   * @default 'left'
   */
  button?: MouseButton;
}

/** Options of `pointer.click`. */
export interface PointerClickOptions extends PointerButtonOptions {
  /**
   * Number of clicks to report in the event.
   * @default 1
   */
  clickCount?: number;
}

/** Options of `pointer.drag`. */
export interface PointerDragOptions extends WindowRef {
  /** Start, in page pixels. */
  from: Point;
  /** End, in page pixels. */
  to: Point;
  /** The button. */
  button?: MouseButton;
}

/** Options of `pointer.scroll`. */
export interface PointerScrollOptions extends PointerAtOptions {
  /** Horizontal scroll delta in page pixels. */
  dx?: number;
  /** Vertical scroll delta in page pixels. Positive scrolls down. */
  dy?: number;
}

/** App-window pointer input at page coordinates (`lxdev host pointer`). */
export interface PagePointer {
  /**
   * Move the pointer.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   */
  move(options: PointerAtOptions): Promise<InputResult>;
  /**
   * Press a button.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   */
  down(options: PointerButtonOptions): Promise<InputResult>;
  /**
   * Release a button.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   */
  up(options: PointerButtonOptions): Promise<InputResult>;
  /**
   * Click at a point.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   */
  click(options: PointerClickOptions): Promise<InputResult>;
  /**
   * Drag from one point to another.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   */
  drag(options: PointerDragOptions): Promise<InputResult>;
  /**
   * Scroll with the wheel at a point.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   */
  scroll(options: PointerScrollOptions): Promise<InputResult>;
}

/** The device a gesture imitates; the platform picks its own when omitted. */
export type GestureInput = 'touch' | 'mouse' | 'trackpad';
/** Direction the finger moves. */
export type GestureDirection = 'up' | 'down' | 'left' | 'right';

/** A gesture path: page CSS pixels, or window points with `window`. */
export type GestureShape =
  | {
    /** A straight drag. */
    kind: 'line';
    /** Start. */
    from: Point;
    /** End. */
    to: Point;
    /** Milliseconds the move takes. */
    durationMs: number;
    /** Move events along the way. */
    steps?: number;
    /** Milliseconds to hold still at `to` before lifting. */
    holdMs?: number;
  }
  | {
    /** A quick flick that ends moving. */
    kind: 'fling';
    /** Start. */
    from: Point;
    /** Where the finger moves. */
    direction: GestureDirection;
    /** Release speed in points per second. */
    velocity: number;
  }
  | {
    /** A long press. */
    kind: 'hold';
    /** Where. */
    at: Point;
    /** Milliseconds held. */
    durationMs: number;
  }
  | {
    /** Quick presses the system counts as one double or triple click (or tap). */
    kind: 'tap';
    /** Where. */
    at: Point;
    /** Presses: 1, 2 or 3 (default 1). */
    count?: number;
  }
  /** Two fingers `fromSpan` apart about `centre`, ending `toSpan` apart with the centre moved by `pan`. */
  | {
    /** A two-finger pinch. */
    kind: 'pinch';
    /** Midpoint of the fingers. */
    centre: Point;
    /** Distance between the fingers at the start. */
    fromSpan: number;
    /** Distance between the fingers at the end. */
    toSpan: number;
    /** How far the centre moves. */
    pan?: Point;
    /** Milliseconds it takes. */
    durationMs: number;
  }
  /** A wheel at `at` scrolling `delta` points (positive toward the right and the bottom); `phased` is a trackpad's scroll. */
  | {
    /** A wheel or trackpad scroll. */
    kind: 'wheel';
    /** Where. */
    at: Point;
    /** Distance scrolled. */
    delta: Point;
    /** Held Control: a pinch-zoom on a trackpad. */
    ctrl?: boolean;
    /** Sent as a trackpad's phased scroll. */
    phased?: boolean;
  };

/** Options of `gesture.perform`. */
export interface GestureOptions {
  /** The path. */
  shape: GestureShape;
  /** `hold` keeps the pointer down; pass the result's `finger` to continue it. */
  end?: 'up' | 'cancel' | 'hold';
  /** A held finger from an earlier `end: 'hold'` to continue. */
  finger?: number;
  /** The device to imitate. */
  input?: GestureInput;
  /** Page name or instance id; the current page when absent. */
  page?: string;
  /** Window points on the host window instead of a page. */
  window?: string | true;
  /** The window's feedback layer instead of a page or window, in its own points; not with `page` or `window`. */
  feedback?: true;
}

/** What a gesture did. */
export interface GestureResult {
  /** The device it imitated. */
  input: GestureInput;
  /** `window`: through the platform's input dispatch; `view`: straight into the target view. */
  delivered: 'window' | 'view';
  /** Input events sent. */
  events: number;
  /** Milliseconds it took. */
  durationMs: number;
  /** The held finger, with `end: 'hold'`. */
  finger?: number;
  /** Why a host that injects into its window put this one straight into the view. */
  reason?: 'receiver_unsupported';
}

/** Options of `receiver`: a point of the page (or `window`), in its own points. */
export interface GestureReceiverOptions extends GestureViewportOptions {
  /** The window's feedback layer instead of a page or window, in its own points; not with `page` or `window`. */
  feedback?: true;
  /** Horizontal position. */
  x: number;
  /** Vertical position. */
  y: number;
}

/** Who takes a touch, as the host's own input dispatch picks it. */
export type InputReceiverKind = 'page' | 'feedback' | 'chrome' | 'system' | 'other';

/** The view a press at a point reaches. */
export interface InputReceiver {
  /** The point in window points: a `window` gesture there lands where the touch does. */
  windowPoint: readonly [number, number];
  /** Who takes it; `label` names it in a refusal. */
  receiver: {
    /** What kind of view it is. */
    kind: InputReceiverKind;
    /** The app of a page, or the app whose window the feedback layer covers. */
    appId?: string;
    /** The page instance, for `page`. */
    pageInstanceId?: string;
    /** A name for it a person reads, as a refusal shows it. */
    label: string;
  };
  /** The node a press there picks in a GPU page or the feedback layer. */
  node?: {
    /** The node's stable id in the page's tree. */
    identity: string;
    /** Its `data-testid`, when it has one. */
    testId?: string;
    /** Its element tag. */
    tag: string;
  };
}

/** Where a pull-to-refresh is. */
export type RefreshPhase = 'idle' | 'pulling' | 'armed' | 'refreshing' | 'ending';

/** A page's pull-to-refresh indicator; `offset` in page CSS pixels. */
export interface RefreshIndicator {
  /** Where it is. */
  phase: RefreshPhase;
  /** How far it is pulled, in page CSS pixels. */
  offset: number;
}

/** Host chrome a user can press, from the host's own view or accessibility tree. */
export interface ChromeElement {
  /** Its accessible label. */
  label: string;
  /** `bar`: the tab bar's own frame, with an empty label. */
  role: 'tab' | 'button' | 'text' | 'bar';
  /** `tabBar`, `navigationBar`, `capsule`, `sidebar` or `window`. */
  scope: string;
  /** It is the selected tab. */
  selected: boolean;
  /** `[x, y, width, height]` in window points. */
  bounds: readonly [number, number, number, number];
}

/**
 * `chrome`: `chrome()` reads the host's bars and window controls.
 * `refreshIndicator`: `refreshIndicator()` reads pull to refresh.
 * `hostInput`: injected input reaches the host's own views around the page.
 */
export type HostCapability = 'chrome' | 'refreshIndicator' | 'hostInput';

/** Options of `orientWindow`. */
export interface GestureOrientOptions {
  /** The shape to turn the window to. */
  orientation: 'landscape' | 'portrait';
}

/** The window size `orientWindow` reached, in points. */
export interface GestureWindowSize {
  /** Width. */
  width: number;
  /** Height. */
  height: number;
}

/** Options of `chrome`. */
export interface GestureChromeOptions {
  /** Only this scope, such as `tabBar`. */
  scope?: string;
}

/** Options of `refreshIndicator`. */
export interface GesturePageOptions {
  /** Page name or instance id; the current page when absent. */
  page?: string;
}

/** Options of `viewport`. */
export interface GestureViewportOptions extends GesturePageOptions {
  /** The host window instead of a page: `true` for the app's, or a window id. */
  window?: string | true;
}

/** The on-screen part of a page or window, in its own points. */
export interface GestureViewport {
  /** Left edge. */
  left: number;
  /** Top edge. */
  top: number;
  /** Width. */
  width: number;
  /** Height. */
  height: number;
}

/** Options of `edgeBack`. */
export interface GestureEdgeBackOptions {
  /**
   * The edge the swipe starts from.
   * @default 'left'
   */
  edge?: 'left' | 'right';
  /** Window id; the app's window when absent. */
  window?: string;
}

/** Real pointer gestures; `E_NOT_SUPPORTED` where the host cannot inject them. */
export interface PageGesture {
  /**
   * Turn the host window wider or taller than it is, as a desktop user resizes it.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_NOT_SUPPORTED} The host window cannot be resized.
   */
  orientWindow(options: GestureOrientOptions): Promise<GestureWindowSize>;
  /**
   * Pressable host chrome, optionally in one `scope`.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_NOT_SUPPORTED} The host cannot read its chrome.
   */
  chrome(options?: GestureChromeOptions): Promise<readonly ChromeElement[]>;
  /**
   * Perform a gesture as real input.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_NOT_SUPPORTED} The host cannot inject the input.
   */
  perform(options: GestureOptions): Promise<GestureResult>;
  /**
   * Which view a press at a point of the page (or `window`) reaches.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_NOT_SUPPORTED} The host cannot tell.
   */
  receiver(options: GestureReceiverOptions): Promise<InputReceiver>;
  /** The devices this host can imitate; empty where it cannot inject. */
  inputs(): readonly GestureInput[];
  /** Host automation beyond page gestures; empty where there is none. */
  capabilities(): readonly HostCapability[];
  /**
   * The on-screen part of the page (or `window`), in its own points.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   */
  viewport(options?: GestureViewportOptions): Promise<GestureViewport>;
  /**
   * The page's pull-to-refresh indicator.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_NOT_SUPPORTED} The page has no pull-to-refresh indicator.
   */
  refreshIndicator(options?: GesturePageOptions): Promise<RefreshIndicator>;
  /**
   * The system back swipe.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_NOT_SUPPORTED} The system does not take injected input.
   */
  edgeBack(options?: GestureEdgeBackOptions): Promise<Omit<GestureResult, 'finger'>>;
}

/** Canonical cross-platform modifier vocabulary; `meta` maps to the platform
 *  meta key (Command on macOS, Windows key on Windows). */
export type KeyModifier = 'ctrl' | 'shift' | 'alt' | 'meta';

/** Options of `key.type`. */
export interface KeyTypeOptions extends WindowRef {
  /** Text to type. */
  text: string;
  /** One key event carrying the whole text, instead of a key per character. */
  raw?: boolean;
}

/** Options of `key.press`. */
export interface KeyPressOptions extends WindowRef {
  /** A printable character or a named key (`return`, `tab`, `escape`, `delete`, `space`, arrows). */
  key: string;
  /** Modifiers held during the key. */
  modifiers?: readonly KeyModifier[];
}

/**
 * App-window keyboard input to the focused control (`lxdev host key`). On a GPU
 * page `press` reaches its focused element in-process (Shift chords only) and `type`
 * rejects: use a locator's `type` or `fill`.
 */
export interface PageKey {
  /**
   * Type text into the focused control.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_NOT_SUPPORTED} The page is a GPU page; use a locator's `type` or `fill`.
   */
  type(options: KeyTypeOptions): Promise<InputResult>;
  /**
   * A bare key name is `{ key }`.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} An unknown key name.
   * @throws {E_NOT_SUPPORTED} A chord a GPU page does not take.
   */
  press(options: KeyPressOptions | string): Promise<InputResult>;
}

// ======================= desktop (host) =======================

/** A rectangle in backend-native global desktop coordinates. */
export interface DesktopRect {
  /** Left edge. */
  x: number;
  /** Top edge. */
  y: number;
  /** Width. */
  w: number;
  /** Height. */
  h: number;
}

/** A monitor/display. */
export interface DesktopDisplay {
  /** Display id. */
  id: string;
  /** It is the primary display. */
  primary: boolean;
  /** Its full area. */
  bounds: DesktopRect;
  /** Its area without taskbar, dock and menu bar. */
  workArea: DesktopRect;
  /** Display DIP-to-physical scale. */
  scale: number;
  /** Dots per inch. */
  dpi: number;
}

/** A top-level OS window. */
export interface DesktopWindowInfo {
  /** Window id. */
  id: string;
  /** Its title. */
  title: string;
  /** Owning process name. */
  process: string;
  /** Owning process id. */
  pid: number;
  /** Its frame. */
  bounds: DesktopRect;
  /** The display it is on. */
  displayId: string;
  /**
   * Display DIP-to-physical scale. `bounds` are already backend-native; do not
   * multiply them by this value.
   */
  scale: number;
  /** Dots per inch of its display. */
  dpi: number;
  /** It is on screen. */
  visible: boolean;
  /** It has focus. */
  focused: boolean;
  /** It is minimized. */
  minimized: boolean;
  /** It is maximized. */
  maximized: boolean;
  /** It stays above other windows. */
  alwaysOnTop: boolean;
  /** Front-to-back z index (0 = frontmost). */
  z: number;
}

/** Generic acknowledgement for input/mutation commands. */
export interface DesktopAck {
  /** The command took effect. */
  ok: boolean;
  /** The action run. */
  action: string;
}

/** OS permissions desktop automation needs. */
export interface DesktopPermissions {
  /** Accessibility access. */
  accessibility: boolean;
  /** Screen recording access. */
  screenRecording: boolean;
  /** Synthetic input access. */
  input: boolean;
}

/** What the backend can do here. */
export interface DesktopCapabilities {
  /** List displays. */
  displays: boolean;
  /** List windows. */
  windows: boolean;
  /** Capture the screen. */
  screenshot: boolean;
  /** Capture a covered window as it is. */
  windowScreenshotOcclusionIndependent: boolean;
  /** Read a pixel. */
  pixel: boolean;
  /** Synthetic mouse input. */
  pointer: boolean;
  /** Synthetic keyboard input. */
  key: boolean;
  /** Move, resize and focus windows. */
  windowManagement: boolean;
  /** Clipboard access. */
  clipboard: boolean;
  /** Accessibility tree access. */
  axTree: boolean;
  /** Text recognition. */
  ocr: boolean;
  /** Image matching. */
  imageMatch: boolean;
}

/** What `doctor` reports. */
export interface DesktopDoctor {
  /** Backend name. */
  backend: string;
  /** Operating system. */
  os: string;
  /** Its version. */
  osVersion: string;
  /** What the backend can do. */
  capabilities: DesktopCapabilities;
  /** Permissions granted. */
  permissions: DesktopPermissions;
}

/** One pixel's colour. */
export interface DesktopPixel {
  /** X coordinate. */
  x: number;
  /** Y coordinate. */
  y: number;
  /** Colour as `#rrggbb`. */
  hex: string;
  /** Red, 0 to 255. */
  r: number;
  /** Green, 0 to 255. */
  g: number;
  /** Blue, 0 to 255. */
  b: number;
}

/** A desktop capture. */
export interface DesktopCapture extends Screenshot {
  /** True when the capture ignored occlusion (window PrintWindow path). */
  occlusionIndependent: boolean;
  /** Backend that captured it. */
  backend: string;
}

/** What the clipboard holds. */
export interface DesktopClipboardContent {
  /** Formats on the clipboard. */
  availableFormats: readonly string[];
  /** Its text, or `null` without any. */
  text: string | null;
}

/** A node in the native accessibility tree. */
export interface DesktopAxNode {
  /** Node id. */
  id: string;
  /** Accessibility role. */
  role: string;
  /** Accessible name. */
  name: string;
  /** Its value. */
  value?: string;
  /** It is enabled. */
  enabled: boolean;
  /** It has focus. */
  focused: boolean;
  /** Its frame. */
  rect: DesktopRect;
  /** Child nodes. */
  children?: readonly DesktopAxNode[];
}

/** A running process. */
export interface DesktopProcessInfo {
  /** Process id. */
  pid: number;
  /** Process name. */
  name: string;
}

/** Options of `snapshot`. */
export interface DesktopSnapshotOptions {
  /** Window id from `windows()`. */
  window: string;
  /** Skip the accessibility tree. */
  noAx?: boolean;
  /** Limit ax tree depth. */
  depth?: number;
}

/** What `snapshot` read of a window. */
export interface DesktopSnapshot {
  /** The window. */
  window: DesktopWindowInfo;
  /** PNG capture, or `null` when unavailable. */
  screenshot: (Screenshot & {
    /** It ignored windows covering it. */
    occlusionIndependent: boolean;
  }) | null;
  /** AX tree, `null` when `noAx` or unavailable. */
  ax: DesktopAxNode | null;
}

/** What `app.launch` started. */
export interface DesktopLaunchResult {
  /** Durable target pid — prefer this for follow-up quit/kill. */
  pid: number;
  /** The launcher's pid, which may exit at once. */
  launcherPid: number;
  /** The window it waited for, with `waitWindow`. */
  window?: DesktopWindowInfo;
}

/**
 * Selects a desktop window: exactly one of `window` (id from `windows()`) or
 * `match` (query `text | title: | class: | process: | pid:`, must resolve to
 * exactly one window).
 */
export type DesktopWindowSel =
  | {
    /** Window id from `windows()`. */
    window: string;
    match?: never;
  }
  | {
    window?: never;
    /** Window match query. */
    match: string;
  };

/** Options of `windows`. */
export interface DesktopWindowsOptions {
  /** Match query (`text | title: | class: | process: | pid:`); a `pid:` takes a number. */
  match?: string;
}

/** Capture target — at most one of `display` / `window` / `region`;
 *  omit all to capture the whole virtual screen. */
export interface DesktopScreenshotOptions {
  /** Monitor by 1-based index (as listed by `displays()`). */
  display?: number;
  /** Window by id (occlusion-independent capture). */
  window?: string;
  /** Region as `[x, y, w, h]` in desktop coordinates. */
  region?: readonly [number, number, number, number];
}

/** A point on the desktop. */
export interface DesktopAtOptions {
  /** Coordinate in backend-native desktop pixels. */
  at: Point;
}

/** Optional background-input target: a `window` id (resolved to its owning
 *  process) or an explicit `pid`. Omit both for foreground input. */
export interface DesktopInputTarget {
  /** Window id; input goes to its process. */
  window?: string;
  /** Process id to send input to. */
  pid?: number;
}

/** Options of `pointer.move`. */
export interface DesktopPointerAtOptions extends DesktopInputTarget {
  /** Coordinate in backend-native desktop pixels. */
  at: Point;
}

/** Options of `pointer.down` and `pointer.up`. */
export interface DesktopPointerButtonOptions extends DesktopPointerAtOptions {
  /** The button. */
  button?: MouseButton;
}

/** Options of `pointer.click`. */
export interface DesktopPointerClickOptions extends DesktopPointerButtonOptions {
  /**
   * Clicks in the sequence, 1 to 32.
   * @default 1
   */
  clickCount?: number;
}

/** Options of `pointer.drag`. */
export interface DesktopPointerDragOptions extends DesktopInputTarget {
  /** Start, in desktop coordinates. */
  from: Point;
  /** End, in desktop coordinates. */
  to: Point;
  /** The button. */
  button?: MouseButton;
}

/** Options of `pointer.scroll`. */
export interface DesktopPointerScrollOptions extends DesktopPointerAtOptions {
  /** Horizontal scroll delta in notches. */
  dx?: number;
  /** Vertical scroll delta in notches. */
  dy?: number;
}

/** Synthetic physical mouse input at desktop coordinates. */
export interface DesktopPointer {
  /**
   * Move the pointer.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} `at` is not `[x, y]`, or a malformed `window` id.
   * @throws {E_NOT_FOUND} The `window` is gone: `reason` `'staleTarget'`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this, or Windows was given a `window` or `pid`: it has no background input.
   * @throws {E_PERMISSION_DENIED} macOS has not granted posting input events, which input outside this app's own windows needs.
   * @throws {E_IO} The OS refused the input event.
   */
  move(options: DesktopPointerAtOptions): Promise<DesktopAck>;
  /**
   * Press a button.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} `at` is not `[x, y]`, or an unknown `button`, or a malformed `window` id.
   * @throws {E_NOT_FOUND} The `window` is gone: `reason` `'staleTarget'`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this, or Windows was given a `window` or `pid`: it has no background input.
   * @throws {E_PERMISSION_DENIED} macOS has not granted posting input events, which input outside this app's own windows needs.
   * @throws {E_IO} The OS refused the input event.
   */
  down(options: DesktopPointerButtonOptions): Promise<DesktopAck>;
  /**
   * Release a button.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} `at` is not `[x, y]`, or an unknown `button`, or a malformed `window` id.
   * @throws {E_NOT_FOUND} The `window` is gone: `reason` `'staleTarget'`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this, or Windows was given a `window` or `pid`: it has no background input.
   * @throws {E_PERMISSION_DENIED} macOS has not granted posting input events, which input outside this app's own windows needs.
   * @throws {E_IO} The OS refused the input event.
   */
  up(options: DesktopPointerButtonOptions): Promise<DesktopAck>;
  /**
   * Click at a point.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} `at` is not `[x, y]`, an unknown `button`, or `clickCount` outside 1–32, or a malformed `window` id.
   * @throws {E_NOT_FOUND} The `window` is gone: `reason` `'staleTarget'`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this, or Windows was given a `window` or `pid`: it has no background input.
   * @throws {E_PERMISSION_DENIED} macOS has not granted posting input events, which input outside this app's own windows needs.
   * @throws {E_IO} The OS refused the input event.
   */
  click(options: DesktopPointerClickOptions): Promise<DesktopAck>;
  /**
   * Drag from one point to another.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} `from` or `to` is not `[x, y]`, or an unknown `button`, or a malformed `window` id.
   * @throws {E_NOT_FOUND} The `window` is gone: `reason` `'staleTarget'`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this, or Windows was given a `window` or `pid`: it has no background input.
   * @throws {E_PERMISSION_DENIED} macOS has not granted posting input events, which a drag always needs: drag-and-drop follows the hardware pointer.
   * @throws {E_IO} The OS refused the input event.
   */
  drag(options: DesktopPointerDragOptions): Promise<DesktopAck>;
  /**
   * Scroll the wheel at a point.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} `at` is not `[x, y]`, or a malformed `window` id.
   * @throws {E_NOT_FOUND} The `window` is gone: `reason` `'staleTarget'`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this, or Windows was given a `window` or `pid`: it has no background input.
   * @throws {E_PERMISSION_DENIED} macOS has not granted posting input events, which input outside this app's own windows needs.
   * @throws {E_IO} The OS refused the input event.
   */
  scroll(options: DesktopPointerScrollOptions): Promise<DesktopAck>;
}

/** Options of `key.type`. */
export interface DesktopKeyTypeOptions extends DesktopInputTarget {
  /** Text to type. */
  text: string;
}

/** Options of `key.press`. */
export interface DesktopKeyPressOptions extends DesktopInputTarget {
  /** Case-insensitive named key (`Enter`, `ArrowDown`, `Down`, etc.) or one
   * printable character. */
  key: string;
  /** Modifiers held during the key. */
  modifiers?: readonly KeyModifier[];
}

/** Options of `key.down` and `key.up`. */
export interface DesktopKeyNameOptions extends DesktopInputTarget {
  /** Case-insensitive named key (`Enter`, `ArrowDown`, `Down`, etc.) or one
   * printable character. */
  key: string;
}

/** Synthetic physical keyboard input. */
export interface DesktopKey {
  /**
   * Type literal text into the focused control.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} A malformed `window` id.
   * @throws {E_NOT_FOUND} The `window` is gone: `reason` `'staleTarget'`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this, or Windows was given a `window` or `pid`: it has no background input.
   * @throws {E_PERMISSION_DENIED} macOS has not granted posting input events, which input outside this app's own windows needs.
   * @throws {E_IO} The OS refused the input event.
   */
  type(options: DesktopKeyTypeOptions): Promise<DesktopAck>;
  /**
   * A bare key name is `{ key }`.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} An unknown key or modifier, or a malformed `window` id.
   * @throws {E_NOT_FOUND} The `window` is gone: `reason` `'staleTarget'`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this, or Windows was given a `window` or `pid`: it has no background input.
   * @throws {E_PERMISSION_DENIED} macOS has not granted posting input events, which input outside this app's own windows needs.
   * @throws {E_IO} The OS refused the input event.
   */
  press(options: DesktopKeyPressOptions | string): Promise<DesktopAck>;
  /**
   * Press a key and keep it down.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} An unknown key, or a malformed `window` id.
   * @throws {E_NOT_FOUND} The `window` is gone: `reason` `'staleTarget'`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this, or Windows was given a `window` or `pid`: it has no background input.
   * @throws {E_PERMISSION_DENIED} macOS has not granted posting input events, which input outside this app's own windows needs.
   * @throws {E_IO} The OS refused the input event.
   */
  down(options: DesktopKeyNameOptions): Promise<DesktopAck>;
  /**
   * Release a key.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} An unknown key, or a malformed `window` id.
   * @throws {E_NOT_FOUND} The `window` is gone: `reason` `'staleTarget'`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this, or Windows was given a `window` or `pid`: it has no background input.
   * @throws {E_PERMISSION_DENIED} macOS has not granted posting input events, which input outside this app's own windows needs.
   * @throws {E_IO} The OS refused the input event.
   */
  up(options: DesktopKeyNameOptions): Promise<DesktopAck>;
}

/** Options of `window.moveTo`. */
export type DesktopWindowMoveOptions = DesktopWindowSel & {
  /** Target position as `[x, y]` in desktop coordinates. */
  to: Point;
};

/** Options of `window.resize`. */
export type DesktopWindowResizeOptions = DesktopWindowSel & {
  /** New width in desktop coordinates. */
  width: number;
  /** New height in desktop coordinates. */
  height: number;
};

/** Options of `window.moveToDisplay`. */
export type DesktopWindowMoveDisplayOptions = DesktopWindowSel & {
  /** Display id from `displays()`. */
  display: string;
};

/** Options of `window.setAlwaysOnTop`. */
export type DesktopWindowAlwaysOnTopOptions = DesktopWindowSel & {
  /** Keep it on top, or stop. */
  on: boolean;
};

/** Window management; every verb resolves to the resulting window state. */
export interface DesktopWindowDriver {
  /**
   * Read a window's state.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} Neither or both of `window` and `match`, or a malformed id; `match` resolved to more than one: `reason` `'ambiguousTarget'`.
   * @throws {E_NOT_FOUND} No window matched; a window id that expired: `reason` `'staleTarget'`.
   * @throws {E_INVALID_STATE} macOS could not list its windows: `reason` `'desktopUnavailable'`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this.
   */
  status(options: DesktopWindowSel): Promise<DesktopWindowInfo>;
  /**
   * Give a window focus.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} Neither or both of `window` and `match`, or a malformed id; `match` resolved to more than one: `reason` `'ambiguousTarget'`.
   * @throws {E_NOT_FOUND} No window matched; a window id that expired: `reason` `'staleTarget'`.
   * @throws {E_INVALID_STATE} macOS could not list its windows: `reason` `'desktopUnavailable'`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this.
   * @throws {E_PERMISSION_DENIED} macOS has not granted Accessibility, which another app's window and a web view's content need; this app's own windows need none.
   * @throws {E_IO} The OS refused to bring the window forward.
   */
  focus(options: DesktopWindowSel): Promise<DesktopWindowInfo>;
  /**
   * Bring a window's app forward and focus the window.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} Neither or both of `window` and `match`, or a malformed id; `match` resolved to more than one: `reason` `'ambiguousTarget'`.
   * @throws {E_NOT_FOUND} No window matched; a window id that expired: `reason` `'staleTarget'`.
   * @throws {E_INVALID_STATE} macOS could not list its windows: `reason` `'desktopUnavailable'`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this.
   * @throws {E_PERMISSION_DENIED} macOS has not granted Accessibility, which another app's window and a web view's content need; this app's own windows need none.
   * @throws {E_IO} The OS refused to bring the window forward.
   */
  activate(options: DesktopWindowSel): Promise<DesktopWindowInfo>;
  /**
   * Raise a window above the others.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} Neither or both of `window` and `match`, or a malformed id; `match` resolved to more than one: `reason` `'ambiguousTarget'`.
   * @throws {E_NOT_FOUND} No window matched; a window id that expired: `reason` `'staleTarget'`.
   * @throws {E_INVALID_STATE} macOS could not list its windows: `reason` `'desktopUnavailable'`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this.
   * @throws {E_PERMISSION_DENIED} macOS has not granted Accessibility, which another app's window and a web view's content need; this app's own windows need none.
   * @throws {E_IO} The accessibility call failed.
   */
  raise(options: DesktopWindowSel): Promise<DesktopWindowInfo>;
  /**
   * Minimize a window.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} Neither or both of `window` and `match`, or a malformed id; `match` resolved to more than one: `reason` `'ambiguousTarget'`.
   * @throws {E_NOT_FOUND} No window matched; a window id that expired: `reason` `'staleTarget'`.
   * @throws {E_INVALID_STATE} macOS could not list its windows: `reason` `'desktopUnavailable'`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this, or the window cannot be minimized.
   * @throws {E_PERMISSION_DENIED} macOS has not granted Accessibility, which another app's window and a web view's content need; this app's own windows need none.
   * @throws {E_IO} The accessibility call failed.
   */
  minimize(options: DesktopWindowSel): Promise<DesktopWindowInfo>;
  /**
   * Maximize a window.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} Neither or both of `window` and `match`, or a malformed id; `match` resolved to more than one: `reason` `'ambiguousTarget'`.
   * @throws {E_NOT_FOUND} No window matched; a window id that expired: `reason` `'staleTarget'`.
   * @throws {E_INVALID_STATE} macOS could not list its windows: `reason` `'desktopUnavailable'`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this, or the window cannot be resized.
   * @throws {E_PERMISSION_DENIED} macOS has not granted Accessibility, which another app's window and a web view's content need; this app's own windows need none.
   * @throws {E_IO} The accessibility call failed.
   */
  maximize(options: DesktopWindowSel): Promise<DesktopWindowInfo>;
  /**
   * Restore a minimized or maximized window.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} Neither or both of `window` and `match`, or a malformed id; `match` resolved to more than one: `reason` `'ambiguousTarget'`.
   * @throws {E_NOT_FOUND} No window matched; a window id that expired: `reason` `'staleTarget'`.
   * @throws {E_INVALID_STATE} macOS could not list its windows: `reason` `'desktopUnavailable'`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this, or the window cannot be minimized.
   * @throws {E_PERMISSION_DENIED} macOS has not granted Accessibility, which another app's window and a web view's content need; this app's own windows need none.
   * @throws {E_IO} The accessibility call failed.
   */
  restore(options: DesktopWindowSel): Promise<DesktopWindowInfo>;
  /**
   * Close a window. Destructive.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} Neither or both of `window` and `match`, or a malformed id; `match` resolved to more than one: `reason` `'ambiguousTarget'`.
   * @throws {E_NOT_FOUND} No window matched; a window id that expired: `reason` `'staleTarget'`.
   * @throws {E_INVALID_STATE} macOS could not list its windows: `reason` `'desktopUnavailable'`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this, or the window has no close button.
   * @throws {E_PERMISSION_DENIED} macOS has not granted Accessibility, which another app's window and a web view's content need; this app's own windows need none.
   * @throws {E_IO} The OS refused to close it.
   */
  close(options: DesktopWindowSel): Promise<DesktopWindowInfo>;
  /**
   * Move a window.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} Neither or both of `window` and `match`, or a malformed id, or `to` is not `[x, y]`; `match` resolved to more than one: `reason` `'ambiguousTarget'`.
   * @throws {E_NOT_FOUND} No window matched; a window id that expired: `reason` `'staleTarget'`.
   * @throws {E_INVALID_STATE} macOS could not list its windows: `reason` `'desktopUnavailable'`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this, or the window cannot be moved.
   * @throws {E_PERMISSION_DENIED} macOS has not granted Accessibility, which another app's window and a web view's content need; this app's own windows need none.
   * @throws {E_IO} The accessibility call failed.
   */
  moveTo(options: DesktopWindowMoveOptions): Promise<DesktopWindowInfo>;
  /**
   * Move a window to another display.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} Neither or both of `window` and `match`, or a malformed id; `match` resolved to more than one: `reason` `'ambiguousTarget'`.
   * @throws {E_NOT_FOUND} No window or display matched; a window id that expired: `reason` `'staleTarget'`.
   * @throws {E_INVALID_STATE} macOS could not list its windows: `reason` `'desktopUnavailable'`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this, or the window cannot be moved.
   * @throws {E_PERMISSION_DENIED} macOS has not granted Accessibility, which another app's window and a web view's content need; this app's own windows need none.
   * @throws {E_IO} The accessibility call failed.
   */
  moveToDisplay(options: DesktopWindowMoveDisplayOptions): Promise<DesktopWindowInfo>;
  /**
   * Resize a window.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} Neither or both of `window` and `match`, or a malformed id, or a width or height that is not positive; `match` resolved to more than one: `reason` `'ambiguousTarget'`.
   * @throws {E_NOT_FOUND} No window matched; a window id that expired: `reason` `'staleTarget'`.
   * @throws {E_INVALID_STATE} macOS could not list its windows: `reason` `'desktopUnavailable'`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this, or the window cannot be resized.
   * @throws {E_PERMISSION_DENIED} macOS has not granted Accessibility, which another app's window and a web view's content need; this app's own windows need none.
   * @throws {E_IO} The accessibility call failed.
   */
  resize(options: DesktopWindowResizeOptions): Promise<DesktopWindowInfo>;
  /**
   * Keep a window above others, or stop.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} Neither or both of `window` and `match`, or a malformed id; `match` resolved to more than one: `reason` `'ambiguousTarget'`.
   * @throws {E_NOT_FOUND} No window matched; a window id that expired: `reason` `'staleTarget'`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this; macOS cannot.
   */
  setAlwaysOnTop(options: DesktopWindowAlwaysOnTopOptions): Promise<DesktopWindowInfo>;
}

/** Options of `clipboard.set`. */
export interface DesktopClipboardSetOptions {
  /** Text to put on the clipboard. */
  text: string;
}

/** System clipboard access (Unicode text). */
export interface DesktopClipboard {
  /**
   * Read the clipboard.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this.
   * @throws {E_IO} The clipboard stayed busy.
   */
  get(): Promise<DesktopClipboardContent>;
  /**
   * Put text on the clipboard.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this.
   * @throws {E_IO} The clipboard refused the write.
   */
  set(options: DesktopClipboardSetOptions): Promise<DesktopAck>;
  /**
   * Empty the clipboard.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this.
   * @throws {E_IO} The clipboard stayed busy.
   */
  clear(): Promise<DesktopAck>;
  /**
   * Paste into the focused control (Ctrl/Cmd+V).
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this.
   * @throws {E_PERMISSION_DENIED} macOS has not granted posting input events, which input outside this app's own windows needs.
   * @throws {E_IO} The OS refused the input event.
   */
  paste(): Promise<DesktopAck>;
}

/** Options of `ax.tree`. */
export interface DesktopAxTreeOptions {
  /** Window id from `windows()`. */
  window: string;
  /** Limit tree depth. */
  depth?: number;
  /** Cap the number of nodes. */
  maxNodes?: number;
}

/** Node match query: `text | name: | role: | value: | id:`. */
export interface DesktopAxSel {
  /** Window id from `windows()`. */
  window: string;
  /** Node match query. */
  match: string;
}

/** Options of `ax.query`. */
export interface DesktopAxQueryOptions extends DesktopAxSel {
  /** Return every match instead of exactly one. */
  all?: boolean;
  /** Target the nth match. */
  index?: number;
}

/** Options of `ax.setValue`. */
export interface DesktopAxSetValueOptions extends DesktopAxSel {
  /** The value to set. */
  value: string;
}

/** Native accessibility tree inspection and atomic actions — never falls back
 *  to physical input silently. */
export interface DesktopAx {
  /**
   * A window's accessibility tree.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} A malformed `window` id.
   * @throws {E_NOT_FOUND} No accessibility window for `window`; one that closed: `reason` `'staleTarget'`.
   * @throws {E_INVALID_STATE} Windows could not start UI Automation: `reason` `'desktopUnavailable'`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this.
   * @throws {E_PERMISSION_DENIED} macOS has not granted Accessibility, which another app's window and a web view's content need; this app's own windows need none.
   * @throws {E_IO} The accessibility call failed.
   */
  tree(options: DesktopAxTreeOptions): Promise<DesktopAxNode>;
  /**
   * Nodes the query matches.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} A malformed `window` id; `match` resolved to more than one: `reason` `'ambiguousTarget'` without `all` or `index`.
   * @throws {E_NOT_FOUND} No accessibility window for `window`, no node matched, or `index` is past the last; a window that closed: `reason` `'staleTarget'`.
   * @throws {E_INVALID_STATE} Windows could not start UI Automation: `reason` `'desktopUnavailable'`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this.
   * @throws {E_PERMISSION_DENIED} macOS has not granted Accessibility, which another app's window and a web view's content need; this app's own windows need none.
   * @throws {E_IO} The accessibility call failed.
   */
  query(options: DesktopAxQueryOptions): Promise<readonly DesktopAxNode[]>;
  /**
   * Atomically match exactly one node and invoke it.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} A malformed `window` id; `match` resolved to more than one: `reason` `'ambiguousTarget'`.
   * @throws {E_NOT_FOUND} No accessibility window for `window`, or no node matched; a window that closed: `reason` `'staleTarget'`.
   * @throws {E_INVALID_STATE} Windows could not start UI Automation: `reason` `'desktopUnavailable'`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this, or the node does not take this action.
   * @throws {E_PERMISSION_DENIED} macOS has not granted Accessibility, which another app's window and a web view's content need; this app's own windows need none.
   * @throws {E_IO} The accessibility call failed.
   */
  invoke(options: DesktopAxSel): Promise<DesktopAck>;
  /**
   * Focus the one matching node.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} A malformed `window` id; `match` resolved to more than one: `reason` `'ambiguousTarget'`.
   * @throws {E_NOT_FOUND} No accessibility window for `window`, or no node matched; a window that closed: `reason` `'staleTarget'`.
   * @throws {E_INVALID_STATE} Windows could not start UI Automation: `reason` `'desktopUnavailable'`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this, or the node does not take this action.
   * @throws {E_PERMISSION_DENIED} macOS has not granted Accessibility, which another app's window and a web view's content need; this app's own windows need none.
   * @throws {E_IO} The accessibility call failed.
   */
  focus(options: DesktopAxSel): Promise<DesktopAck>;
  /**
   * Set the one matching node's value.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} A malformed `window` id; `match` resolved to more than one: `reason` `'ambiguousTarget'`.
   * @throws {E_NOT_FOUND} No accessibility window for `window`, or no node matched; a window that closed: `reason` `'staleTarget'`.
   * @throws {E_INVALID_STATE} Windows could not start UI Automation: `reason` `'desktopUnavailable'`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this, or the node does not take this action.
   * @throws {E_PERMISSION_DENIED} macOS has not granted Accessibility, which another app's window and a web view's content need; this app's own windows need none.
   * @throws {E_IO} The accessibility call failed.
   */
  setValue(options: DesktopAxSetValueOptions): Promise<DesktopAck>;
  /**
   * Select the one matching node.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} A malformed `window` id; `match` resolved to more than one: `reason` `'ambiguousTarget'`.
   * @throws {E_NOT_FOUND} No accessibility window for `window`, or no node matched; a window that closed: `reason` `'staleTarget'`.
   * @throws {E_INVALID_STATE} Windows could not start UI Automation: `reason` `'desktopUnavailable'`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this, or the node does not take this action.
   * @throws {E_PERMISSION_DENIED} macOS has not granted Accessibility, which another app's window and a web view's content need; this app's own windows need none.
   * @throws {E_IO} The accessibility call failed.
   */
  select(options: DesktopAxSel): Promise<DesktopAck>;
  /**
   * Expand the one matching node.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} A malformed `window` id; `match` resolved to more than one: `reason` `'ambiguousTarget'`.
   * @throws {E_NOT_FOUND} No accessibility window for `window`, or no node matched; a window that closed: `reason` `'staleTarget'`.
   * @throws {E_INVALID_STATE} Windows could not start UI Automation: `reason` `'desktopUnavailable'`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this, or the node does not take this action.
   * @throws {E_PERMISSION_DENIED} macOS has not granted Accessibility, which another app's window and a web view's content need; this app's own windows need none.
   * @throws {E_IO} The accessibility call failed.
   */
  expand(options: DesktopAxSel): Promise<DesktopAck>;
  /**
   * Collapse the one matching node.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} A malformed `window` id; `match` resolved to more than one: `reason` `'ambiguousTarget'`.
   * @throws {E_NOT_FOUND} No accessibility window for `window`, or no node matched; a window that closed: `reason` `'staleTarget'`.
   * @throws {E_INVALID_STATE} Windows could not start UI Automation: `reason` `'desktopUnavailable'`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this, or the node does not take this action.
   * @throws {E_PERMISSION_DENIED} macOS has not granted Accessibility, which another app's window and a web view's content need; this app's own windows need none.
   * @throws {E_IO} The accessibility call failed.
   */
  collapse(options: DesktopAxSel): Promise<DesktopAck>;
  /**
   * Scroll the one matching node into view.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} A malformed `window` id; `match` resolved to more than one: `reason` `'ambiguousTarget'`.
   * @throws {E_NOT_FOUND} No accessibility window for `window`, or no node matched; a window that closed: `reason` `'staleTarget'`.
   * @throws {E_INVALID_STATE} Windows could not start UI Automation: `reason` `'desktopUnavailable'`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this, or the node does not take this action.
   * @throws {E_PERMISSION_DENIED} macOS has not granted Accessibility, which another app's window and a web view's content need; this app's own windows need none.
   * @throws {E_IO} The accessibility call failed.
   */
  scrollIntoView(options: DesktopAxSel): Promise<DesktopAck>;
  /**
   * The accessible element at a screen point.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} `at` is not `[x, y]`, or a malformed `window` id.
   * @throws {E_NOT_FOUND} No node at the point, or the point is outside `window`; a window that closed: `reason` `'staleTarget'`.
   * @throws {E_INVALID_STATE} Windows could not start UI Automation: `reason` `'desktopUnavailable'`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this.
   * @throws {E_PERMISSION_DENIED} macOS has not granted Accessibility, which another app's window and a web view's content need; this app's own windows need none.
   * @throws {E_IO} The accessibility call failed.
   */
  hitTest(options: DesktopAtOptions & {
    /** Only within this window. */
    window?: string;
  }): Promise<DesktopAxNode>;
}

/** Options of `wait.window`. */
export interface DesktopWaitWindowOptions {
  /** Window match query. */
  match: string;
  /**
   * The state to wait for.
   * @default 'visible'
   */
  state?: 'visible' | 'hidden';
  /**
   * Milliseconds to wait.
   * @default 5000
   */
  timeoutMs?: number;
}

/** Options of `wait.ax`. */
export interface DesktopWaitAxOptions extends DesktopAxSel {
  /**
   * The state to wait for; `gone` is also met when the window closes.
   * @default 'exists'
   */
  state?: 'exists' | 'gone' | 'enabled' | 'focused';
  /** Milliseconds to wait. */
  timeoutMs?: number;
}

/** Options of `wait.pixel`. */
export interface DesktopWaitPixelOptions extends DesktopAtOptions {
  /** Expected color as `#rrggbb`. */
  color: string;
  /**
   * Per-channel tolerance.
   * @default 0
   */
  tolerance?: number;
  /** Milliseconds to wait. */
  timeoutMs?: number;
}

/** Wait for a condition; rejects with `E_TIMEOUT` when it never holds. */
export interface DesktopWait {
  /**
   * Wait for a window to show or hide.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} An unknown `state`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this.
   * @throws {E_INVALID_STATE} macOS could not list its windows: `reason` `'desktopUnavailable'`.
   * @throws {E_TIMEOUT} The condition did not hold within `timeoutMs`: `reason` `'automationWaitTimedOut'`.
   */
  window(options: DesktopWaitWindowOptions): Promise<DesktopWindowInfo>;
  /**
   * Wait for an accessibility node state.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} An unknown `state`, or a malformed `window` id.
   * @throws {E_NOT_FOUND} No accessibility window for `window`; one that closed: `reason` `'staleTarget'`.
   * @throws {E_INVALID_STATE} Windows could not start UI Automation: `reason` `'desktopUnavailable'`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this.
   * @throws {E_PERMISSION_DENIED} macOS has not granted Accessibility, which another app's window and a web view's content need; this app's own windows need none.
   * @throws {E_IO} The accessibility call failed.
   * @throws {E_TIMEOUT} The condition did not hold within `timeoutMs`: `reason` `'automationWaitTimedOut'`.
   */
  ax(options: DesktopWaitAxOptions): Promise<DesktopAck>;
  /**
   * Wait for a pixel to take a colour.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} `at` is not `[x, y]`, or `color` is not `rrggbb`.
   * @throws {E_NOT_FOUND} The point is off every display.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this.
   * @throws {E_PERMISSION_DENIED} macOS has not granted Screen Recording.
   * @throws {E_IO} The screen could not be read.
   * @throws {E_TIMEOUT} The condition did not hold within `timeoutMs`: `reason` `'automationWaitTimedOut'`.
   */
  pixel(options: DesktopWaitPixelOptions): Promise<DesktopPixel>;
}

/** Options of `app.launch`. */
export interface DesktopAppLaunchOptions {
  /** Path or PATH-resolved command. */
  app: string;
  /** Arguments. */
  args?: readonly string[];
  /** Wait for a window matching this query before resolving. */
  waitWindow?: string;
  /** Milliseconds to wait for `waitWindow`. */
  timeoutMs?: number;
}

/** Quit target — exactly one of `match` / `pid` / `window`. */
export type DesktopAppQuitOptions = (
  | {
    /** Window match query. */
    match: string;
    pid?: never;
    window?: never;
  }
  | {
    match?: never;
    /** Process id. */
    pid: number;
    window?: never;
  }
  | {
    match?: never;
    pid?: never;
    /** Window id. */
    window: string;
  }
) & {
  /** Terminate instead of a graceful close. */
  force?: boolean;
}

/** App lifecycle. */
export interface DesktopApp {
  /**
   * Start an app.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this.
   * @throws {E_IO} The app did not start.
   * @throws {E_INVALID_STATE} macOS could not list its windows: `reason` `'desktopUnavailable'`.
   * @throws {E_TIMEOUT} `waitWindow` did not appear within `timeoutMs`: `reason` `'automationWaitTimedOut'`.
   */
  launch(options: DesktopAppLaunchOptions): Promise<DesktopLaunchResult>;
  /**
   * Quit an app. Destructive.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} Not exactly one of `match`, `pid` and `window`, or a malformed id; `match` resolved to more than one: `reason` `'ambiguousTarget'`.
   * @throws {E_NOT_FOUND} No app, process or window matched; a window id that expired: `reason` `'staleTarget'`.
   * @throws {E_INVALID_STATE} macOS could not list its windows: `reason` `'desktopUnavailable'`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this.
   * @throws {E_PERMISSION_DENIED} The OS will not let this process end or close it (an elevated process on Windows).
   * @throws {E_IO} The OS refused to end it.
   */
  quit(options: DesktopAppQuitOptions): Promise<DesktopAck>;
}

/** Options of `process.list`. */
export interface DesktopProcessListOptions {
  /** Case-insensitive name substring filter. */
  filter?: string;
}

/** Options of `process.kill`. */
export interface DesktopProcessKillOptions {
  /** Process id. */
  pid: number;
  /** Kill at once instead of asking it to end. */
  force?: boolean;
}

/** Process inspection/control. */
export interface DesktopProcess {
  /**
   * Running processes.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this.
   * @throws {E_IO} The OS could not list processes.
   */
  list(options?: DesktopProcessListOptions): Promise<readonly DesktopProcessInfo[]>;
  /**
   * Terminate a process. Destructive.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this.
   * @throws {E_NOT_FOUND} No such process.
   * @throws {E_PERMISSION_DENIED} The OS will not let this process end it (an elevated process on Windows).
   * @throws {E_IO} The OS refused to end it.
   */
  kill(options: DesktopProcessKillOptions): Promise<DesktopAck>;
}

/**
 * Session-less local-OS desktop automation — the in-process mapping of
 * `lxdev desktop` over the same backend and DTOs; its failures take framework
 * codes. Windows and macOS; other platforms reject with `E_NOT_SUPPORTED`.
 *
 * Coordinates are backend-native global desktop coordinates: physical pixels
 * on Windows, display points (top-left origin) on macOS.
 */
export interface DesktopDriver {
  /**
   * Backend, capability, and permission report.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   */
  doctor(): Promise<DesktopDoctor>;
  /**
   * OS-permission grants; `{ request: true }` triggers the OS prompts.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   */
  permissions(options?: {
    /** Ask the OS to prompt for what is missing. */
    request?: boolean;
  }): Promise<DesktopPermissions>;
  /**
   * Every display.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this.
   * @throws {E_INVALID_STATE} macOS could not list its displays: `reason` `'desktopUnavailable'`.
   */
  displays(): Promise<readonly DesktopDisplay[]>;
  /**
   * Top-level windows, front to back.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this.
   * @throws {E_INVALID_ARG} `match` is malformed (`pid:` without a number).
   * @throws {E_INVALID_STATE} macOS could not list its windows: `reason` `'desktopUnavailable'`.
   */
  windows(options?: DesktopWindowsOptions): Promise<readonly DesktopWindowInfo[]>;
  /**
   * Capture the whole screen, a display, a window, or a region.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} More than one of `display`, `window` and `region`, a `region` that is not a positive `[x, y, w, h]`, or a malformed `window` id.
   * @throws {E_NOT_FOUND} No such display, or the window went away; a window id that expired: `reason` `'staleTarget'`.
   * @throws {E_INVALID_STATE} macOS has no display to capture: `reason` `'desktopUnavailable'`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this.
   * @throws {E_PERMISSION_DENIED} macOS has not granted Screen Recording.
   * @throws {E_IO} The capture failed.
   */
  screenshot(options?: DesktopScreenshotOptions): Promise<DesktopCapture>;
  /**
   * Read one pixel's color.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} `at` is not `[x, y]`.
   * @throws {E_NOT_FOUND} The point is off every display.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this.
   * @throws {E_PERMISSION_DENIED} macOS has not granted Screen Recording.
   * @throws {E_IO} The screen could not be read.
   */
  pixel(options: DesktopAtOptions): Promise<DesktopPixel>;
  /**
   * One-shot window info + screenshot + ax tree.
   * @throws {E_AUTOMATION_PRIVILEGE} The caller lacks the `host` privilege.
   * @throws {E_INVALID_ARG} A malformed `window` id.
   * @throws {E_NOT_FOUND} No such window; one that closed: `reason` `'staleTarget'`.
   * @throws {E_NOT_SUPPORTED} The platform or its backend cannot do this.
   */
  snapshot(options: DesktopSnapshotOptions): Promise<DesktopSnapshot>;
  /** Window management. */
  readonly window: DesktopWindowDriver;
  /** Mouse input. */
  readonly pointer: DesktopPointer;
  /** Keyboard input. */
  readonly key: DesktopKey;
  /** The clipboard. */
  readonly clipboard: DesktopClipboard;
  /** The accessibility tree. */
  readonly ax: DesktopAx;
  /** Waits. */
  readonly wait: DesktopWait;
  /** App lifecycle. */
  readonly app: DesktopApp;
  /** Processes. */
  readonly process: DesktopProcess;
}
