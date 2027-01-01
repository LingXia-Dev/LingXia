/// <reference types="@lingxia/logic/globals" preserve="true" />
import type { Lx } from "@lingxia/logic";
import type { JsonData, PageApi, PageDefinition, PluginFlowResult } from "@lingxia/logic/page";
export type { PageDefinition } from "@lingxia/logic/page";
import type {
  ActionSheetAnswer,
  ActionSheetRecord,
  Automation,
  AutomationErrorCode,
  BrowserDriver,
  BrowserFailureKind,
  ClockAdvance,
  ClockInstallOptions,
  ClockRunAllOptions,
  ClockState,
  ClockTime,
  ChromeElement,
  DesktopDriver,
  GestureDirection,
  GestureInput,
  HostRunAutomation,
  PageBackdropCache,
  PageCompositeStats,
  PageStageMedians,
  PageTransition,
  PageWebGpu,
  LxAppDriver,
  ModalAnswer,
  ModalRecord,
  NetworkRouteHandler,
  NetworkRoutePattern,
  NativePluginOpenOptions,
  PageFramePacing,
  PageInfo,
  PageKey,
  PagePointer,
  PageScrollOptions,
  RefreshIndicator,
  RefreshPhase,
  PageRef,
  ProfileRestoreResult,
  ScenarioCallFilter,
  ScenarioInput,
  ScenarioRuleInfo,
  Screenshot,
  SensorDriver,
  TerminalDriver,
  ToastRecord,
  NavDriverTarget,
  NetworkIdle,
  PendingRequest,
} from "@lingxia/logic/automation";
export type { NetworkIdle, PendingRequest };

/**
 * Every `code` a test can meet on a rejection or a failed test: the
 * automation driver codes, a broken OpenAPI contract, a fixture call that
 * ran out of time, and a runtime skip. A driver timeout reaches a test as
 * the fixture's `E_TIMEOUT`, with the driver's error in `error.cause`.
 */
export type TestErrorCode =
  | Exclude<AutomationErrorCode | BrowserFailureKind, "timeout">
  | "E_OPENAPI_CONTRACT"
  | "E_PAGE_HEALTH"
  | "E_UNEXPECTED_ERROR"
  | "E_SYSTEM_DIALOG"
  | "E_TIMEOUT"
  | "E_SKIPPED";

/**
 * The app's own error codes, empty until the app declares them by merging:
 *
 * ```ts
 * declare module '@lingxia/test' {
 *   interface AppErrorCodes { OVER_QUOTA: true }
 * }
 * ```
 *
 * A declared code is then accepted wherever an expected `code` is.
 */
// eslint-disable-next-line @typescript-eslint/no-empty-interface
export interface AppErrorCodes {}

/** A `code` a test may expect: LingXia's `TestErrorCode`s and the app's declared ones. */
export type ExpectedErrorCode = TestErrorCode | Extract<keyof AppErrorCodes, string>;

export interface TestOptions {
  /**
   * This test's own unique, stable id. ASCII titles slug by default; non-ASCII
   * titles need this or become `<path below tests/>-n`. Requirement / acceptance ids go in
   * `covers`, never here.
   */
  id?: string;
  /**
   * Requirement ids this test proves, e.g. `AC-OPEN-01` or `lx.storage`;
   * a file's `test.configure({ covers })` adds to them. Not selection `tags`.
   */
  covers?: readonly string[];
  /**
   * Selection tags (`routed`, `live`, `smoke`, …), merged after the
   * file's `test.configure({ tags })`. `lxdev test --tag` selects by them and
   * the report summarizes each. Letters, digits and `_ . : / -`.
   */
  tags?: readonly string[];
  /** Test budget in ms (default 30_000). */
  timeout?: number;
  /**
   * Relaunch the app on this page before the body (and its `beforeEach`
   * hooks): a fresh instance, every other page unloaded.
   */
  start?: TestStart;
  /**
   * Snapshot the app's isolated data before this test and roll it back after,
   * so the next test never sees this one's writes. Relaunches the app on
   * `start`, or on its home page. Needs an
   * isolated run (`lxdev test --profile`); if the rollback fails, the rest of
   * the run is not run. `{ keep: ['auth.*'] }` rolls back everything except
   * the `lx.storage` keys those globs match, which keep their state at
   * the end of the test (see `ProfileRestoreOptions`).
   */
  restoreProfile?: boolean | RestoreProfileOptions;
  /** Independent cleanup budget; a pending cleanup stops subsequent tests. */
  timeoutCleanup?: number;
  /** Pin `t.app` to this lxapp id instead of the current one. */
  app?: string;
  /** Skip auto-attached failure forensics (only when capture itself would wedge). */
  forensics?: boolean;
  /** Why a skip/fixme test is registered. Shown in the HTML/JSON report; `t.skip(reason)` overrides it. */
  reason?: string;
  /**
   * Skip with this reason. For a condition known when the file loads
   * (`skip: platform === 'ios' ? 'desktop only' : undefined`); `t.skip()`
   * for one found while the test runs.
   */
  skip?: string;
  /**
   * What the test needs from the run. Unmet, it is reported `skipped` with a
   * reason naming what to pass, and its body never runs. Merged with the
   * file's `test.configure({ requires })`.
   */
  requires?: TestRequirements;
  /**
   * The page failure this test causes on purpose. Any page failure the host
   * records during a test fails it; with this set, every one must match and
   * at least one must occur. A RegExp tests `"<kind> <code> <message>"`, a string
   * is the code, `{ code, page }` also pins the page path.
   */
  expectPageFailure?: PageFailureMatch;
  /** Turn off a page health check: `frameGap` (a visible page stopped presenting) or `blank` (a one-colour page). */
  pageHealth?: PageHealthOptions;
  /**
   * The error log records this test causes on purpose. Any error the host
   * logs during a test (native, Logic or page console) fails it; with this
   * set, each record must match an entry and each entry must match a record.
   * A RegExp tests the record's text, a string must occur in it. A page's
   * recovery panel is graded by `expectPageFailure`, not here.
   */
  expectErrors?: readonly ErrorLogMatch[];
  /**
   * Pages (by name) whose Logic never sends their first state during this
   * test, so they show the slow-load panel. Declare the failure with
   * `expectPageFailure`.
   */
  holdFirstState?: string | readonly string[];
}

/** One `expectErrors` entry. */
export type ErrorLogMatch = RegExp | string;

/** `expectPageFailure`: which page failures the test causes. */
export type PageFailureMatch = RegExp | string | { code?: RegExp | string; page?: RegExp | string };

/** `pageHealth`: the checks a test turns off. */
export interface PageHealthOptions {
  frameGap?: false;
  blank?: false;
}

/** `start`: the page a test begins on. */
export interface TestStart {
  /** Configured page name (from lxapp.json). */
  page: string;
  /** Params forwarded to the page. */
  params?: Record<string, unknown>;
}

/** `requires`: run inputs a test cannot mean anything without. */
export interface TestRequirements {
  /** `--arg` / `--secret-arg` keys that must be given. */
  args?: readonly string[];
  /** The run must check an OpenAPI contract (`lxdev test --openapi`). */
  openapi?: boolean;
  /** Gesture devices of which the host must imitate at least one; skipped (with the reason) where it has none. */
  input?: readonly GestureInput[];
  /** Host chrome is readable (`t.app.chrome`, `t.app.tabBar`). */
  chrome?: boolean;
  /** The pull-to-refresh indicator is readable (`view.refreshIndicator()`). */
  refreshIndicator?: boolean;
  /** Injected input reaches the host's own views around the page: chrome taps, a pull to refresh. */
  hostInput?: boolean;
  /** The page's primary pointer, as its `pointer` environment reads: `coarse` gets touch sheets, `fine` popovers. */
  pointer?: "fine" | "coarse";
  /**
   * Shown system dialog answers: the run prepares the dev session's dialog operator before the
   * test, off its deadline. Skipped where the platform has no operator.
   */
  systemDialogs?: boolean;
}

/** `restoreProfile: { keep }`. */
export interface RestoreProfileOptions {
  /** `lx.storage` key globs that survive the rollback (`*`, `?`). */
  keep: string[];
}

/**
 * `test.configure()` options: defaults for every test in the calling file.
 * Every `TestOptions` key but `id`; a test's own option overrides the file's,
 * except `tags`, `covers` and `requires`, which add to it.
 */
export type FileOptions = Omit<TestOptions, "id">;

/** `test.fail` options. */
export interface FailOptions extends TestOptions {
  /**
   * The failure this test is known to produce. When set, only a body failure
   * matching it grades `xfail`; any other failure grades `failed`. Omit it to
   * accept any body failure.
   */
  expected?: RejectExpected;
}

export type TestBody = (t: Fixture) => void | Promise<void>;

/** Retrying assertion and wait options. */
export interface ExpectOptions {
  /** Default 5000 ms, clamped to the test's remaining budget. */
  timeout?: number;
  /** Poll interval in ms (default 50). */
  interval?: number;
  /** Business intent shown beside this assertion in the report. */
  message?: string;
}

/** `type` / `press` options. */
export interface InputOptions {
  /** Default 5000 ms, clamped to the test's remaining budget. */
  timeout?: number;
}

/** `click` / `fill` options. */
export interface ActionOptions extends InputOptions {
  /**
   * Skip the in-viewport, stability and hit-test waits; it must still be
   * attached (one match) and enabled. Where the host injects input a forced
   * click still presses at the element's position, so whatever is on top
   * takes it; `performAction('click')` acts on the element without a press.
   * Prefer the default wherever it works.
   */
  force?: boolean;
}

/** Options for `locator.click()`. */
export interface ClickOptions extends ActionOptions {
  /** Which pointer button to click (`'right'` invokes `onContextMenu`). @default 'left' */
  button?: "left" | "right";
}

/** `locator.filter()` options. */
export interface LocatorFilterOptions {
  /**
   * Keep matches whose text contains this string (case-insensitive,
   * whitespace-normalized) or matches this RegExp.
   */
  hasText: string | RegExp;
}

export interface RejectExpected {
  /**
   * The rejection's `code`: a `TestErrorCode` (driver codes such as
   * `E_PAGE_NOT_ACTIVE`, plus `E_TIMEOUT`, `E_OPENAPI_CONTRACT`; see
   * `TEST_ERROR_CODES`) or one the app declared in `AppErrorCodes`. Both are
   * closed, so a code that no longer exists or was never declared does not
   * compile.
   */
  code?: ExpectedErrorCode;
  message?: string | RegExp;
}

/**
 * Locator states are strict about ambiguity (narrow with `.nth()`,
 * `.first()`, `.last()` or `.filter()`):
 * - `attached`: exactly one match in the DOM, rendered or not.
 * - `visible`: exactly one match, and it is rendered — a non-empty box, not
 *   `display:none` or `visibility:hidden`, at any opacity — whether or not it is
 *   scrolled into the viewport (content below the fold or in an overflowing
 *   sheet is visible).
 * - `inViewport`: exactly one visible match that intersects the viewport.
 * - `hidden`: no visible match, including no match at all.
 * - `detached`: no match.
 * Several matches satisfy only `hidden` (when none is visible). The raw
 * `page.waitFor` driver checks the first match instead; see `PageWaitState`.
 */
export type LocatorState = "attached" | "detached" | "visible" | "hidden" | "inViewport";

export interface LocatorWaitOptions extends ExpectOptions {
  /** Defaults to `visible`. */
  state?: LocatorState;
}

export interface Locator {
  readonly selector: string;
  /** Wait until the locator reaches `state`; rejects at the timeout. */
  waitFor(options?: LocatorWaitOptions): Promise<void>;
  /**
   * Elements with `role` inside any match of this locator, optionally with an
   * exact accessible `name`. This locator must not be narrowed with `nth()`,
   * `first()`, `last()`, `filter()` or a role `name`.
   */
  getByRole(role: LocatorRole, options?: { name?: string | RegExp; selected?: boolean }): Locator;
  click(options?: ClickOptions): Promise<void>;
  /** Double-click: on text and editors, selects the word at the center (a long press on touch). */
  dblclick(options?: ActionOptions): Promise<void>;
  /**
   * Rest the app's pointer on the match's center, as a mouse does: `hover:` styles,
   * enter/leave handlers and `interestFor` hints follow. The pointer is injected into the app
   * window (macOS, Windows); the system cursor stays put and the window is not raised. A host
   * without a mouse rejects `E_NOT_SUPPORTED`: use `pin({ hover: true })` there.
   */
  hover(options?: ActionOptions): Promise<void>;
  /**
   * Hold the match hovered with no pointer, on every platform: its `hover:` styles show and an
   * `interestFor` hint opens as for a resting mouse. Real pointer moves do not end it;
   * `{ hover: false }` and the spec's end do.
   */
  pin(state: { hover: boolean }, options?: ActionOptions): Promise<void>;
  /**
   * Perform a semantic action by name, as a screen reader does: a swipe row's
   * `aria-actions` control (by its name), `increment`, `decrement`, `dismiss`, or an
   * `onPinch` element's `zoomin` and `zoomout`.
   */
  performAction(name: string, options?: InputOptions): Promise<void>;
  fill(text: string, options?: ActionOptions): Promise<void>;
  /** Choose an option of a `<select>` by value, else by label. */
  selectOption(value: string, options?: ActionOptions): Promise<void>;
  type(text: string, options?: InputOptions): Promise<void>;
  press(key: string, options?: InputOptions): Promise<void>;
  /** Hold Space on the focused editor until run finishes, even if it throws. */
  holdKey(key: "Space", run: () => void | Promise<void>): Promise<void>;
  /** Take keyboard focus from the match when it holds it: an editor hears its blur and the keyboard goes. */
  blur(options?: InputOptions): Promise<void>;
  /** Pick the match at `index` (of the filtered matches, after `.filter()`). */
  nth(index: number): Locator;
  first(): Locator;
  last(): Locator;
  /** Narrow the matches; `nth`/`first`/`last` then pick among what is left. */
  filter(options: LocatorFilterOptions): Locator;
  /*
   * One-shot reads: they neither wait nor retry. Assert with
   * `expect(locator)`, which does.
   */
  /** How many elements match now. */
  count(): Promise<number>;
  /** Whether exactly one match is rendered now; several matches reject. */
  isVisible(): Promise<boolean>;
  /** Whether the single match is enabled now, as `toBeEnabled()` checks it once; rejects unless exactly one matches. */
  isEnabled(): Promise<boolean>;
  /** The single match's text as the user sees it, whitespace-collapsed; rejects unless exactly one matches. */
  textContent(): Promise<string>;
  /** The single match's accessible description (`aria-describedby`), or `null` when absent. */
  description(): Promise<string | null>;
  /** The single match's value (input, textarea, select); rejects unless exactly one matches, or it has no value. */
  inputValue(): Promise<string>;
  /** The single match's attribute, `null` when absent; rejects unless exactly one matches. */
  getAttribute(name: string): Promise<string | null>;
  /** The single visible match's box in page CSS pixels, as `viewport()` measures; rejects unless exactly one is visible. */
  boundingBox(): Promise<{ x: number; y: number; width: number; height: number }>;
  /** The single match's opacity as drawn, 0 to 1, its ancestors' and running transitions' included; `isVisible()` stays true at 0, as in Playwright. Rejects unless exactly one matches. */
  opacity(): Promise<number>;
  /**
   * The box a finger reaches when nothing else lies under it. On a GPU page a control smaller
   * than the platform's touch target (44 pt, 48 dp on Android) is grown to it around its
   * centre; otherwise, with a mouse and on a WebView page, this is `boundingBox()`.
   */
  touchTarget(): Promise<{ x: number; y: number; width: number; height: number }>;
  /**
   * Scroll the single match wholly on screen, as far as it fits; resolves with no wait. Actions
   * reveal what they act on themselves: this is for a gesture or a read that needs it in view.
   */
  scrollIntoView(options?: { timeout?: number }): Promise<void>;
  /** The single match's selection as `[start, end]` on a GPU page: a focused editor's (equal at a caret) or a selectable text's selected range, else `null`. */
  selection(): Promise<[number, number] | null>;
}

/** A value that crosses the eval boundary unchanged. */
export type JsonValue =
  | string
  | number
  | boolean
  | null
  | JsonValue[]
  | { [key: string]: JsonValue };

/** JSON members preserve their shape; unsupported values reject at runtime. */
type JsonMember<R> =
  0 extends 1 & R ? any
    : unknown extends R ? unknown
    // Do not recursively expand the recursive JsonValue union.
    : R extends JsonValue ? R
    : R extends (...args: never[]) => unknown ? never
    : R extends Date | RegExp | Map<unknown, unknown> | Set<unknown> | WeakMap<object, unknown> | WeakSet<object> | PromiseLike<unknown> | symbol | bigint ? never
    : R extends URL | URLSearchParams | Response | Request | Headers | Blob | ArrayBuffer | ArrayBufferView | Error ? never
    : R extends ViewElement | ViewDocument | ViewWindow ? never
    : R extends readonly unknown[] ? { [K in keyof R]: JsonMember<R[K]> }
    : R extends object ? { [K in keyof R]: JsonMember<R[K]> }
    : never;

/** A remote result is JSON, or top-level void; nested undefined is rejected. */
export type Jsonable<R> = R extends undefined | void ? R : JsonMember<R>;

type CheckedResult<R> = [Awaited<R>] extends [Jsonable<Awaited<R>>] ? unknown : {
  readonly __resultMustBeJson: "Return JSON values or top-level void";
};
type JsonArgs<A extends unknown[]> = A & { [K in keyof A]: JsonMember<A[K]> };

/** A page on the stack, as `pageStack()` returns it. */
export interface LogicPage<TData = Record<string, unknown>, TActions = {}> {
  readonly route: string;
  /** The page's actions, as the View calls them. */
  readonly actions: TActions;
  readonly data: TData;
  setData(patch: Record<string, unknown>): void;
  /** Resolves once pending `setData` writes reached the View. */
  flush(): Promise<void>;
  /** The object a `definePage` page's `setup` received, with `navigationBar`, `refresh` and `video`. */
  readonly page?: PageApi<any, any, any>;
}

/** A page whose actions are not typed: any action name may be called. */
export type AnyLogicPage<TData = Record<string, unknown>> = LogicPage<TData, Readonly<Record<string, (...args: any[]) => unknown>>>;

/** The hooks `defineApp({...})` registered, as `appInstance()` returns them. */
export interface LogicApp {
  readonly [member: string]: unknown;
}

/**
 * What a function passed to `t.app.logic.eval(fn)` receives. It runs inside
 * the app's Logic runtime, so `lx` is the app's own. `appInstance` and
 * `pageStack` reach runtime state app code has no global for.
 */
export interface LogicScope {
  readonly lx: Lx & { automation(): Automation };
  /** The object `defineApp({...})` registered; `null` before it ran. */
  appInstance<T extends LogicApp = LogicApp>(): T | null;
  /** The page stack, bottom first. */
  pageStack<T extends LogicPage<any> = AnyLogicPage>(): T[];
  /** A live page by instance id, surface pages included; `undefined` once it is gone. */
  getPage<T extends LogicPage<any> = AnyLogicPage>(instanceId: string): T | undefined;
  /** The object the top page's `setup` received: `navigationBar`, `refresh`, `video`. */
  currentPage(): PageApi<any, any, any> | undefined;
}

type PageGlobal<K extends string, Fallback> = typeof globalThis extends { [P in K]: infer V } ? V : Fallback;

/**
 * An element as `t.app.view.eval(fn)` reads it, when the test tsconfig has no
 * DOM library: enough to read text, values and attributes without a cast.
 */
export interface ViewElement {
  readonly tagName: string;
  readonly id: string;
  readonly className: string;
  readonly textContent: string | null;
  readonly innerText?: string;
  /** Inputs, textareas and selects. */
  readonly value?: string;
  /** Checkboxes and radios. */
  readonly checked?: boolean;
  readonly disabled?: boolean;
  readonly children: ArrayLike<ViewElement>;
  getAttribute(name: string): string | null;
  hasAttribute(name: string): boolean;
  querySelector(selector: string): ViewElement | null;
  querySelectorAll(selector: string): ArrayLike<ViewElement>;
  closest(selector: string): ViewElement | null;
  getBoundingClientRect(): { left: number; top: number; width: number; height: number };
}

/** The page's `document` in `t.app.view.eval(fn)` without a DOM library. */
export interface ViewDocument {
  readonly title: string;
  readonly body: ViewElement;
  readonly documentElement: ViewElement;
  readonly activeElement: ViewElement | null;
  querySelector(selector: string): ViewElement | null;
  querySelectorAll(selector: string): ArrayLike<ViewElement>;
  getElementById(id: string): ViewElement | null;
}

/** The page's `window` in `t.app.view.eval(fn)` without a DOM library. */
export interface ViewWindow {
  readonly innerWidth: number;
  readonly innerHeight: number;
  readonly scrollX: number;
  readonly scrollY: number;
  readonly location: { readonly href: string; readonly pathname: string; readonly search: string };
  getComputedStyle(element: ViewElement): { getPropertyValue(name: string): string; readonly [property: string]: unknown };
  readonly [member: string]: unknown;
}

/**
 * What a function passed to `t.app.view.eval(fn)` receives: the page
 * WebView's `document` and `window`. With the DOM library in the test
 * tsconfig they are the DOM's own types; without it (the recommended test
 * tsconfig), `ViewDocument` and `ViewWindow`.
 */
export interface ViewScope {
  readonly document: PageGlobal<"document", ViewDocument>;
  readonly window: PageGlobal<"window", ViewWindow>;
}

/**
 * A function evaluated in the app's Logic runtime. It is sent as source text
 * (`fn.toString()`), so it must be self-contained: no variables, imports or
 * helpers from the test. Pass values as JSON arguments instead.
 */
export type LogicFunction<R, A extends unknown[]> = ((scope: LogicScope, ...args: A) => R | Promise<R>) & CheckedResult<R>;

/** A function evaluated in the page WebView; self-contained like `LogicFunction`. */
export type ViewFunction<R, A extends unknown[]> = ((scope: ViewScope, ...args: A) => R | Promise<R>) & CheckedResult<R>;

/**
 * A page's View — locators, function eval, and DOM scrolling. `t.app.view`
 * is whichever page is current at each call; `(await t.app.page()).view` is
 * one fixed page instance. Read elements and act on them through locators;
 * they wait for the element and retry, where a raw driver call would not.
 */
/** Roles `getByRole` resolves on both renderers. */
export type LocatorRole =
  | "button" | "link" | "heading" | "textbox" | "checkbox" | "switch" | "radio" | "radiogroup"
  | "slider" | "img" | "list" | "listitem" | "dialog" | "alert" | "status" | "combobox"
  | "menu" | "menuitem" | "progressbar" | "alertdialog" | "group" | "tooltip"
  | "tablist" | "tab" | "tabpanel" | "toolbar" | "tree" | "treeitem" | "listbox" | "option"
  | "menuitemcheckbox" | "menuitemradio" | "grid" | "row" | "gridcell" | "columnheader" | "rowheader";

/** `view.screenshot()` options. */
export interface ScreenshotOptions {
  /** Take a `<webview>`'s placeholder instead of failing `E_WEBVIEW_NOT_READY`. */
  allowNotReady?: boolean;
  /**
   * Keep the PNG as `screenshots/<save>.png` among the spec's attachments (1-100 of
   * [A-Za-z0-9._-]); the result's `path` is relative to the run's results directory.
   */
  save?: string;
}

/** `view.settled()` options. */
export interface ViewSettledOptions {
  /** How long the page must present no frame, in ms (default 500). */
  quietMs?: number;
  /** Give up after this many ms (default: the action timeout); must exceed `quietMs`. */
  timeout?: number;
}

/** `t.visual.shot()` options. */
export interface VisualShotOptions {
  /**
   * Regions left out of the comparison (clocks, carets, live data): a locator
   * matching one visible element, or a rect in the screenshot's own pixels, the
   * space `view.screenshot()` reports `width`/`height` in.
   */
  mask?: Array<Locator | { x: number; y: number; width: number; height: number }>;
  /** Wait for `view.settled()` first (default true); `false` is recorded on the shot. */
  settle?: boolean | ViewSettledOptions;
}

/** One recorded shot; `lxdev test --visual` compares it against its baseline after the run. */
export interface VisualShot {
  /** `<spec id>/<name>`: the baseline key, stable across runs. */
  key: string;
  /** The PNG attachment's path; a JSON sidecar beside it names the masks, appearance and settling. */
  attachment: string;
  width: number;
  height: number;
}

export interface TestVisual {
  /**
   * Capture the current page under `name` ([A-Za-z0-9._-], unique within the
   * spec). The spec never fails on a difference; `lxdev test --visual compare`
   * does. Pin the look with `view.environment()` first: an unpinned shot cannot
   * become a baseline.
   */
  shot(name: string, options?: VisualShotOptions): Promise<VisualShot>;
}

/** `view.environment()`: a spec's override of a GPU page's look. */
export interface ViewEnvironment {
  /** Light or dark; `null`: the device's. */
  appearance?: "light" | "dark" | null;
  still?: boolean;
  /** The system text size as a factor of the default, 0.5 to 3 (`1.3`, `2`); `null`: the device's. */
  textScale?: number | null;
  /** The system contrast setting; `null`: the device's. */
  contrast?: "standard" | "high" | null;
  /** The clock `useNow` and event `timeStamp`s read, epoch ms, standing still; `null`: the wall clock. `still` alone stops it where it is. */
  now?: number | null;
  /** What the page's and its tab bar's glass is drawn as, whatever the device would choose. A theme's `solid`, accessibility, a page too large for glass and the CPU renderer still draw it solid. Dev builds only. `null`: the device's choice. */
  glass?: "solid" | "glass" | null;
}

export interface TestView {
  testId(id: string): Locator;
  css(selector: string): Locator;
  /**
   * Elements with an ARIA role, natively or by `role`, optionally with an exact
   * accessible `name` (`aria-label`, else the text) or a pattern. The same
   * locator reads a WebView page and a GPU page.
   */
  getByRole(role: LocatorRole, options?: { name?: string | RegExp; selected?: boolean }): Locator;
  /**
   * Run `fn` in the page's WebView with JSON `args` and resolve to its JSON
   * result. `fn` must be self-contained (see `ViewFunction`).
   */
  eval<R, A extends unknown[]>(fn: ViewFunction<R, A>, ...args: JsonArgs<A>): Promise<Awaited<R>>;
  /** The same with a `timeout` (see `EvalOptions`). */
  eval<R, A extends unknown[]>(options: EvalOptions, fn: ViewFunction<R, A>, ...args: JsonArgs<A>): Promise<Awaited<R>>;
  /**
   * The page's pixels. A `<webview>` that has not drawn its content yet fails it with
   * `E_INVALID_STATE` (`reason` `'webviewNotReady'`) once a short wait runs out; `allowNotReady`
   * takes its placeholder. With `save`, the PNG is also kept among the spec's attachments and
   * `path` names it.
   */
  screenshot(options: ScreenshotOptions & { save: string }): Promise<Screenshot & { path: string }>;
  screenshot(options?: ScreenshotOptions): Promise<Screenshot>;
  /**
   * Wait until the GPU page presents no frame for `quietMs` (default 500):
   * transitions, image loads and scrolls have finished. An endless animation
   * never settles, so this rejects at `timeout`.
   */
  settled(options?: ViewSettledOptions): Promise<void>;
  /**
   * Show the GPU page in `appearance` (`null`: the device's), at `textScale` times the
   * system text size, under `contrast`, at the clock `now` and, with `still`, with reduced
   * motion, a steady caret and a stopped clock, for this spec only; `null` clears it.
   * Device and app settings are untouched; the spec's end clears it.
   */
  environment(pin: ViewEnvironment | null): Promise<void>;
  /**
   * Freeze the GPU page's animation clock and advance it by `ms` milliseconds, so a spec
   * can capture a transition mid-move; pass `null` to restore real time. Cleared on spec end.
   */
  advanceMotion(ms: number | null): Promise<void>;
  /**
   * Under `still`, a canvas's `paintFrame` runs once at time 0 and then only when stepped: run
   * `count` frames `deltaMs` apart, resolving once the last has presented.
   */
  advanceFrames(count: number, deltaMs: number): Promise<void>;
  /**
   * Under `still`, `useTimer`, `useEvery` and `closeAfterMs` hold: move the page's time by `ms`
   * (0 to 600000), running each timer at its own time with a frame between, and its clock with
   * it. Resolves once the last change has presented.
   */
  advanceTime(ms: number): Promise<void>;
  /** Scroll the page by a pixel delta (nearest scrollable container). */
  scroll(options?: Omit<PageScrollOptions, "page">): Promise<void>;
  /** A GPU page's frame pacing over the last `windowMs` (default 5000) plus presentation counters. */
  metrics(options?: { windowMs?: number }): Promise<TestMetrics>;
  /** Draw the renderer's frame-statistics HUD over this GPU page, or stop. */
  hud(on: boolean): Promise<void>;
  /**
   * Lose this GPU page's WebGPU devices as a driver loss would, or only the one `canvas` draws
   * with. Losing a canvas's device ends every canvas on that device; each reopens when the page
   * next shows. Answers the devices lost and each ended canvas's `data-testid`, else its
   * `aria-label`, else `null`. Rejects `E_NOT_SUPPORTED` on a WebView page.
   */
  loseDevice(canvas?: Locator): Promise<{ devices: number; canvases: readonly (string | null)[] }>;
  /**
   * Refuse WebGPU for this attempt, to every page including those opened later: `'adapter'`
   * makes `requestAdapter()` resolve null, `'device'` makes `requestDevice()` reject with an
   * OperationError; `null` lifts it. The attempt's end lifts it too.
   */
  refuseWebGPU(refuse: "adapter" | "device" | null): Promise<void>;
  /** A real OS tap at a page CSS point or locator's settled center. */
  tap(at: GestureTarget, options?: TapOptions): Promise<GestureTrace>;
  /** A real swipe at page CSS pixels; see [Gestures]. */
  swipe(options: SwipeOptions): Promise<GestureTrace>;
  /** Press on the locator's center and move it by `dx`, `dy`. */
  drag(locator: Locator, options: DragOptions): Promise<GestureTrace>;
  /**
   * Press at `from` and move to `to`, both in points from the top-left of the locator's bounding box:
   * what an `onPointer` element reports when it has no padding or border.
   */
  scrub(locator: Locator, options: ScrubOptions): Promise<GestureTrace>;
  /** Release while moving at `velocity` px/s; `direction` is the finger's. */
  fling(direction: GestureDirection, velocity?: number, options?: FlingOptions): Promise<GestureTrace>;
  /** Pull down from near the top, hold, release; samples the refresh indicator throughout. */
  pullToRefresh(options?: PullToRefreshOptions): Promise<PullToRefreshResult>;
  /**
   * Zoom the locator by `scale`: two fingers about its centre (or `at`) on a phone, Ctrl + wheel
   * or the system's magnify on a desktop.
   */
  pinch(locator: Locator, options: PinchOptions): Promise<GestureTrace>;
  /** A mouse wheel (or, with `input: "trackpad"`, a two-finger scroll) over the locator. */
  wheel(locator: Locator, options: WheelOptions): Promise<GestureTrace>;
  /** Hold one pointer down for checks in the middle of a gesture; several may be held at once. */
  touch(at: GestureTarget, options?: TouchOptions): Promise<TestFinger>;
  /** The page's pull-to-refresh indicator; `E_NOT_SUPPORTED` without one. */
  refreshIndicator(): Promise<RefreshIndicator>;
  /** The on-screen part of the page, in page CSS pixels. */
  viewport(): Promise<{ left: number; top: number; width: number; height: number }>;
}

/** A gesture point: `[x, y]` in page CSS pixels, or a locator's center. */
export type GestureTarget = readonly [number, number] | Locator;

/** Options for `view.tap()`. */
export interface TapOptions {
  /** Override the pointer device (`"touch"`, `"mouse"`, `"trackpad"`). */
  input?: GestureInput;
}

/** What a gesture delivered. `delivered: 'view'` names a fallback past the platform's input dispatch. */
export interface GestureTrace {
  input: GestureInput;
  delivered: "window" | "view";
  events: number;
  durationMs: number;
  /** A host that injects into its window put this one straight into the view. */
  reason?: "receiver_unsupported";
}

/** One gesture of a spec, as its JSON result records it. */
export interface GestureRecord extends GestureTrace {
  api: string;
}

export interface SwipeOptions {
  from: GestureTarget;
  to: GestureTarget;
  /** Travel time (default 300 ms). */
  durationMs?: number;
  /** Moves along the way (default one per 16 ms). */
  steps?: number;
  /** Rest before lifting so the release carries no velocity (default 100 ms). */
  hold?: number;
  input?: GestureInput;
}

export interface DragOptions {
  button?: "primary" | "middle";
  dx: number;
  dy: number;
  /** Default 500 ms. */
  durationMs?: number;
  /** Default 100 ms. */
  hold?: number;
  input?: GestureInput;
}

export interface ScrubOptions {
  from: readonly [number, number];
  to: readonly [number, number];
  /** Default 500 ms. */
  durationMs?: number;
  /** Default 100 ms. */
  hold?: number;
  input?: GestureInput;
}

export interface FlingOptions {
  /** Start point (default: across the viewport from `direction`). */
  at?: GestureTarget;
  input?: GestureInput;
}

export interface PinchOptions {
  /** The overall factor: above 1 zooms in, below 1 out. */
  scale: number;
  /** The centre, in points from the top-left of the locator's box (default: its visible centre). */
  at?: readonly [number, number];
  /** How far the centre moves across and down during the pinch, in points (default none), as `PinchEvent.panX`/`panY`. */
  panX?: number;
  panY?: number;
  /** Default 300 ms. */
  durationMs?: number;
  /** `touch` moves two fingers, `trackpad` sends the system's magnify (Ctrl + wheel on Windows),
   * `mouse` Ctrl + wheel. Default: `touch` where the host has it, else `trackpad`. */
  input?: GestureInput;
}

export interface WheelOptions {
  /** Points to scroll, positive toward the right and the bottom, as `WheelEvent.deltaX`/`deltaY`; a notch is 48. */
  deltaX?: number;
  deltaY?: number;
  /** Where the cursor rests, in points from the top-left of the locator's box (default: its centre). */
  at?: readonly [number, number];
  /** Hold Ctrl: over an `onPinch` element this zooms instead. */
  ctrlKey?: boolean;
  /** `mouse` (default) turns notches; `trackpad` sends a phased two-finger scroll. */
  input?: "mouse" | "trackpad";
}

export interface TouchOptions {
  input?: GestureInput;
  /** Hold a pressed pointer, as `drag` does: a finger, or the mouse on a desktop. A desktop's
   * default trackpad presses nothing while its fingers rest. Ignored with `input`. */
  press?: boolean;
}

export interface PullToRefreshOptions {
  /** Finger travel in page CSS pixels (default 160). */
  distance?: number;
  /** Rest before releasing, in ms (default 300). */
  hold?: number;
  /** `false` keeps the finger down: finish with the result's `finger`. */
  release?: boolean;
  /** Start point (default: near the top of the viewport). */
  at?: GestureTarget;
  input?: GestureInput;
}

export interface PullToRefreshResult extends GestureTrace {
  /** The indicator reached `refreshing`. */
  refreshed: boolean;
  /** Largest indicator offset seen, in page CSS pixels. */
  maxOffset: number;
  /** Indicator phases in the order they were seen. */
  phases: RefreshPhase[];
  /** With `release: false`, the finger still down. */
  finger?: TestFinger;
}

/** One pointer held down by `touch`. */
export interface TestFinger {
  readonly at: [number, number];
  moveTo(at: GestureTarget, options?: { durationMs?: number; steps?: number }): Promise<GestureTrace>;
  hold(ms: number): Promise<GestureTrace>;
  up(): Promise<GestureTrace>;
  cancel(): Promise<GestureTrace>;
}

/** What `t.app.chrome.tap` presses: a label, or a label in one area. */
export type ChromeTarget = string | { label: string; scope?: string };

/**
 * Host chrome (`t.app.chrome`): found through the host's own view or
 * accessibility tree and pressed with a real tap at its bounds.
 */
export interface TestChrome {
  elements(options?: { scope?: string }): Promise<readonly ChromeElement[]>;
  /** Waits (5 s) for exactly one element with the label, then taps it. */
  tap(target: ChromeTarget, options?: { timeout?: number }): Promise<GestureTrace>;
  /**
   * The host window, in the frame `elements` reports bounds in. A page's
   * `t.app.view.viewport()` is in its own points, which a desktop device frame scales.
   */
  viewport(): Promise<{ left: number; top: number; width: number; height: number }>;
}

/** The tab bar (`t.app.tabBar`); on a desktop shell, the app's sidebar rows. */
export interface TestTabBar {
  tap(label: string, options?: { timeout?: number }): Promise<GestureTrace>;
}

/** Host-window gestures (`t.app.gesture`), in window points. */
export interface TestGesture {
  swipe(options: Omit<SwipeOptions, "from" | "to"> & { from: readonly [number, number]; to: readonly [number, number] }): Promise<GestureTrace>;
  /** The system back swipe; `E_NOT_SUPPORTED` where the system does not take injected input. */
  edgeBack(options?: { edge?: "left" | "right" }): Promise<GestureTrace>;
  /** A press and release at window points, routed by the system's input dispatch as a finger is; `E_NOT_SUPPORTED` where the host cannot inject. */
  tap(at: readonly [number, number], options?: { input?: GestureInput }): Promise<GestureTrace>;
}

/** Native app-window input, independent of a page selector or DOM focus. */
export interface TestWindow {
  /** Pointer input; coordinates and window selection follow the native driver. */
  readonly pointer: PagePointer;
  readonly key: PageKey;
  /**
   * Make a desktop host window landscape (wider) or portrait (taller), as a
   * user resizes it; `E_NOT_SUPPORTED` on a phone, which turns with its device.
   */
  orient(orientation: "landscape" | "portrait"): Promise<{ width: number; height: number }>;
}

/**
 * Leading options of `eval(options, fn, ...args)`. Without them an eval may
 * take 10 s, clamped to the test's remaining budget.
 */
export interface EvalOptions {
  /**
   * How long `fn` may run, in ms, for work that legitimately takes longer
   * (a download, a transcode). Clamped to the test's remaining budget.
   */
  timeout?: number;
}

/**
 * `t.app.page()` selector: a configured page name, which must match exactly
 * one live instance, or a live instance id.
 */
export type PageSelector = { name: string; instanceId?: never } | { instanceId: string; name?: never };

/** `t.app.page()` options. */
export interface PageBindOptions {
  /**
   * How long to wait for a matching live instance, in ms (default 5000),
   * clamped to the test's remaining budget.
   */
  timeout?: number;
}

/** What a page action that takes more than one parameter becomes. */
export interface UnaryActionsOnly {
  readonly __pageActionsTakeOnePayload: "Page actions take at most one JSON payload; change the action to take an object";
}

/**
 * A contract's actions as a test calls them: each takes at most one JSON
 * payload and resolves to its JSON result once Logic settles it.
 * Generators (streamed actions) are not callable from a test.
 */
export type PageActionCalls<A> = {
  readonly [K in keyof A as A[K] extends (...args: any[]) => any ? K : never]:
    A[K] extends (...args: any[]) => AsyncGenerator<any, any, any> | Generator<any, any, any>
      ? never
      : A[K] extends (...args: infer P) => infer R
        ? P extends [] | [unknown?]
          ? (...args: JsonArgs<P> & CheckedResult<R>) => Promise<Jsonable<Awaited<R>>>
          : UnaryActionsOnly
        : never;
};

/** Call controls kept separate from an action's JSON payload. */
export interface PageInvokeOptions {
  /** Per-call budget in ms; defaults to the test's remaining budget. */
  timeout?: number;
}

export type PageInvokeCalls<A> = {
  readonly [K in keyof PageActionCalls<A>]: PageActionCalls<A>[K] extends (...args: infer P) => infer R
    ? (name: K, options: PageInvokeOptions & (P extends [] ? { payload?: never }
      : [] extends P ? { payload?: P[0] } : { payload: P[0] })) => R
    : never;
};

/** Refuses a page type whose `data` is not JSON, naming the problem at the call. */
export type JsonPageData<P extends PageDefinition> = [P["data"]] extends [JsonData<P["data"]>]
  ? unknown
  : { readonly __pageDataMustBeJson: "Page data must be JSON: no functions, Dates, Maps, Sets or class instances" };

/**
 * One live page instance, fixed when `t.app.page()` resolved: it never
 * follows navigation or a replacement, and every call on it rejects once
 * the instance is gone. Type it with `typeof page`, or `PageDefinition<Data, Actions>`
 * for a page this package cannot import.
 */
export interface TestPage<C extends PageDefinition> {
  readonly instanceId: string;
  /** Configured page name. */
  readonly name: string;
  /** This instance's View. */
  readonly view: TestView;
  /** This instance's Logic `data`, as `page.update` delivers it to the View. */
  data(): Promise<C["data"]>;
  /** The contract's public actions, invoked through the page's own bridge. */
  readonly actions: PageActionCalls<C["actions"]>;
  /** Invoke one action with a local timeout, separate from its payload. */
  invoke<K extends keyof PageInvokeCalls<C["actions"]>>(
    name: K,
    options: Parameters<Extract<PageInvokeCalls<C["actions"]>[K], (...args: any[]) => any>>[1],
  ): ReturnType<Extract<PageInvokeCalls<C["actions"]>[K], (...args: any[]) => any>>;
}

/**
 * `t.app.logic`: the app's Logic runtime, for what the UI cannot show. Read
 * page state with `(await t.app.page()).data()`; call actions through
 * `page.actions`.
 */
export interface TestLogic {
  /**
   * Run `fn` in the app's Logic runtime with JSON `args` and resolve to its
   * JSON result. `fn` must be self-contained (see `LogicFunction`).
   */
  eval<R, A extends unknown[]>(fn: LogicFunction<R, A>, ...args: JsonArgs<A>): Promise<Awaited<R>>;
  /** The same with a `timeout` (see `EvalOptions`). */
  eval<R, A extends unknown[]>(options: EvalOptions, fn: LogicFunction<R, A>, ...args: JsonArgs<A>): Promise<Awaited<R>>;
}

/** Nav actions' wait. */
export interface NavWaitOptions {
  /**
   * `'ready'` (default) resolves after the landed page's `onReady` and
   * rejects if the app replaces it first; `'commit'` resolves once the page
   * stack changed.
   */
  waitUntil?: "commit" | "ready";
  /** Bound for `'ready'` in ms (default 15000), clamped to the test's remaining budget. */
  timeout?: number;
}

/** Where `t.app.nav.go` / `reset` land: a configured page with its params, or a tab. */
export type NavTarget = NavDriverTarget;

/** `t.app.nav.go` options. */
export interface NavGoOptions extends NavWaitOptions {
  /** Replace the current page instead of pushing (rejects tab targets). */
  replace?: boolean;
}

/** A navigation bar button `t.app.nav.press` can press. */
export type NavButton = "back" | "home";

/** `t.app.nav`: the page stack. Actions resolve to the landed page. */
export interface TestNav {
  /** Push `{ page }`, replace with `{ replace: true }`, or switch to `{ tab }`. */
  go(target: NavTarget, options?: NavGoOptions): Promise<PageInfo>;
  /** Unload every page (cached tab pages included) and open a fresh instance of the target. */
  reset(target: NavTarget, options?: NavWaitOptions): Promise<PageInfo>;
  /**
   * Pop `n` pages (default 1) programmatically, as `lx.nav.back(n)`; a leave guard is not asked.
   * @example
   * ```ts
   * await t.app.nav.back(2, { waitUntil: 'commit' });
   * ```
   */
  back(n?: number, options?: NavWaitOptions): Promise<PageInfo>;
  /**
   * Press a navigation bar button as the user does. A page holding the leave
   * guard stays and is asked, so this resolves to the same page.
   */
  press(button: NavButton, options?: NavWaitOptions): Promise<PageInfo>;
  current(): Promise<PageInfo>;
  /** Status of a configured page by name; omit `page` for the current page. */
  info(options?: PageRef): Promise<PageInfo>;
  stack(): Promise<readonly PageInfo[]>;
}

/**
 * One call the app made, as `route.calls()`, a scenario's `calls()` and
 * `t.app.network.calls()` list it.
 */
export interface NetworkCall {
  /**
   * Increasing within the log the call was read from, never reused: calls
   * in one millisecond differ by it. A route's calls share the host's
   * request log; a scenario counts its HTTP calls and the companion its
   * Function calls separately.
   */
  seq: number;
  /** Epoch milliseconds. */
  time: number;
  /** `http`: Logic `fetch`; `sse`: `lx.network.sse`; `native`: a native route call; `function`: a Worker Function call. */
  kind: "http" | "sse" | "native" | "function";
  /** `http`: upper-case method and URL. */
  method?: string;
  url?: string;
  /** `native`: the route; `body` is its input. */
  route?: string;
  /** `function`: the Function's name. */
  function?: string;
  /** `http`: the answered status; `null` when none was (abort, hang, still pending). */
  status?: number | null;
  /**
   * The request body (parsed when it is JSON; text otherwise), or a
   * Function call's arguments. `null` when there is none or it could not be
   * read without consuming it.
   */
  body?: unknown;
  /** Request headers with lower-case names; calls a route handled only. */
  headers?: Record<string, string>;
  /**
   * What answered: a scenario `rule`, a test `route`, a `mock` handler
   * (`mocks/`), the `real` backend, or the dev session's `companion` for a
   * Function no rule matched.
   */
  answeredBy: "rule" | "route" | "mock" | "real" | "companion";
  /** The scenario rule that answered (1-based). */
  rule?: number;
  /** `function`: `result`, `error`, `fault` or `default`; `native`: `result` or `error`. */
  outcome?: string;
  /** Why no scenario rule matched, when rules targeted the call. */
  noMatch?: string;
}

/** `waitForCall()` options. */
export interface WaitForCallOptions {
  /** Default: the action timeout (5000 ms), clamped to the test's remaining budget. */
  timeout?: number;
  interval?: number;
}

/** A test route, test-scoped: removed when the test ends. */
export interface TestRoute {
  readonly id: number;
  readonly pattern: string;
  /** Remove the route. Removing one that already expired is not an error. */
  remove(): Promise<void>;
  /** Calls this route handled, oldest first. */
  calls(): Promise<NetworkCall[]>;
  /**
   * Resolve with the oldest call this route handled that an earlier
   * `waitForCall()` did not already return, waiting for it if there is none
   * yet. On timeout the error lists the route's recent calls. The host's
   * request log is bounded (1000 requests, 16 MiB of bodies, across apps);
   * when it dropped this route's calls before a wait read them, the wait
   * fails saying so rather than skip them, and the next one resumes after
   * the gap.
   */
  waitForCall(options?: WaitForCallOptions): Promise<NetworkCall>;
}

/**
 * `t.app.network`: test routing of the app's Logic `fetch` and `lx.network.sse`,
 * test-scoped: routes are removed when the test ends.
 */
export interface TestNetwork {
  /** The newest matching route handles a request; unmatched requests are untouched. */
  route(pattern: NetworkRoutePattern, handler: NetworkRouteHandler): Promise<TestRoute>;
  /** Calls this test's routes handled, oldest first. */
  calls(): Promise<NetworkCall[]>;
  /**
   * Wait until the app has no `fetch` on the wire for `quietMs` (default 200),
   * at most `timeoutMs` (default 3000); SSE does not count. Never rejects for
   * a busy app: `idle` is false and `pending` names what still runs. A test
   * that relaunches already starts after it; call it after a manual
   * `profile.checkpoint()`/`restore()`, before routing.
   */
  idle(options?: { timeoutMs?: number; quietMs?: number }): Promise<NetworkIdle>;
}

/** `scenario.waitForCall()` target: a rule's target as the file writes it, or its number. */
export type ScenarioCallTarget = ScenarioCallFilter;

/** `t.scenario`. */
export interface TestScenarios {
  /**
   * Put an app into a product state from a scenario file (and one of its
   * variants), on top of the mock selection: `http` rules answer Logic
   * `fetch`, `function` rules go to the dev session's companion.
   * `app` installs `http` rules on that lxapp instead of `t.app`; a
   * scenario with `function` rules rejects, since those are not app-scoped.
   * Test-scoped: a second call replaces the first, and the test's end
   * removes it. A failed test reports its per-rule hits and the calls that
   * reached it.
   */
  use(definition: ScenarioInput, options?: { app?: string; variant?: string }): Promise<TestScenario>;
}

/** The scenario `t.scenario.use()` installed, test-scoped. */
export interface TestScenario {
  readonly name: string | null;
  readonly variant: string | null;
  /** Its rules with their hit counts, read when accessed. */
  readonly rules: readonly ScenarioRuleInfo[];
  /**
   * Calls that reached the scenario since it was installed, oldest first:
   * all of them, or those of one rule target (`{ http: 'GET **\/x' }`,
   * `{ function: 'orders.submit' }`) or rule number (`{ rule: 2 }`).
   */
  calls(filter?: ScenarioCallFilter): Promise<NetworkCall[]>;
  /**
   * Resolve with the oldest call to `target` that an earlier `waitForCall`
   * for the same target did not already return, waiting for one if needed.
   * On timeout the error lists the scenario's recent calls. A scenario
   * keeps its last 200 HTTP calls and the companion its last Function
   * calls; when calls were dropped before a wait read them, the wait fails
   * saying so, and the next one resumes after the gap.
   */
  waitForCall(target: ScenarioCallTarget, options?: WaitForCallOptions): Promise<NetworkCall>;
  /** Remove the scenario before the test ends. */
  remove(): Promise<void>;
}

/**
 * `t.app.clock`: test clock for the app's Logic (`Date`, timers,
 * `performance.now`). Test-scoped: a clock still installed when the test
 * ends is uninstalled, and if that drops pending test timers the next test
 * starts from a relaunched home page.
 */
export interface TestClock {
  /** Put Logic on test time. Rejects with `E_CLOCK_INSTALLED` when a clock already is. */
  install(options?: ClockInstallOptions): Promise<ClockState>;
  /** Advance by `ms`, firing each timer due on the way at its own time. */
  tick(ms: number): Promise<ClockAdvance>;
  /** Fire timers, including those they schedule, until none is left. */
  runAll(options?: ClockRunAllOptions): Promise<ClockAdvance>;
  /** Change what `Date` reads without firing timers. */
  setSystemTime(time: ClockTime): Promise<ClockState>;
  /**
   * Return Logic to real time. Pending test timers are dropped, never fired;
   * the report's trace says how many.
   */
  uninstall(): Promise<void>;
}

/**
 * `t.app.dialogs`: the dialogs the app's Logic opens during this test, all
 * recorded. Toasts are always drawn. Dialogs (`lx.ui.alert`,
 * `confirm`) and action sheets are drawn unless an answer is queued for the
 * next one or strict answer mode is explicitly enabled.
 * An answer no dialog used fails the test when it ends. Each test starts
 * with nothing recorded or queued; outside a test run dialogs draw as usual.
 */
export interface TestDialogs {
  /** Toasts presented so far, oldest first. Poll it: `expect.poll(() => t.app.dialogs.toasts())`. */
  toasts(): Promise<ToastRecord[]>;
  /** Modals opened so far, with the answer each got (the user's, when drawn). */
  modals(): Promise<ModalRecord[]>;
  /** `lx.ui.actionSheet` calls so far, with the answer each got. */
  actionSheets(): Promise<ActionSheetRecord[]>;
  /**
   * Answer the next modal: `{ confirm: true }` confirms, `{ confirm: false }`
   * cancels. Later modals draw normally unless strict mode is enabled.
   */
  answerNextModal(answer: ModalAnswer): Promise<void>;
  /**
   * Answer the next action sheet: `{ index }` picks that item, `{ cancel: true }`
   * dismisses it. Later sheets draw normally unless strict mode is enabled.
   */
  answerNextActionSheet(answer: ActionSheetAnswer): Promise<void>;
  /** Require queued answers for every dialog of a kind until changed again. Returns the prior modes. */
  setAnswerMode(mode: { modals?: "draw" | "strict"; actionSheets?: "draw" | "strict" }):
    Promise<{ modals: "draw" | "strict"; actionSheets: "draw" | "strict" }>;
  /** Apply answer modes while `body` runs, then restore the previous modes, including when it throws. Await scopes sequentially. */
  withAnswerMode<T>(mode: { modals?: "draw" | "strict"; actionSheets?: "draw" | "strict" },
    body: () => T | Promise<T>): Promise<T>;
}

/** Shell aside slot name (`"panel"` or `"native"`). */
export type AsideSlot = "panel" | "native";

/** `t.app.feedback`: the real window feedback overlay (GPU View + model state). */
export interface TestFeedback {
  readonly view: Pick<TestView, "testId" | "getByRole" | "css" | "screenshot" | "settled">;
  /** Read `{ toast, dialog, blocksInput, focused }` from the window feedback model. */
  state(): Promise<import("@lingxia/logic/automation").FeedbackState>;
}

/** `t.app.system`: dev-only system dialog answer booking and normalized native request assertions. */
export interface TestSystem {
  /**
   * Answer the app's next OS dialog of `kind`. Booked (no `options`): taken at the platform edge,
   * no dialog appears. Shown (`{ shown: true }`, in a test with `requires: { systemDialogs: true }`):
   * the real dialog appears and the dev session's operator answers it on screen. An answer no dialog
   * used, or a shown answer whose outcome differs, fails the test.
   */
  answer: import("@lingxia/logic/automation").SystemDialogDriver["answer"];
  /** Read normalized native requests recorded right before OS dialog presentation. */
  requests(
    kind?: import("@lingxia/logic/automation").SystemDialogKind,
    options?: { clear?: boolean },
  ): Promise<import("@lingxia/logic/automation").RecordedSystemRequest[]>;
  /** Drop this test's booked answers and recorded requests now. */
  clear(): Promise<void>;
  /** Fixture documents the pickers list, removed when the test ends; a retry creates its own. */
  readonly documents: import("@lingxia/logic/automation").SystemDocuments;
}

/**
 * `t.app`: the app under test. A saved `t.app` (or any part of it) keeps
 * reaching the app after a profile checkpoint or restore reopens it.
 */
export interface TestApp {
  /**
   * Bind one live page instance: the current page, or the one `selector`
   * names (a page kept below the current one, or one a surface shows),
   * waiting for it to open. The handle never follows navigation.
   */
  page<C extends PageDefinition & JsonPageData<C> = PageDefinition>(selector?: PageSelector, options?: PageBindOptions): Promise<TestPage<C>>;
  /** The View of whichever page is current at each call. */
  readonly view: TestView;
  /** The real window feedback overlay (toast + dialogs) rendered over the app's window; for Logic-side dialog interception see `dialogs`. */
  readonly feedback: TestFeedback;
  /** Dev-only system dialog answer booking and normalized native request assertions. */
  readonly system: TestSystem;
  /** Native app-window input, independent of pages and DOM focus. */
  readonly window: TestWindow;
  /** Real gestures on the host window: edge back, tab bar. */
  readonly gesture: TestGesture;
  /** Host chrome by label: navigation bar buttons, capsule, sidebar rows. */
  readonly chrome: TestChrome;
  /** Tab bar items by label. */
  readonly tabBar: TestTabBar;
  /** The app's Logic runtime: `eval(fn)`. */
  readonly logic: TestLogic;
  /** The page stack; actions wait for the landed page's `onReady` unless you pass `waitUntil`. */
  readonly nav: TestNav;
  /** Test-scoped test routing of Logic `fetch`. */
  readonly network: TestNetwork;
  /** Test-scoped plugin mocks and native-opened plugin pages. */
  readonly plugin: TestPlugin;
  /** Test-scoped test clock for the app's Logic. */
  readonly clock: TestClock;
  /** Logic-side recording & answering of toasts, modals and action sheets; for the real overlay View and `blocksInput`/`focused` state see `feedback`. */
  readonly dialogs: TestDialogs;
  /** Checkpoint and roll back the app's isolated data. */
  readonly profile: ProfileFixture;
  /** Collapse or restore a shell aside slot (`"panel"` by default). */
  readonly aside: {
    collapse(options?: { slot?: AsideSlot }): Promise<boolean>;
    restore(options?: { slot?: AsideSlot }): Promise<boolean>;
  };
  info: LxAppDriver["info"];
  pages: LxAppDriver["pages"];
  surfaceLayout: LxAppDriver["surfaceLayout"];
  /**
   * A GPU page's frame pacing over the last `windowMs` (default 5000) plus its presentation
   * counters; the current page unless `page` names one. Rejects `E_NOT_SUPPORTED` on a WebView page.
   */
  metrics(options?: { page?: string; windowMs?: number }): Promise<TestMetrics>;
  /** Draw the renderer's frame-statistics HUD over a GPU page, or stop. */
  hud(on: boolean, options?: { page?: string }): Promise<void>;
}

/** Handle returned by `t.app.plugin.mock(alias, handlers)`. */
export interface TestPluginMock {
  /** Removes this plugin mock so `requirePlugin(alias)` falls back to the real plugin. */
  remove(): Promise<void>;
}

/**
 * A plugin page `t.app.plugin.openNative` opened. It deliberately has no `send`/`onMessage`:
 * host native code gets only the page's result, and so does the test.
 */
export interface TestNativePluginPage<Result = unknown> {
  /** Resolves once the page is open; rejects when it could not open. */
  readonly opened: Promise<void>;
  /**
   * The open page itself: it is a cover, sheet or drawer, never the app's current page, so
   * `t.app.view` does not reach it. Read it once `opened` has resolved.
   */
  readonly view: TestView;
  /**
   * Settles as `lx.plugin.open` does: `{ status: 'ok', value }` with what `lx.plugin.close(value)`
   * passed, or `{ status: 'canceled' }`. Rejects when the page never opened.
   */
  readonly result: Promise<PluginFlowResult<Result>>;
  /**
   * Close the page (an unsettled flow resolves canceled); resolves once it is gone, so the
   * plugin can be opened again at once. A page that never opened is a no-op.
   */
  close(): Promise<void>;
}

/** `t.app.plugin`: test-scoped plugin mocks and native-opened plugin pages. */
export interface TestPlugin {
  /**
   * Open a page of plugin `pluginId`, which the host's home lxapp declares, as host native code
   * does: a cover, sheet (the default) or drawer over whatever is in front. pluginId is the
   * lxPluginId, not the lxapp.json alias. A page still open when the test ends is closed.
   */
  openNative<Result = unknown>(pluginId: string, options?: NativePluginOpenOptions): TestNativePluginPage<Result>;
  /**
   * Intercepts `requirePlugin(alias)` in the app's Logic runtime for the remainder of the test
   * (or until `remove()`), returning `handlers` without downloading or loading the real plugin.
   */
  mock(
    alias: string,
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    handlers: Record<string, (...args: any[]) => unknown>,
  ): Promise<TestPluginMock>;
}

/** `t.app.metrics()`: frame times in ms, dropped refreshes and jank, latencies and reveal counters. */
export interface TestMetrics extends PageFramePacing {
  /** How the host's View core was compiled: frame budgets hold for `release` only. */
  profile: "debug" | "release";
  /** Milliseconds from the page opening to its first and latest presents. */
  firstPresentAt: number | null;
  lastPresentAt: number | null;
  /** Every frame the page presented since it opened. */
  framesTotal: number;
  /** Nodes the presented frame laid out; `null` before the first frame. */
  nodes: number | null;
  /**
   * `windowCovered`: other windows cover the page's window, which then parks animations and video (desktop only).
   * `covers`: returns shown under the host's snapshot of the page's last frame until a frame at the current size reached the screen;
   * `snapshotShown`: one is up now; `lastCoverMs`: how long the last one stayed.
   */
  reveal: { count: number; deadlines: number; watchdogs: number; windowCovered: boolean; covers: number; snapshotShown: boolean; lastCoverMs: number | null; lastReveal: { reason: string; atMs: number } | null };
  /** Frames dropped since the page loaded for finishing past the View budget. */
  budget: { overruns: number };
  /** The presented frame's composition work; `null` when it drew without composition. */
  composite: PageCompositeStats | null;
  backdropCache: PageBackdropCache | null;
  /** Median preparation cost by stage of the frames in the window; `null` when none presented. */
  stagesMs: PageStageMedians | null;
  /** The host's latest push or pop slide of this page; `null` before one. */
  transition: PageTransition | null;
  /** The page clear of system bars and host chrome, in page points, and the floor colour it shows there when empty; `null` before the first frame. */
  contentArea: { area: { left: number; top: number; width: number; height: number }; canvas: string } | null;
  /** The page's WebGPU devices, their bytes and losses, and each canvas's frames in the window; `null` until it requests a device. */
  webgpu: PageWebGpu | null;
}

/** A checkpoint of the app's isolated data. */
export interface ProfileCheckpoint {
  readonly id: string;
}

/**
 * `t.app.profile`: checkpoint and roll back the app's isolated data by hand.
 * Needs an isolated run (`lxdev test --profile`); otherwise every call
 * rejects with `E_PROFILE_NOT_ISOLATED`. `checkpoint` and `restore` close the
 * app and reopen it at its initial page; every fixture app of it, saved or
 * not, follows the reopened app.
 */
export interface ProfileFixture {
  /** Snapshot the app's data. */
  checkpoint(): Promise<ProfileCheckpoint>;
  /**
   * Roll the app's data back to `checkpoint` (or its id). With `keep`, the
   * `lx.storage` keys those globs match keep their current state;
   * `kept` lists the ones that existed.
   */
  restore(checkpoint: ProfileCheckpoint | string, options?: ProfileRestoreOptions): Promise<ProfileRestoreResult>;
  /** Discard `checkpoint`. */
  drop(checkpoint: ProfileCheckpoint | string): Promise<void>;
}

/** `t.app.profile.restore` options. */
export interface ProfileRestoreOptions {
  /**
   * `lx.storage` keys whose current state survives the rollback: globs
   * over the whole key (`*` any run of characters, `?` one). A matching key
   * keeps its current value, one added since the checkpoint stays, and one
   * deleted since stays deleted. Files always roll back.
   */
  keep?: readonly string[];
}

/**
 * `t.automation`: the host-run automation root, traced and stopped with the
 * test like `t.app`.
 */
export interface TestAutomation extends Omit<HostRunAutomation, "lxapp" | "browser" | "desktop" | "terminal"> {
  /** The app `t.app` is pinned to (the same object), or another running one by id. */
  lxapp(): TestApp;
  lxapp(appId: string): TestApp;
  /**
   * The host app's browser tabs.
   *
   * @privileged host — reading it never throws; on a host without a browser
   * shell each call rejects.
   */
  readonly browser: BrowserDriver;
  /**
   * Local-OS desktop automation (Windows/macOS).
   *
   * @privileged host — reading it never throws; on a host built without
   * desktop automation each call rejects.
   */
  readonly desktop: DesktopDriver;
  /**
   * Native terminal workspace state and pane actions.
   *
   * @privileged host — reading it never throws; on a host without a native
   * terminal each call rejects.
   */
  readonly terminal: TerminalDriver;
}

/**
 * Awaiting `expect(…)` or `expect.poll(…)` itself checks nothing: this member
 * makes `await expect(x)` without a matcher a type error, and it rejects at
 * run time naming the line.
 */
export interface NeedsMatcher<Hint extends string> {
  then(needsAMatcher: Hint): never;
}

/** `expect.poll(read)` matchers: they call `read` until the matcher passes. */
export interface RetryMatchers<T> extends NeedsMatcher<"expect.poll(read) checks nothing until a matcher is called: await expect.poll(read).toBe(expected)"> {
  readonly not: RetryMatchers<T>;
  toBe(expected: unknown): Promise<void>;
  toEqual(expected: unknown): Promise<void>;
  toContain(expected: unknown): Promise<void>;
  /** An array has an element equal to `expected` (as `toEqual` compares). */
  toContainEqual(expected: unknown): Promise<void>;
  toMatch(expected: string | RegExp): Promise<void>;
  toBeTruthy(): Promise<void>;
  toBeFalsy(): Promise<void>;
  toBeDefined(): Promise<void>;
  toBeUndefined(): Promise<void>;
  toBeNull(): Promise<void>;
  toBeInstanceOf(expected: Function): Promise<void>;
  toHaveLength(expected: number): Promise<void>;
  toBeGreaterThan(expected: number): Promise<void>;
  toBeGreaterThanOrEqual(expected: number): Promise<void>;
  toBeLessThan(expected: number): Promise<void>;
  toBeLessThanOrEqual(expected: number): Promise<void>;
}

/** `expect(locator)` matchers: they retry until the element passes. */
export interface LocatorMatchers extends NeedsMatcher<"expect(locator) checks nothing until a matcher is called: await expect(locator).toBeVisible()"> {
  readonly not: LocatorMatchers;
  /** One rendered match, in the viewport or scrolled out of it. */
  toBeVisible(options?: ExpectOptions): Promise<void>;
  /** One rendered match that intersects the viewport. */
  toBeInViewport(options?: ExpectOptions): Promise<void>;
  toBeHidden(options?: ExpectOptions): Promise<void>;
  toBeAttached(options?: ExpectOptions): Promise<void>;
  toBeEnabled(options?: ExpectOptions): Promise<void>;
  toBeDisabled(options?: ExpectOptions): Promise<void>;
  toBeEditable(options?: ExpectOptions): Promise<void>;
  /** The single match holds keyboard focus. */
  toBeFocused(options?: ExpectOptions): Promise<void>;
  /**
   * The single match is checked: a checkbox, radio or switch, or `aria-checked`.
   * Like the three below, it fails either way on an element without that state.
   */
  toBeChecked(options?: ExpectOptions): Promise<void>;
  /** `aria-selected`, or an `<option>`, is true. */
  toBeSelected(options?: ExpectOptions): Promise<void>;
  /** `aria-expanded`, or a `<summary>`'s `<details>`, is open. */
  toBeExpanded(options?: ExpectOptions): Promise<void>;
  /** `aria-pressed` is true. */
  toBePressed(options?: ExpectOptions): Promise<void>;
  /** `aria-busy` is true; an element without it is not busy. */
  toBeBusy(options?: ExpectOptions): Promise<void>;
  toHaveText(expected: string | RegExp, options?: ExpectOptions): Promise<void>;
  /** The text contains `expected` (exact substring) or matches the RegExp. */
  toContainText(expected: string | RegExp, options?: ExpectOptions): Promise<void>;
  /**
   * The single match has attribute `name`; with `value`, equal to it (or
   * matching the RegExp). `not.toHaveAttribute(name)` passes when it is absent.
   */
  toHaveAttribute(name: string, value?: string | RegExp, options?: ExpectOptions): Promise<void>;
  toHaveCount(expected: number, options?: ExpectOptions): Promise<void>;
  toHaveValue(expected: string | RegExp, options?: ExpectOptions): Promise<void>;
  /** The single match's accessible description (`aria-describedby`) equals or matches `expected`. */
  toHaveAccessibleDescription(expected: string | RegExp, options?: ExpectOptions): Promise<void>;
}

/** What `expect(promise)` gives: nothing to call. Await the promise, or poll a read. */
export interface PromiseNotAllowed {
  readonly "expect(promise)": "await the value first, or retry a read with expect.poll(() => promise)";
}

/**
 * What `expect(fn)` gives: `toThrow`, which calls it once. A function is not
 * a read to retry; that is `expect.poll(read)`.
 */
export interface FunctionMatchers extends NeedsMatcher<"expect(fn) checks nothing until a matcher is called: expect(fn).toThrow()"> {
  readonly not: FunctionMatchers;
  toThrow(expected?: unknown): void;
  readonly "expect(fn)": "a function is only called by toThrow; to retry a read until it passes, use expect.poll(read)";
}

/** The matchers `expect(subject)` gives for a subject of type `T`. */
export type ExpectResult<T> =
  0 extends 1 & T ? Matchers<any>
    : [T] extends [Locator] ? LocatorMatchers
      : [T] extends [PromiseLike<unknown>] ? PromiseNotAllowed
        : [T] extends [(...args: never[]) => unknown] ? FunctionMatchers
          : Matchers<T>;

/**
 * The one assertion entry point:
 * - `expect(locator)` retries the matcher until the element passes (await it);
 * - `expect(value)` checks once, synchronously;
 * - `expect.poll(() => read())` calls `read` until the matcher passes (await it).
 * Retries end at `timeout` (default 5000 ms), clamped to the test's
 * remaining budget; locators and `poll` need a running test.
 */
export interface Expect {
  <T>(subject: T): ExpectResult<T>;
  <T>(subject: T, message: string): ExpectResult<T>;
  poll<T>(read: () => T | Promise<T>, options?: ExpectOptions): RetryMatchers<Awaited<T>>;
  /**
   * Equal (in `toEqual`, `toContainEqual` and friends) to any object with
   * every key of `sample` equal; other keys are ignored.
   */
  objectContaining(sample: Record<string, unknown>): unknown;
}

export interface WaitForOptions<T = unknown> {
  /** When the value is the one to wait for. Default: it is truthy. */
  until?: (value: T) => boolean;
  /** Default: the action timeout (5000 ms), clamped to the test's remaining budget. */
  timeout?: number;
  interval?: number;
  /**
   * Whether an error thrown by `read` means "not yet". Default: retry any
   * error except `TypeError`, `ReferenceError` and `SyntaxError`, which are
   * programming mistakes and fail at once.
   */
  retryIf?: (error: unknown) => boolean;
}

export interface ArgOptions {
  /** Throw when the arg is missing. Default: true unless `default` is given. */
  required?: boolean;
  /** Value used when the arg is missing. */
  default?: string;
}

/** `t.openapi`: the contract a run loaded with `--openapi`. */
export interface OpenApiRun {
  documents: Array<{ name: string; version: string; title?: string }>;
}

/** Explicit parent for nested steps; scoped calls preserve the report tree. */
export interface StepScope {
  step<T>(name: string, body: (scope: StepScope) => T | Promise<T>): Promise<T>;
}

export interface Fixture {
  /** Guarded host drivers; use these in tests so actions are traced and stop with the fixture. */
  readonly automation: TestAutomation;
  readonly app: TestApp;
  /** One product scenario per test; replacing it replaces HTTP and Function rules together. */
  readonly scenario: TestScenarios;
  /**
   * The OpenAPI documents this run checks against (`lxdev test --openapi`),
   * or `undefined` without them. A test that only means something against a
   * contract declares it: `requires: { openapi: true }`.
   */
  readonly openapi: OpenApiRun | undefined;
  /**
   * Read one `--arg` / `--secret-arg` value. Missing, it throws naming the
   * `--arg` to pass, unless `default` is given or `required` is false.
   */
  arg(name: string, options: { required: false; default?: undefined }): string | undefined;
  arg(name: string, options?: ArgOptions): string;
  /** Top-level steps must not overlap. Nest through the callback's scope. */
  step<T>(name: string, body: (scope: StepScope) => T | Promise<T>): Promise<T>;
  reject(
    operation: () => unknown | Promise<unknown>,
    expected?: RejectExpected,
  ): Promise<unknown>;
  /**
   * Call `read` until `until` (default: truthy) accepts its value and
   * resolve to that value. A thrown error retries only when `retryIf` allows
   * it (see `WaitForOptions`); on timeout it rejects with a `TimeoutError`
   * (`E_TIMEOUT`) naming the last value or error.
   */
  waitFor<T>(read: () => T | Promise<T>, options?: WaitForOptions<Awaited<T>>): Promise<Awaited<T>>;
  defer(cleanup: () => void | Promise<void>): void;
  attach(name: string, data: unknown): Promise<void>;
  /** Screenshots compared against per-device baselines by `lxdev test --visual`. */
  readonly visual: TestVisual;
  /** Switch the Runner's simulated device by form factor, fold posture and orientation. */
  readonly device: TestDevice;
  /** Tilt, turn and shake the phone for its sensors, in the Runner too. It ends with the test. */
  readonly sensors: SensorDriver;
  /**
   * Stop this test and report it `skipped` with `reason`, for a precondition
   * only knowable at run time. Throws; deferred cleanup still runs. Call it
   * from the body or `beforeEach`; it rejects during cleanup.
   */
  skip(reason: string): never;
  /**
   * Stop this spec and report it `xfail` with `reason`, for a failure only
   * knowable at run time (a budget a debug build cannot meet). Throws; deferred
   * cleanup still runs.
   */
  fail(reason: string): never;
}

export type DevicePreset = "phone" | "fold" | "trifold" | "pad" | "desktop";
export type DevicePosture = "open" | "dual" | "outer" | "tabletop";
export type DeviceOrientation = "portrait" | "landscape";

export interface DeviceSetOptions {
  /** Picks the host's device of this form factor. */
  preset?: DevicePreset;
  /** A folding device's posture; one the device lacks fails the step. */
  posture?: DevicePosture;
  orientation?: DeviceOrientation;
}

export interface TestDevice {
  set(options: DeviceSetOptions): Promise<void>;
}

/** Matchers that check once, synchronously. */
export interface Matchers<T> extends NeedsMatcher<"expect(value) checks nothing until a matcher is called: expect(value).toBe(expected)"> {
  readonly not: Matchers<T>;
  toBe(expected: unknown): void;
  toEqual(expected: unknown): void;
  toContain(expected: unknown): void;
  /** An array has an element equal to `expected` (as `toEqual` compares). */
  toContainEqual(expected: unknown): void;
  toMatch(expected: string | RegExp): void;
  toBeTruthy(): void;
  toBeFalsy(): void;
  toBeDefined(): void;
  toBeUndefined(): void;
  toBeNull(): void;
  toBeInstanceOf(expected: Function): void;
  /** A string's or array's `length`. */
  toHaveLength(expected: number): void;
  toThrow(expected?: unknown): void;
  /** Numeric ordering. Comparing anything but numbers fails the assertion. */
  toBeGreaterThan(expected: number): void;
  toBeGreaterThanOrEqual(expected: number): void;
  toBeLessThan(expected: number): void;
  toBeLessThanOrEqual(expected: number): void;
  /**
   * The value matches a schema of the run's OpenAPI documents (`lxdev test
   * --openapi`): a component schema name (`'Device'`), a `'#/…'` ref, or
   * `{ ref, document }` when several documents define it. Without
   * `--openapi` it fails saying so.
   */
  toMatchSchema(schema: string | { ref: string; document?: string }): void;
}

export interface SourceLocation {
  source: string;
  line: number;
  column: number;
}
