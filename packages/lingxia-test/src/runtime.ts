import { errorCode, matchesErrorCode } from "./deadline.js";
import { expect, setExpectScope, setStrayAssertionSink, type LoggedAssertion } from "./expect.js";
import { LiveFixture, SkipSignal, TimeoutError, XfailSignal, shootVisualPairs, toReportError } from "./fixture.js";
import { formatValue } from "./format.js";
import { attachText, bundledSources, resolveHost, warnVersionSkew, type ResolvedHost } from "./host.js";
import { captureFrames, fileStem, isUnattributed, resolveOrigin, resolveOwner, slugTitle, type StackFrame } from "./ids.js";
import { renderJUnit } from "./junit.js";
import { resetMocks } from "./mock.js";
import { createRedactor } from "./redact.js";
import { clearInline, countStatuses, renderHtml } from "./report.js";
import { coverageSummary, parseManifest } from "./coverage.js";
import { ContractError, ContractLedger, parseOpenApiControl, setActiveOpenApi } from "./openapi.js";
import { PageEventReader, describeEvent, gradePageHealth, partLate, validatePageHealthOptions, type TestWindow } from "./page-health.js";
import { matchesTags, parseTagFilter, tagSummary, validateTags } from "./tags.js";
import type { TestApi } from "./test-api.js";
import type { LingxiaTestController } from "./host-types.js";
import type {
  FailOptions,
  FileOptions,
  Fixture,
  PageFailureMatch,
  ErrorLogMatch,
  PageHealthOptions,
  RejectExpected,
  TestBody,
  TestOptions,
  TestRequirements,
  TestStart,
} from "./types.js";
import type {
  CaseRecord,
  FailurePage,
  ReportError,
  FailureRecord,
  JsonReport,
  ListedSpec,
  FailureNetworkCall,
  PageHealthSummary,
  ProtocolReport,
  RunSubject,
  SpecStatus,
  StepRecord,
  PageVisibility,
} from "./report-types.js";
import { LOCKED_FAILURE_NOTE, SCREEN_LOCKED_NOTE, VISIBILITY_PROBE_BUDGET_MS, VISIBILITY_PROBE_SCRIPT, hiddenCause, pageVisibility } from "./locator.js";
import {
  DEFAULT_TEST_TIMEOUT_MS,
  FORENSICS_BUDGET_MS,
  MAX_DEFER_BUDGET_MS,
  OWED_FRAMES_BUDGET_MS,
  PACKAGE_NAME,
  VERSION,
  WEDGED_DEFER_BUDGET_MS,
  SYSTEM_DIALOG_CLEANUP_BUDGET_MS,
} from "./version.js";
import type { HostRunAutomation, LxAppDriver, ScenarioCall } from "@lingxia/logic/automation";
import { cancelTimersOf, describePending, installPendingTracker, pendingOf, restoreRawAuthority, revokeGrant, revokeRawAuthority, runnerClearTimeout, runnerSetTimeout, setPendingOwner, settleCallsOf, trackAutomationRoot, uninstallPendingTracker, type PendingWork } from "./pending.js";

type Annotation = "default" | "skip" | "only" | "fixme" | "fail";

function copyStepRecord(step: StepRecord): StepRecord {
  return {
    ...step,
    steps: step.steps.map(copyStepRecord),
    assertions: step.assertions.map((entry) => ({ ...entry })),
    attachments: step.attachments.map((entry) => ({ ...entry })),
    error: step.error ? { ...step.error } : undefined,
  };
}

interface RegisteredSpec {
  title: string;
  id?: string;
  covers: string[];
  /** The spec's own tags; the file's `test.configure` tags join at run start. */
  tags: string[];
  timeout: number;
  timeoutCleanup?: number;
  start?: TestStart;
  restoreProfile: boolean;
  /** `restoreProfile: { keep }`: storage key globs the rollback keeps. */
  restoreKeep?: string[];
  app?: string;
  forensics: boolean;
  reason?: string;
  /** The `skip` option: skipped with this reason. */
  skip?: string;
  /** Run inputs the spec needs; unmet, it is skipped. */
  requires: Requirements;
  expectPageFailure?: PageFailureMatch;
  pageHealth?: PageHealthOptions;
  expectErrors?: readonly ErrorLogMatch[];
  /** Page names whose first state the run holds back during this spec. */
  holdFirstState: string[];
  /**
   * The options the spec was registered with. The fields above are settled
   * from them and its file's `test.configure()` defaults when the run starts
   * (the file is only known then).
   */
  own: TestOptions;
  /** `test.fail` only: the failure the body is expected to produce. */
  expected?: RejectExpected;
  annotation: Annotation;
  body: TestBody;
  frames: StackFrame[];
  origin?: { file: string; line: number };
  /**
   * 1-based position among the specs of the same file that need a generated
   * id (no `id`, no ASCII slug). Assigned when the run starts: the file is
   * only known once the bundle's source map is installed.
   */
  indexInFile?: number;
  /** A generated id that another test already holds, made unique by its file. */
  collisionId?: string;
}

interface Hook {
  frames: StackFrame[];
  fn: TestBody;
}

/** A `test.configure()` call, scoped to its file like a hook. */
interface FileConfig {
  frames: StackFrame[];
  options: FileOptions;
}

const specs: RegisteredSpec[] = [];
const hooks: Hook[] = [];
const afterHooks: Hook[] = [];
const resetHooks: Hook[] = [];
/** Why a companion does not reset its mock handlers, said once per run. */
const mockResetReasons = new Set<string>();
const fileConfigs: FileConfig[] = [];
let forceRelaunchNext = false;
let trackSurface = false;

/**
 * Measure this run against the whole public `lx` surface, not just the tags
 * the suite declares. For a conformance suite — one that intends to cover
 * every published capability — call this once from the entry. An ordinary
 * lxapp should not: it would read as failing to cover an API it never claimed.
 */
function trackPublicSurface(): void {
  trackSurface = true;
}

/** File skips a suite declares for this run: the name reports print, the reason, and how it matches a source. */
const fileSkips = new Map<string, { reason: string; matches: (source: string) => boolean }>();
/** Skipped files the bundle carries that registered no spec this run. */
let skipUnused: string[] = [];

/**
 * Skip every spec of the named files, with the reason, in this run: for a
 * suite shared by several apps, the files one of them cannot run. Names are
 * source names as reports print them (`../other/lxapp/tests/pages/x.test.ts`).
 * A name that registers no spec, or that the run does not carry, is a
 * warning listed as `skipUnused` in the report; keep the list current with a
 * commit-time check.
 *
 * With `root`, names are relative to that directory, given by its trailing path segments
 * (`lingxia-test/showcase`, or several for each place a package can sit): a source matches wherever
 * that directory resolved, so a symlinked or installed package skips the same files.
 */
function skipTestFiles(skips: Record<string, string>, options: { root?: string | string[] } = {}): void {
  const slash = (path: string) => path.split("\\").join("/");
  const roots = (options.root === undefined ? [] : Array.isArray(options.root) ? options.root : [options.root])
    .map((root) => slash(root).replace(/^\/+|\/+$/g, ""));
  if (roots.some((root) => root.length === 0 || root.split("/").includes(".."))) {
    throw new TypeError("skipTestFiles: root names a directory by its trailing segments, without ..");
  }
  for (const [file, reason] of Object.entries(skips)) {
    if (typeof reason !== "string" || reason.trim().length === 0) {
      throw new TypeError(`skipTestFiles: ${file} needs a reason`);
    }
    const name = slash(file);
    const tails = roots.map((root) => `${root}/${name}`);
    fileSkips.set(roots.length ? `${roots[0]}/${name}` : name, {
      reason: reason.trim(),
      matches: roots.length
        ? (source) => tails.some((tail) => source === tail || source.endsWith(`/${tail}`))
        : (source) => source === name,
    });
  }
}

function parseArgs(
  optionsOrBody: TestOptions | TestBody,
  maybeBody?: TestBody,
): { options: TestOptions; body: TestBody } {
  if (typeof optionsOrBody === "function") {
    return { options: {}, body: optionsOrBody };
  }
  if (typeof maybeBody !== "function") {
    throw new TypeError("test() requires a function body");
  }
  return { options: optionsOrBody, body: maybeBody };
}

/** `restoreProfile: { keep }` → the keep globs; `true`/absent → none. */
function restoreProfileKeep(option: TestOptions["restoreProfile"]): string[] | undefined {
  if (option === undefined || typeof option === "boolean") return undefined;
  const keep = option && typeof option === "object" ? (option as { keep?: unknown }).keep : undefined;
  if (!Array.isArray(keep) || keep.some((glob) => typeof glob !== "string" || glob.length === 0)) {
    throw new TypeError("restoreProfile must be true or { keep: string[] } of non-empty storage key globs");
  }
  return [...keep];
}

const GESTURE_INPUTS = ["touch", "mouse", "trackpad"];

const HOST_CAPABILITIES = ["chrome", "refreshIndicator", "hostInput"] as const;
type HostCapabilityKey = typeof HOST_CAPABILITIES[number];
const CAPABILITY_NEEDS: Record<HostCapabilityKey, string> = {
  chrome: "readable host chrome",
  refreshIndicator: "a readable pull-to-refresh indicator",
  hostInput: "input that reaches the host's own views",
};

const POINTERS = ["fine", "coarse"];

function validateRequires(requires: unknown, where: string): Requirements {
  if (requires === undefined) return { args: [], openapi: false, input: [], capabilities: [], pointer: undefined, systemDialogs: false };
  if (!requires || typeof requires !== "object") throw new TypeError(`${where} requires must be an object`);
  const { args, openapi, input, pointer, systemDialogs } = requires as TestRequirements;
  for (const key of HOST_CAPABILITIES) {
    const value = (requires as TestRequirements)[key];
    if (value !== undefined && typeof value !== "boolean") throw new TypeError(`${where} requires.${key} must be a boolean`);
  }
  const capabilities = HOST_CAPABILITIES.filter((key) => (requires as TestRequirements)[key] === true);
  if (args !== undefined && (!Array.isArray(args) || args.some((key) => typeof key !== "string" || key.length === 0))) {
    throw new TypeError(`${where} requires.args must be an array of non-empty --arg keys`);
  }
  if (openapi !== undefined && typeof openapi !== "boolean") throw new TypeError(`${where} requires.openapi must be a boolean`);
  if (input !== undefined && (!Array.isArray(input) || input.some((kind) => !GESTURE_INPUTS.includes(kind)))) {
    throw new TypeError(`${where} requires.input must be an array of ${GESTURE_INPUTS.join(" | ")}`);
  }
  if (pointer !== undefined && !POINTERS.includes(pointer)) throw new TypeError(`${where} requires.pointer must be ${POINTERS.join(" | ")}`);
  if (systemDialogs !== undefined && typeof systemDialogs !== "boolean") throw new TypeError(`${where} requires.systemDialogs must be a boolean`);
  return { args: [...new Set(args ?? [])], openapi: openapi === true, input: [...new Set(input ?? [])], capabilities, pointer, systemDialogs: systemDialogs === true };
}

/** Checks what `test()` and `test.configure()` accept alike; throws on the first problem. */
function validateOptions(options: FileOptions, where: string): void {
  restoreProfileKeep(options.restoreProfile);
  const start = options.start;
  if (start !== undefined) {
    if (!start || typeof start !== "object" || typeof start.page !== "string" || start.page.length === 0) {
      throw new TypeError(`${where} start must be { page, params? } with a configured page name`);
    }
    if (start.params !== undefined && (!start.params || typeof start.params !== "object" || Array.isArray(start.params))) {
      throw new TypeError(`${where} start.params must be an object`);
    }
  }
  for (const [name, value] of Object.entries({ timeout: options.timeout, timeoutCleanup: options.timeoutCleanup })) {
    if (value !== undefined && (!Number.isFinite(value) || value <= 0)) throw new TypeError(`${where} ${name} must be a positive finite number`);
  }
  if (options.skip !== undefined && (typeof options.skip !== "string" || options.skip.trim().length === 0)) {
    throw new TypeError(`${where} skip must be a non-empty reason, or undefined to run`);
  }
  validateTags(options.tags, where);
  validateRequires(options.requires, where);
  validatePageHealthOptions(options.expectPageFailure, options.pageHealth, options.expectErrors, where);
  heldPages(options.holdFirstState, where);
  if (options.covers !== undefined && (!Array.isArray(options.covers) || options.covers.some((id) => typeof id !== "string"))) {
    throw new TypeError(`${where} covers must be an array of strings`);
  }
}

/**
 * The spec's settings: its own options over its file's `test.configure()`
 * defaults. `tags`, `covers` and `requires` add to the file's.
 */
function settle(item: RegisteredSpec, file: FileOptions | undefined): void {
  const own = item.own;
  const pick = <K extends keyof FileOptions>(key: K): FileOptions[K] => own[key] !== undefined ? own[key] : file?.[key];
  const restoreProfile = pick("restoreProfile");
  const restoreKeep = restoreProfileKeep(restoreProfile);
  const fileRequires = validateRequires(file?.requires, "test.configure()");
  const ownRequires = validateRequires(own.requires, `test ${JSON.stringify(item.title)}`);
  item.covers = [...new Set([...(file?.covers ?? []), ...(own.covers ?? [])])];
  item.tags = [...new Set([...validateTags(file?.tags, "test.configure()"), ...validateTags(own.tags, `test ${JSON.stringify(item.title)}`)])];
  item.timeout = pick("timeout") ?? DEFAULT_TEST_TIMEOUT_MS;
  item.timeoutCleanup = pick("timeoutCleanup");
  item.start = pick("start");
  item.restoreProfile = restoreProfile === true || restoreKeep !== undefined;
  item.restoreKeep = restoreKeep;
  item.app = pick("app");
  item.forensics = pick("forensics") !== false;
  item.skip = pick("skip");
  item.reason = item.skip ?? pick("reason");
  item.expectPageFailure = pick("expectPageFailure");
  item.pageHealth = pick("pageHealth");
  item.expectErrors = pick("expectErrors");
  item.holdFirstState = heldPages(pick("holdFirstState"), `test ${JSON.stringify(item.title)}`);
  item.requires = {
    args: [...new Set([...fileRequires.args, ...ownRequires.args])],
    openapi: fileRequires.openapi || ownRequires.openapi,
    input: [...new Set([...fileRequires.input, ...ownRequires.input])],
    capabilities: [...new Set([...fileRequires.capabilities, ...ownRequires.capabilities])],
    pointer: ownRequires.pointer ?? fileRequires.pointer,
    systemDialogs: fileRequires.systemDialogs || ownRequires.systemDialogs,
  };
}

/** `holdFirstState` as a list of page names; throws on anything else. */
function heldPages(value: string | readonly string[] | undefined, where: string): string[] {
  if (value === undefined) return [];
  const pages = typeof value === "string" ? [value] : Array.isArray(value) ? [...value] : undefined;
  if (!pages || pages.some((page) => typeof page !== "string" || page.length === 0)) {
    throw new TypeError(`${where} holdFirstState must be a page name or a list of them`);
  }
  return pages;
}

/** `test.skip`, `test.fixme`, or the `skip` option: registered, never run. */
function notRun(item: RegisteredSpec): boolean {
  return item.annotation === "skip" || item.annotation === "fixme" || item.skip !== undefined;
}

/** Why the run cannot give the spec what it `requires`, or `undefined`. */
function unmetRequirements(
  item: RegisteredSpec,
  args: Readonly<Record<string, string | undefined>>,
  openapi: boolean,
  inputs: readonly string[],
  capabilities: readonly string[],
  pointer: string | undefined,
): string | undefined {
  const missing = item.requires.args.filter((key) => args[key] === undefined);
  const needs: string[] = [];
  if (missing.length > 0) {
    needs.push(missing.map((key) => `--arg ${key}=<value>`).join(", ") + " (or --secret-arg)");
  }
  if (item.requires.openapi && !openapi) needs.push("--openapi <document>");
  if (item.requires.input.length > 0 && !item.requires.input.some((kind) => inputs.includes(kind))) {
    needs.push(`${item.requires.input.join(" or ")} input (this host has ${inputs.length > 0 ? inputs.join(", ") : "no gesture input"})`);
  }
  const lacking = item.requires.capabilities.filter((key) => !capabilities.includes(key));
  if (lacking.length > 0) {
    needs.push(`${lacking.map((key) => CAPABILITY_NEEDS[key]).join(" and ")} (this host has ${capabilities.length > 0 ? capabilities.join(", ") : "no host capabilities"})`);
  }
  if (item.requires.pointer !== undefined && pointer === undefined) return "Not run: this host does not report its pointer.";
  if (item.requires.pointer !== undefined && pointer !== item.requires.pointer) {
    needs.push(`a ${item.requires.pointer} pointer (this host's is ${pointer})`);
  }
  return needs.length === 0 ? undefined : `Not run: requires ${needs.join(" and ")}.`;
}

function register(annotation: Annotation, title: string, optionsOrBody: TestOptions | TestBody, maybeBody?: TestBody): void {
  if (typeof title !== "string" || title.length === 0) {
    throw new TypeError("test() requires a non-empty title");
  }
  const { options, body } = parseArgs(optionsOrBody, maybeBody);
  const expected = (options as FailOptions).expected;
  if (expected !== undefined) {
    if (annotation !== "fail") throw new TypeError("`expected` is only meaningful for test.fail()");
    if (!expected || typeof expected !== "object") throw new TypeError("test.fail `expected` must be an object");
    if (expected.code === undefined && expected.message === undefined) {
      throw new TypeError("test.fail `expected` needs a code or a message");
    }
  }
  validateOptions(options, `test ${JSON.stringify(title)}`);
  // The bundle map is installed after the modules run, so keep the raw frames;
  // the authored file is only knowable once the run starts. `frames[0]` is a
  // frame inside this package, identical for every caller, so it can order
  // registrations but must never stand in for identity.
  const frames = captureFrames();
  const item: RegisteredSpec = {
    title,
    id: options.id,
    covers: [],
    tags: [],
    timeout: DEFAULT_TEST_TIMEOUT_MS,
    restoreProfile: false,
    forensics: true,
    requires: { args: [], openapi: false, input: [], capabilities: [], pointer: undefined, systemDialogs: false },
    holdFirstState: [],
    own: { ...options },
    expected,
    annotation,
    body,
    frames,
  };
  // Settled again at run start, with the file's defaults.
  settle(item, undefined);
  specs.push(item);
}

const test: TestApi = Object.assign(
  function testFn(title: string, optionsOrBody: TestOptions | TestBody, maybeBody?: TestBody): void {
    register("default", title, optionsOrBody, maybeBody);
  },
  {
    skip(title: string, optionsOrBody?: TestOptions | TestBody, maybeBody?: TestBody): void {
      const body = typeof optionsOrBody === "function" ? optionsOrBody : maybeBody ?? (async () => {});
      const options = typeof optionsOrBody === "function" || optionsOrBody === undefined ? {} : optionsOrBody;
      register("skip", title, options, body);
    },
    only(title: string, optionsOrBody: TestOptions | TestBody, maybeBody?: TestBody): void {
      register("only", title, optionsOrBody, maybeBody);
    },
    fixme(title: string, optionsOrBody?: TestOptions | TestBody, maybeBody?: TestBody): void {
      const body = typeof optionsOrBody === "function" ? optionsOrBody : maybeBody ?? (async () => {});
      const options = typeof optionsOrBody === "function" || optionsOrBody === undefined ? {} : optionsOrBody;
      register("fixme", title, options, body);
    },
    fail(title: string, optionsOrBody: FailOptions | TestBody, maybeBody?: TestBody): void {
      register("fail", title, optionsOrBody, maybeBody);
    },
    reset(fn: TestBody): void {
      if (typeof fn !== "function") throw new TypeError("test.reset() requires a function");
      resetHooks.push({ frames: captureFrames(), fn });
    },
    afterEach(fn: TestBody): void {
      if (typeof fn !== "function") throw new TypeError("test.afterEach() requires a function");
      afterHooks.push({ frames: captureFrames(), fn });
    },
    beforeEach(fn: TestBody): void {
      if (typeof fn !== "function") throw new TypeError("test.beforeEach() requires a function");
      hooks.push({ frames: captureFrames(), fn });
    },
    configure(options: FileOptions): void {
      if (!options || typeof options !== "object") throw new TypeError("test.configure() requires an options object");
      if ((options as TestOptions).id !== undefined) throw new TypeError("test.configure() cannot set `id`: ids are per test");
      validateOptions(options, "test.configure()");
      fileConfigs.push({ frames: captureFrames(), options: { ...options } });
    },
  },
);

/** Two `test.configure()` calls of one file: later keys win; lists add up. */
function mergeFileOptions(previous: FileOptions | undefined, next: FileOptions): FileOptions {
  if (!previous) return { ...next };
  const merged: FileOptions = { ...previous, ...Object.fromEntries(Object.entries(next).filter(([, value]) => value !== undefined)) };
  merged.tags = [...new Set([...(previous.tags ?? []), ...(next.tags ?? [])])];
  merged.covers = [...new Set([...(previous.covers ?? []), ...(next.covers ?? [])])];
  merged.requires = {
    ...previous.requires,
    ...next.requires,
    args: [...new Set([...(previous.requires?.args ?? []), ...(next.requires?.args ?? [])])],
    openapi: previous.requires?.openapi === true || next.requires?.openapi === true,
    input: [...new Set([...(previous.requires?.input ?? []), ...(next.requires?.input ?? [])])],
    systemDialogs: previous.requires?.systemDialogs === true || next.requires?.systemDialogs === true,
  };
  return merged;
}

function sourceOf(item: RegisteredSpec): { file: string; line: number } {
  if (item.origin) return item.origin;
  const { file, line } = resolveOrigin(item.frames);
  return { file, line };
}

/**
 * Every spec, `test.configure()` and hook must resolve to the file that
 * registered it: a file-less spec loses its file's tags and hooks without a
 * word, so the run stops and names what it could not place.
 */
function assertAttributed(): void {
  const lost: string[] = [];
  for (const item of specs) {
    const origin = resolveOrigin(item.frames);
    item.origin = { file: origin.file, line: origin.line };
    if (isUnattributed(origin.file)) lost.push(`test ${JSON.stringify(item.title)} (${origin.file}:${origin.line})`);
  }
  const specFiles = new Set(specs.map((item) => sourceOf(item).file));
  for (const [kind, list] of [["configure", fileConfigs], ["beforeEach", hooks], ["afterEach", afterHooks], ["reset", resetHooks]] as const) {
    for (const entry of list as ReadonlyArray<{ frames: StackFrame[] }>) {
      const owner = resolveOwner(entry.frames, specFiles);
      if (isUnattributed(owner.file)) lost.push(`test.${kind}() (${owner.file}:${owner.line})`);
    }
  }
  if (lost.length === 0) return;
  const shown = lost.slice(0, 10).join(", ") + (lost.length > 10 ? `, and ${lost.length - 10} more` : "");
  throw new Error(`Cannot tell which file registered ${shown}: the bundle source map has no position for the call. ` +
    "Its file's tags and hooks would not apply, so the run stops. Please report this with the test file and the lxdev version.");
}

function needsGeneratedId(item: RegisteredSpec): boolean {
  return !(item.id && item.id.length > 0) && slugTitle(item.title) === undefined;
}

/**
 * Number the specs that need a generated id, per file and in registration
 * order, so adding a spec to one file never renames a spec in another.
 */
function assignFileIndexes(): void {
  const counts = new Map<string, number>();
  for (const item of specs) {
    if (!needsGeneratedId(item)) continue;
    const file = sourceOf(item).file;
    const next = (counts.get(file) ?? 0) + 1;
    counts.set(file, next);
    item.indexInFile = next;
  }
}

function resolvedId(item: RegisteredSpec): string {
  if (item.id && item.id.length > 0) return item.id;
  if (item.collisionId) return item.collisionId;
  const slug = slugTitle(item.title);
  if (slug) return slug;
  if (item.indexInFile === undefined) assignFileIndexes();
  return `${fileStem(sourceOf(item).file)}-${item.indexInFile}`;
}

/** Report group: the authored file path, trimmed to the project-relative part. */
function suiteOf(file: string): string {
  const normalized = file.replace(/\\/g, "/").replace(/^lxdev-test:\/\//, "");
  const trimmed = normalized.replace(/^\.\//, "");
  const cut = trimmed.lastIndexOf("/tests/");
  return cut >= 0 ? trimmed.slice(cut + 1) : trimmed;
}

/**
 * During a run, the host's own `lx.automation`: the global is replaced with
 * one that hands spec code `rawAutomation()`'s fenced root, so a spec cannot
 * reach around its grant through the global.
 */
let hostAutomation: { lx: { automation: () => HostRunAutomation }; automation: () => HostRunAutomation } | undefined;

function fenceGlobalAutomation(): void {
  const lx = (globalThis as { lx?: { automation?: () => HostRunAutomation } }).lx;
  if (hostAutomation || !lx || typeof lx.automation !== "function") return;
  const automation = lx.automation;
  hostAutomation = { lx: lx as { automation: () => HostRunAutomation }, automation };
  try {
    lx.automation = () => trackAutomationRoot(automation.call(lx));
  } catch {
    hostAutomation = undefined;
  }
}

function unfenceGlobalAutomation(): void {
  if (!hostAutomation) return;
  try { hostAutomation.lx.automation = hostAutomation.automation; } catch { /* the context is going away */ }
  hostAutomation = undefined;
}

interface Requirements { args: string[]; openapi: boolean; input: string[]; capabilities: HostCapabilityKey[]; pointer: TestRequirements["pointer"]; systemDialogs: boolean }

/** What this host's gestures can imitate. */
function gestureInputs(): readonly string[] {
  try {
    return pinApp().page.gesture.inputs();
  } catch {
    return [];
  }
}

/** Host automation beyond page gestures (`chrome`, `refreshIndicator`, `hostInput`). */
function hostCapabilities(): readonly string[] {
  try {
    return pinApp().page.gesture.capabilities();
  } catch {
    return [];
  }
}

/**
 * Whether a locked screen stops the run before a test: always where pages do not work behind
 * one, else only on a WebView page. A page that cannot be read leaves the verdict to the test.
 */
async function lockStops(host: ResolvedHost, appId?: string): Promise<boolean> {
  if (!host.runsWhileLocked) return true;
  try {
    await pinApp(appId).page.uiFrame();
    return false;
  } catch (error) {
    return errorCode(error) === "E_NOT_SUPPORTED";
  }
}

/** The current page's pointer environment from its frame report; `undefined` on a host or page that reports none. */
async function pagePointer(): Promise<TestRequirements["pointer"]> {
  try {
    return (await pinApp().page.uiFrame()).pointer ?? undefined;
  } catch {
    return undefined;
  }
}

function automationRoot(): HostRunAutomation {
  if (hostAutomation) return hostAutomation.automation.call(hostAutomation.lx);
  // The host injects the root as `lx.automation()` in the test context; that
  // binding is the transport, not a typed global of the test program, so a
  // spec that type-checks app Logic sees one meaning of `lx`: the app's.
  const lx = (globalThis as { lx?: { automation?: () => HostRunAutomation } }).lx;
  if (!lx || typeof lx.automation !== "function") {
    throw new Error("The automation root is not available: rawAutomation() runs only inside an lxdev test run");
  }
  return lx.automation();
}

/**
 * The untraced automation root of this run, with host authority. Tests drive
 * the app through `t.app` / `t.automation`, which trace every call and stop
 * with the test; use this only where no fixture exists (a setup file that
 * waits for the app before the first test) or to reach the raw driver, e.g.
 * `rawAutomation().lxapp().eval({ script })`.
 */
export function rawAutomation(): HostRunAutomation {
  // Refuses once the run has revoked spec code's automation access.
  return trackAutomationRoot(automationRoot());
}

function pinApp(appId?: string): LxAppDriver {
  const automation = automationRoot();
  return appId ? automation.lxapp(appId) : automation.lxapp();
}

/** How long a closing app under test gets to finish closing before it is reopened. */
const REOPEN_CLOSING_WAIT_MS = 5_000;

/**
 * Reopen the app under test when it is no longer running, and wait for its
 * home page. Resolves `undefined` when it was running (or cannot be told);
 * otherwise what happened, with the error if reopening failed.
 */
async function reopenAppUnderTest(appId: string | undefined): Promise<{ appId: string; error?: string } | undefined> {
  if (!appId) return undefined;
  let root: HostRunAutomation;
  try { root = automationRoot(); } catch { return undefined; }
  const status = async () => {
    const apps = await root.lxapps.list();
    return apps.find((app) => app.appId === appId)?.status;
  };
  try {
    let current = await status();
    const deadline = Date.now() + REOPEN_CLOSING_WAIT_MS;
    while (current === "closing" && Date.now() < deadline) {
      await new Promise<void>((resolve) => { runnerSetTimeout(resolve, 100); });
      current = await status();
    }
    if (current === "opened" || current === "opening" || current === "restarting") return undefined;
  } catch {
    // A host without `lxapps` cannot say; leave the app alone.
    return undefined;
  }
  try {
    await root.lxapps.open({ appId });
    await relaunchHome(root.lxapp(appId));
    return { appId };
  } catch (error) {
    return { appId, error: String((error as Error)?.message ?? error) };
  }
}

/** How long recovering the app under test may take before the run stops. */
const RECOVERY_BUDGET_MS = 20_000;
const RECOVER_COMMAND = "lxdev app restart";

/**
 * After a spec left work pending: the same recovery a spec start and the run
 * start use — reopen the app if it is closed, then relaunch its home page.
 * Resolves `undefined` when the app is back, otherwise why it is not.
 */
async function recoverAppUnderTest(appId: string | undefined): Promise<string | undefined> {
  const reopened = await reopenAppUnderTest(appId);
  if (reopened?.error) return reopened.error;
  try {
    await within(relaunchHome(pinApp(appId)), RECOVERY_BUDGET_MS,
      `relaunching the home page did not finish within ${RECOVERY_BUDGET_MS}ms`);
    return undefined;
  } catch (error) {
    return String((error as Error)?.message ?? error);
  }
}

/**
 * Bring the app a spec drives (the one it names, else the run's subject) in
 * front when another lxapp covers it: its pages are never shown, so a start
 * there would wait out its timeout. Resolves the
 * lxapp it was brought over, or `undefined` when nothing moved.
 */
async function bringForward(appId: string): Promise<string | undefined> {
  let root: HostRunAutomation;
  try { root = automationRoot(); } catch { return undefined; }
  let front: string | undefined;
  try { front = (await root.lxapps.current()).appId; } catch { return undefined; }
  if (!front || front === appId) return undefined;
  await root.lxapps.open({ appId });
  return front;
}

/** The host's lxapps and their status, or `undefined` when it cannot list them. */
async function runningApps(): Promise<{ appId: string; status: string }[] | undefined> {
  try {
    const apps = await automationRoot().lxapps.list();
    return Array.isArray(apps) ? apps : undefined;
  } catch {
    return undefined;
  }
}

/**
 * The lxapps specs name that were not running when the run began. One stays
 * only for the specs that name it: on a desktop it would stay a second main,
 * and a spec after it would find it in front. `undefined` when the host cannot
 * list its lxapps.
 */
async function visitingApps(specs: RegisteredSpec[], subject: string | undefined): Promise<Set<string> | undefined> {
  const running = await runningApps();
  if (!running) return undefined;
  const atStart = new Set(running.filter((app) => app.status !== "closed").map((app) => app.appId));
  return new Set(specs.map((spec) => spec.app).filter((app): app is string => !!app && app !== subject && !atStart.has(app)));
}

/** Close the visiting lxapps other than `keep` that are open now; resolves the ones closed. */
async function closeVisitors(visiting: Set<string> | undefined, keep: string | undefined): Promise<string[]> {
  if (!visiting?.size) return [];
  const running = await runningApps();
  if (!running) return [];
  const root = automationRoot();
  const closed: string[] = [];
  for (const app of running) {
    if (app.appId === keep || !visiting.has(app.appId) || app.status === "closed" || app.status === "closing") continue;
    try {
      await root.lxapps.close({ app: app.appId });
      closed.push(app.appId);
    } catch {
      // One that will not close is covered: the spec's own app is brought forward next.
    }
  }
  return closed;
}

/** A spec's start page waits inside the spec's own budget, at most this, past the driver's
 * 15 s: a software renderer draws a heavy page's first frame later than that. */
const START_READY_TIMEOUT_MS = 45_000;

/**
 * Wait out the reads a relaunched app starts on its own (its home's), so they
 * land before the spec installs routes they were never meant to meet: a read
 * still on the wire then is answered by the real server, and a page the spec
 * opens next may share it. Bounded; a host without `network.idle` is not
 * waited for. Resolves what was still running, or `undefined` when quiet.
 */
async function settleNetwork(app: LxAppDriver, timeoutMs: number): Promise<string | undefined> {
  // An older host has no `idle`, a test host maybe no `network` at all.
  if (typeof (app.network as Partial<typeof app.network> | undefined)?.idle !== "function") return undefined;
  let result;
  try {
    result = await app.network.idle({ timeoutMs });
  } catch (error) {
    if ((error as { code?: unknown })?.code === "E_NOT_SUPPORTED") return undefined;
    return `could not wait for the relaunched app's reads: ${String((error as Error)?.message ?? error)}`;
  }
  if (result.idle) return undefined;
  const named = result.pending.slice(0, 5).map((call) => `${call.method} ${call.url} (${call.ageMs} ms)`);
  return `the relaunched app still had reads on the wire after ${result.waitedMs} ms; the spec's routes may miss them: ${named.join(", ")}`;
}

/** How long a relaunched app's own start-up reads may take before the spec runs anyway. */
const SETTLE_NETWORK_MS = 10_000;

/** Relaunch on the spec's `start` page, or the app's home page. */
async function relaunchHome(app: LxAppDriver, start?: TestStart, timeoutMs?: number): Promise<void> {
  const page = start?.page ?? (await app.pages())[0]?.name ?? "home";
  try {
    await app.nav.reset({ page, ...(start?.params ? { params: start.params } : {}) }, { waitUntil: "ready", ...(timeoutMs ? { timeoutMs } : {}) });
  } catch (error) {
    // The home page may hand off to another page itself (a gate, a login
    // redirect); that is the app's own start, not a failed relaunch.
    if (/was disposed before runtime became ready/.test(String((error as Error)?.message ?? error))) return;
    // A start page on its recovery panel has landed: page health grades the failure.
    if ((error as { code?: unknown })?.code === "E_PAGE_FAILED") return;
    throw error;
  }
}

/**
 * Controls that carry file contents: the report names the files
 * (`openapiFiles`, `coversManifestFile`) instead of repeating them.
 */
const PAYLOAD_CONTROL_KEYS = ["openapi", "coversManifest"];

/** One planned execution: a spec, and which of its `--repeat-each` runs. */
interface Planned {
  item: RegisteredSpec;
  /** 1-based; always 1 without `--repeat-each`. */
  repeat: number;
}

/**
 * The run budget lxdev asked for: a fixed `budgetMs`, or scaled to the
 * planned executions — `max(budgetMinMs, planned × budgetPerSpecMs)`, capped
 * at `budgetMaxMs`. `undefined` when neither was sent: the host's own
 * deadline is the only budget.
 */
export function runBudget(control: Record<string, string>, planned: number): { ms: number; auto: boolean } | undefined {
  const fixed = Number(control.budgetMs);
  if (control.budgetMs !== undefined && Number.isFinite(fixed) && fixed > 0) return { ms: fixed, auto: false };
  const perSpec = Number(control.budgetPerSpecMs);
  if (control.budgetPerSpecMs === undefined || !Number.isFinite(perSpec) || perSpec <= 0) return undefined;
  const min = Number(control.budgetMinMs ?? 0);
  const max = Number(control.budgetMaxMs ?? Number.POSITIVE_INFINITY);
  const scaled = Math.max(Number.isFinite(min) ? min : 0, planned * perSpec);
  return { ms: Math.min(scaled, Number.isFinite(max) && max > 0 ? max : scaled), auto: true };
}

/** Seeded Fisher–Yates (mulberry32), so a printed seed reproduces the order. */
export function shuffleWithSeed<T>(items: readonly T[], seed: number): T[] {
  let state = seed >>> 0;
  const next = () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let t = state;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
  const out = [...items];
  for (let i = out.length - 1; i > 0; i -= 1) {
    const j = Math.floor(next() * (i + 1));
    [out[i], out[j]] = [out[j]!, out[i]!];
  }
  return out;
}

/** `secretArgs` is a JSON list of `--secret-arg` keys. */
function secretKeys(listed: string | undefined): string[] {
  if (!listed) return [];
  let parsed: unknown;
  try {
    parsed = JSON.parse(listed);
  } catch {
    throw new Error(`the host's secretArgs control is not a JSON list: ${JSON.stringify(listed)}`);
  }
  if (!Array.isArray(parsed)) {
    throw new Error(`the host's secretArgs control is not a JSON list: ${JSON.stringify(listed)}`);
  }
  return parsed.filter((key): key is string => typeof key === "string");
}

/** Run the selected specs. */
function run(): Promise<ProtocolReport> {
  return runSpecs(false);
}

/** `lxdev test list`: the selected specs, in `listed`; nothing runs. */
function list(): Promise<ProtocolReport> {
  return runSpecs(true);
}

async function runSpecs(listOnly: boolean): Promise<ProtocolReport> {
  warnVersionSkew();
  const rawHost = resolveHost();
  const { args, control } = rawHost;
  // Secret args reach the spec through `t.arg()` but never an event or report.
  const redact = createRedactor(args, secretKeys(control.secretArgs));
  const host: ResolvedHost = {
    ...rawHost,
    args,
    emit: (event) => rawHost.emit(redact.deep(event)),
  };
  const started = Date.now();
  clearInline();
  contractSeq = 0;
  pageEvents.reset();
  const pageOutside: PageHealthSummary["outside"] = [];
  const pageLate: PageHealthSummary["late"] = [];
  // Every copy of a test's record, so that a late note is in whichever the report shows.
  type WindowOwner = { name: string; health: PageHealthOptions | undefined; records: CaseRecord[] };
  const pageWindows: TestWindow<WindowOwner>[] = [];
  const noteLateGaps = async (late: ReturnType<typeof partLate<WindowOwner>>["late"]) => {
    for (const { owner, event } of late) {
      const graded = gradePageHealth({ events: [event], dropped: 0 }, undefined, owner.health).record;
      const noted = { ...graded.events[0]!, late: true as const };
      for (const record of owner.records) {
        record.page_health = { ...(record.page_health ?? graded), events: [...(record.page_health?.events ?? []), noted] };
      }
      if (noted.opted_out) continue;
      pageLate.push({ test: owner.name, event: noted });
      await host.emit({ type: "diagnostic", phase: "page_health", level: "warn",
        message: `A frame asked for in "${owner.name}" came ${event.gapMs} ms later, after it had ended. Noted there; no test fails.\n  ${describeEvent(event)}` });
    }
  };
  // Page events outside any test fail the run, naming the test before them.
  const notePageEventsOutside = async (after: string | undefined, before: string) => {
    let read;
    try { read = await pageEvents.read(automationRoot); }
    catch (readError) {
      await host.emit({ type: "diagnostic", phase: "page_health", level: "warn",
        message: `Page events could not be read ${before}: ${readError instanceof Error ? readError.message : String(readError)}` });
      return;
    }
    if (!read) return;
    const parts = partLate(read.events, pageWindows);
    await noteLateGaps(parts.late);
    read = { ...read, events: parts.rest };
    if (read.events.length === 0 && read.dropped === 0) return;
    // Ignore frame_gap events buffered during a dev rebuild before the first test runs.
    const events = after === undefined
      ? read.events.filter((event) => event.kind !== "frame_gap")
      : read.events;
    if (events.length === 0 && read.dropped === 0) return;
    const graded = gradePageHealth({ ...read, events }, undefined, undefined).record;
    for (const event of graded.events) pageOutside.push({ ...(after !== undefined ? { after } : {}), event });
    const where = after !== undefined ? `after "${after}" finished, ${before}` : before;
    const list = (picked: typeof graded.events) => {
      const lines = picked.slice(0, 5).map((event) => `  ${describeEvent(event)}`);
      if (picked.length > 5) lines.push(`  …and ${picked.length - 5} more`);
      return lines;
    };
    // An error no test owns belongs to no case, so it fails the run: nothing could declare it.
    const errors = graded.events.filter((event) => event.kind === "error_log");
    if (errors.length > 0) {
      await host.emit({ type: "diagnostic", phase: "error_log",
        message: `The host logged ${errors.length === 1 ? "an error" : `${errors.length} errors`} ${where}; the run cannot pass:\n${list(errors).join("\n")}` });
    }
    const failures = graded.events.filter((event) => event.kind !== "error_log");
    if (failures.length === 0 && graded.dropped === 0) return;
    const lines = list(failures);
    if (graded.dropped > 0) lines.push(`  ${graded.dropped} more were lost to the host's bound`);
    await host.emit({ type: "diagnostic", phase: "page_health",
      message: `A page failed ${where}; the run cannot pass:\n${lines.join("\n")}` });
  };

  assertAttributed();
  assignFileIndexes();
  const ids = new Map<string, RegisteredSpec>();
  const named = (item: RegisteredSpec) => `${JSON.stringify(item.title)} (${suiteOf(sourceOf(item).file)})`;
  for (const item of specs) {
    const id = resolvedId(item);
    const previous = ids.get(id);
    if (previous && needsGeneratedId(item)) {
      item.collisionId = `${id}-${stableHash(sourceOf(item).file).toString(16).padStart(8, "0").slice(0, 6)}`;
      await host.emit({ type: "diagnostic", phase: "collect", level: "warn",
        message: `Generated test id ${JSON.stringify(id)} is taken by ${named(previous)}; ${named(item)} runs as ${item.collisionId}. Give one of them { id: '…' } for an id that stays put.` });
    } else if (previous) {
      throw new Error(`Duplicate test id ${JSON.stringify(id)}: ${named(previous)} and ${named(item)}. Give one of them its own { id: '…' } or title.`);
    }
    ids.set(resolvedId(item), item);
  }

  const grep = control.grep;
  const recordNetwork = control.recordNetwork === "1";
  if (recordNetwork && !host.networkRecord) throw new Error("--record-network needs a host that records network traffic");
  const pattern = grep ? new RegExp(grep) : undefined;
  const forbidOnly = control.forbidOnly === "1" || control["forbid-only"] === "1";
  const hasOnly = specs.some((item) => item.annotation === "only");
  if (hasOnly && forbidOnly) {
    throw new Error("test.only is registered; lxdev test --forbid-only refuses to run");
  }

  const tagFilter = control.tags ? parseTagFilter(JSON.parse(control.tags) as string[]) : [];
  const manifest = parseManifest(control.coversManifest);
  const openapi = parseOpenApiControl(control.openapi);
  setActiveOpenApi(openapi);
  const ledger = openapi ? new ContractLedger(openapi) : undefined;
  const specFiles = new Set(specs.map((item) => sourceOf(item).file));
  const fileOptions = new Map<string, FileOptions>();
  for (const config of fileConfigs) {
    const file = resolveOwner(config.frames, specFiles).file;
    if (!specFiles.has(file)) {
      await host.emit({ type: "diagnostic", phase: "collect",
        message: `test.configure() called from ${file} applies to no test: no test file is on its call stack. Call it from a test file's top level.` });
      continue;
    }
    fileOptions.set(file, mergeFileOptions(fileOptions.get(file), config.options));
  }
  for (const item of specs) settle(item, fileOptions.get(sourceOf(item).file));
  skipUnused = [];
  for (const [file, { reason, matches }] of fileSkips) {
    if (![...specFiles].some(matches)) {
      skipUnused.push(file);
      const why = bundledSources()?.some(matches) ? "registered no spec" : "is not part of this run";
      await host.emit({ type: "diagnostic", phase: "collect", level: "warn",
        message: `skipTestFiles names ${file}, which ${why}` });
      continue;
    }
    for (const item of specs) {
      if (matches(sourceOf(item).file) && item.skip === undefined) {
        item.skip = reason;
        item.reason = reason;
      }
    }
  }
  const tagsOf = (item: RegisteredSpec) => item.tags;

  const retries = Number(control.retries ?? 0);
  if (!Number.isInteger(retries) || retries < 0 || retries > 10) throw new Error("retries must be between 0 and 10");
  const selectedIds: string[] | undefined = control.ids ? JSON.parse(control.ids) : undefined;
  const shard = control.shard?.split("/").map(Number);
  if (shard && (shard.length !== 2 || shard.some(n => !Number.isInteger(n) || n < 1) || shard[0]! > shard[1]!)) throw new Error("shard must be INDEX/TOTAL (1-based)");
  const locations = parseLocations(control.locations);
  const selected = specs.filter((item) => {
    if (hasOnly && item.annotation !== "only") return false;
    if (locations && !atLocation(sourceOf(item), locations)) return false;
    if (selectedIds && !selectedIds.includes(resolvedId(item))) return false;
    if (shard && stableHash(resolvedId(item)) % shard[1]! !== shard[0]! - 1) return false;
    if (control.id && resolvedId(item) !== control.id) return false;
    if (tagFilter.length > 0 && !matchesTags(tagsOf(item), tagFilter)) return false;
    if (!grep) return true;
    const id = resolvedId(item);
    return pattern!.test(item.title) || pattern!.test(id);
  });

  if (listOnly) {
    return listing(selected.map((item) => ({ id: resolvedId(item), title: item.title, ...sourceOf(item), tags: tagsOf(item) })));
  }
  if (selected.length === 0 && control.passWithNoTests !== "1") {
    throw new Error("No tests matched this selection. Check the entry and filters, or use --pass-with-no-tests.");
  }
  shootVisualPairs(control.visual === "compare" || control.visual === "accept");
  const repeatEach = Number(control.repeatEach ?? 1);
  if (!Number.isInteger(repeatEach) || repeatEach < 1 || repeatEach > 100) throw new Error("repeatEach must be between 1 and 100");
  const shuffleSeed = control.shuffle === undefined ? undefined : Number(control.shuffle);
  if (shuffleSeed !== undefined && (!Number.isInteger(shuffleSeed) || shuffleSeed < 0)) throw new Error("shuffle seed must be a non-negative integer");
  const repeated: Planned[] = selected.flatMap((item) =>
    Array.from({ length: repeatEach }, (_, index) => ({ item, repeat: index + 1 })));
  const plan = shuffleSeed === undefined ? repeated : shuffleWithSeed(repeated, shuffleSeed);
  let inputs: readonly string[] | undefined;
  let capabilities: readonly string[] | undefined;
  let pointer: string | undefined;
  let systemDialogs: SystemDialogsPrepared | undefined;
  /** Why locator acts went without the host's receiver check, across the run. */
  const dispatchReasons = new Set<string>();
  const budget = runBudget(control, plan.length);
  const fullName = (item: RegisteredSpec, repeat: number) =>
    (item.id ? `${item.id} | ${item.title}` : item.title) + (repeatEach > 1 ? ` [repeat ${repeat}/${repeatEach}]` : "");
  // `args` is the masked view, so lxdev can write the same one into any
  // report it has to complete itself.
  await host.emit({ type: "run_started", schema_version: 1, total: plan.length, args: redact.args(args),
    cases: plan.map(({ item, repeat }) => ({ id: resolvedId(item), title: item.title, name: item.title,
      full_name: fullName(item, repeat), ...sourceOf(item), ...(repeatEach > 1 ? { repeat } : {}),
      suite: suiteOf(sourceOf(item).file), timeout_ms: item.timeout, covers: item.covers, tags: tagsOf(item) })) });
  await notePageEventsOutside(undefined, "before the first test");
  if (manifest) {
    const known = new Set(manifest.map((entry) => entry.id));
    const stray = [...new Set(specs.flatMap((item) => item.covers).filter((id) => !known.has(id)))];
    if (stray.length > 0) {
      await host.emit({ type: "diagnostic", phase: "coverage",
        message: `${stray.length} covers id(s) not in the coverage manifest: ${stray.slice(0, 10).join(", ")}${stray.length > 10 ? ", …" : ""}` });
    }
  }

  // Resolve each hook's spec file once, so a `beforeEach` stays scoped to the
  // file that registered it rather than running for every spec in the run. A
  // hook registered by a shared helper belongs to the spec file that called
  // the helper (the nearest spec file on its registration stack).
  const hookFiles = new Map<Hook, string>(
    [...hooks, ...afterHooks, ...resetHooks].map((hook) => [hook, resolveOwner(hook.frames, specFiles).file] as const),
  );
  for (const [kind, list] of [["beforeEach", hooks], ["afterEach", afterHooks], ["reset", resetHooks]] as const) {
    for (const hook of list) {
      const file = hookFiles.get(hook)!;
      if (specFiles.has(file)) continue;
      await host.emit({ type: "diagnostic", phase: "collect",
        message: `test.${kind}() registered from ${file} never runs: no test file is on its call stack. Call it (or the helper that registers it) from a test file's top level.` });
    }
  }
  if (retries > 0) {
    for (const item of selected.filter(item => !notRun(item))) {
      if (!resetHooks.some(hook => hookFiles.get(hook) === sourceOf(item).file)) {
        throw new Error(`Retries require test.reset() in ${sourceOf(item).file}; relaunching a page does not reset app state.`);
      }
    }
  }
  // `control.app`: lxdev ran from an lxapp attached to the session; otherwise the app in front.
  const subject = await describeSubject(control.app);
  const visiting = await visitingApps(selected, subject?.appid);
  const cases: CaseRecord[] = [];
  forceRelaunchNext = false;
  // Set only when the run cannot go on safely: recovering the app after a
  // spec left work pending failed, or a restoreProfile rollback did not run.
  let contaminated = false;
  let contaminationReason: string | undefined;

  installPendingTracker();
  restoreRawAuthority();
  fenceGlobalAutomation();
  // Late assertions are charged to the spec the run last abandoned, never
  // to the one running.
  let lastAbandoned: string | undefined;
  setStrayAssertionSink(strayAssertionSink(host, () => lastAbandoned));
  const queue = [...plan];
  const attempts = new Map<string, CaseRecord[]>();
  const executionKey = (id: string, repeat: number) => `${id}#${repeat}`;
  let budgetExhausted: { after: number } | undefined;
  // Operator preparation is off the run's budget, as the runtime keeps it off its deadline.
  let preparedMs = 0;
  // Set once, when a spec is about to start on a locked screen its page does not work
  // behind: the run cannot unlock it.
  let screenLocked: { after: number } | undefined;
  const screenLock: NonNullable<JsonReport["meta"]["screen_lock"]> = [];
  const readScreenLock = (): boolean => {
    const locked = host.screenLocked();
    if (locked !== (screenLock[screenLock.length - 1]?.locked ?? false)) screenLock.push({ at: new Date().toISOString(), locked });
    return locked;
  };
  let lastAndroidPortraitFile: string | undefined;
  const executed = () => new Set(cases.map((done) => executionKey(done.id, done.repeat ?? 1))).size;
  for (const planned of queue) {
    const { item, repeat } = planned;
    const id = resolvedId(item);
    const key = executionKey(id, repeat);
    const timeout = item.timeout;
    const source = sourceOf(item);
    // Checked between specs: a spec already running keeps its own timeout.
    if (!budgetExhausted && budget && Date.now() - started - preparedMs >= budget.ms) {
      budgetExhausted = { after: executed() };
      await host.emit({ type: "diagnostic", phase: "budget",
        message: `Run budget of ${Math.round(budget.ms / 1000)}s exhausted after ${budgetExhausted.after}/${plan.length} tests; the rest are reported as not run. Raise --timeout-secs, or split the suite with --shard.` });
    }
    const record: CaseRecord = {
      id,
      title: item.title,
      name: item.title,
      full_name: fullName(item, repeat),
      ...(repeatEach > 1 ? { repeat } : {}),
      file: source.file,
      line: source.line,
      suite: suiteOf(source.file),
      status: "passed",
      duration_ms: 0,
      covers: [...item.covers],
      tags: tagsOf(item),
      steps: [],
      assertions: [],
      attachments: [],
      timeout_ms: timeout,
      attempt: attempts.get(key)?.length ?? 0,
      reason: item.reason,
    };
    const unmetBeforeStart = notRun(item) ? undefined : unmetRequirements(item, args, openapi !== undefined, item.requires.input.length > 0 ? (inputs ??= gestureInputs()) : [],
      item.requires.capabilities.length > 0 ? (capabilities ??= hostCapabilities()) : [],
      item.requires.pointer !== undefined ? (pointer ??= await pagePointer()) : undefined);
    // One spec that leaves the app under test closed (a crash, a dev reload,
    // Logic torn down after a hung eval) must not fail every spec after it.
    let reopened = undefined as { appId: string; error?: string; ms: number } | undefined;
    const reopenApp = async () => {
      const started = Date.now();
      const opened = await reopenAppUnderTest(item.app ?? subject?.appid);
      if (!opened) return;
      reopened = { ...opened, ms: Date.now() - started };
      const previous = cases[cases.length - 1];
      await host.emit({ type: "diagnostic", phase: opened.error ? "recovery_failed" : "recovery",
        message: `The app under test (${opened.appId}) was not running before "${item.title}"` +
          (previous ? `; it stopped during or after "${previous.title}" (${previous.status})` : "") +
          `. Reopened it on its home page${opened.error ? `, which failed: ${opened.error}` : ""}.` });
    };
    if (!budgetExhausted && !contaminated && !screenLocked && unmetBeforeStart === undefined && !notRun(item) && readScreenLock()) {
      // Its page decides, so the app has to be open first.
      if (host.runsWhileLocked) await reopenApp();
      if (await lockStops(host, item.app ?? subject?.appid)) {
        screenLocked = { after: executed() };
        await host.emit({ type: "diagnostic", phase: "screen_locked",
          message: `${capitalize(SCREEN_LOCKED_NOTE)}. Stopped after ${screenLocked.after}/${plan.length} tests; the rest are reported as not run.` });
      }
    }
    // Prepared before the case starts, so preparing takes nothing from its timeout.
    if (item.requires.systemDialogs && unmetBeforeStart === undefined && systemDialogs === undefined &&
      !notRun(item) && !budgetExhausted && !contaminated && !screenLocked) {
      const preparing = Date.now();
      systemDialogs = await prepareSystemDialogs(host);
      preparedMs += Date.now() - preparing;
    }
    await host.emit({
      type: "case_started",
      id, file: source.file, line: source.line,
      name: record.name,
      full_name: record.full_name,
      timeout_ms: timeout,
      watchdog_timeout_ms: timeout + (item.timeoutCleanup ?? MAX_DEFER_BUDGET_MS) + OWED_FRAMES_BUDGET_MS + FORENSICS_BUDGET_MS + WEDGED_DEFER_BUDGET_MS +
        (item.requires.systemDialogs ? SYSTEM_DIALOG_CLEANUP_BUDGET_MS : 0),
      covers: record.covers,
      tags: record.tags,
    });

    const caseStarted = Date.now();
    const unmet = unmetBeforeStart ?? (item.requires.systemDialogs ? systemDialogs?.skip : undefined);
    if (systemDialogs?.error !== undefined && !contaminated) {
      contaminated = true;
      contaminationReason = `Not run: ${systemDialogs.error}`;
      await host.emit({ type: "diagnostic", phase: "run_stopped", message: `${systemDialogs.error} The remaining tests are not run.` });
    }
    if (budgetExhausted || contaminated || screenLocked || unmet !== undefined || notRun(item)) {
      if (contaminated) record.reason = contaminationReason ?? `Not run: an earlier test left the run unable to continue. Recover: ${RECOVER_COMMAND}`;
      else if (budgetExhausted && budget) record.reason = `Not run: the run budget of ${Math.round(budget.ms / 1000)}s was exhausted after ${budgetExhausted.after}/${plan.length} tests.`;
      else if (screenLocked) record.reason = `Not run: ${SCREEN_LOCKED_NOTE}.`;
      else if (unmet !== undefined) record.reason = unmet;
      record.status = "skipped";
      record.duration_ms = Date.now() - caseStarted;
      cases.push(record);
      await finishCase(host, record);
      continue;
    }

    // SystemUI on foldables occasionally resets `accelerometer_rotation` mid-session;
    // re-assert portrait lock before each spec file when the Android device fixture is present.
    const androidDeviceUrl = args.androidDevice;
    if (androidDeviceUrl && source.file !== lastAndroidPortraitFile) {
      lastAndroidPortraitFile = source.file;
      await fetch(`${androidDeviceUrl}/rotate`, {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ orientation: "portrait" }),
        signal: AbortSignal.timeout(5_000),
      }).catch(() => undefined);
    }

    if (!reopened) await reopenApp();

    // A native plugin page left open (by the app, a playground or an earlier spec) would cover
    // this spec's app and refuse its own `openNative` of that plugin.
    try { automationRoot().plugin.closeAllNative(); } catch { /* a host without plugin pages */ }

    const ranBefore = [...cases].reverse().find((entry) => entry.status !== "skipped");
    if (ranBefore) await notePageEventsOutside(ranBefore.full_name, `before "${record.full_name}" started`);

    const pageNow = host.pageEventsNow();
    const pageWindow: TestWindow<WindowOwner> | undefined = pageNow === undefined ? undefined
      : { owner: { name: record.full_name, health: item.pageHealth, records: [record] }, from: pageNow };
    if (pageWindow) pageWindows.push(pageWindow);

    // What the spec installs from here on — routes, a mock scenario, test
    // clocks — belongs to this attempt; the host removes it when the
    // attempt ends, before the next spec starts.
    const attempt = host.beginAttempt?.();
    const fixture = new LiveFixture(
      `${encodeURIComponent(id)}${repeatEach > 1 ? `/repeat-${repeat}` : ""}/attempt-${record.attempt}`,
      // The app under test by id: "current" follows whichever app a spec
      // brought to the front.
      pinApp(item.app ?? subject?.appid),
      host,
      args,
      automationRoot(),
      timeout,
      redact,
      item.app ?? subject?.appid,
      caseStarted,
    );

    if (reopened) {
      fixture.steps.push({ name: "app.reopen", kind: "action", path: "app.reopen",
        detail: `${reopened.appId} was not running`, status: reopened.error ? "failed" : "passed",
        duration_ms: reopened.ms, steps: [], attachments: [], assertions: [] });
    }

    // Toasts are recorded and modals / action sheets answered for this spec
    // only; the attempt's end removes the watch whatever happens below.
    let dialogSetupError: unknown;
    try { await fixture.watchPrimaryDialogs(); }
    catch (error) { dialogSetupError = error ?? new Error("dialog watch failed"); }

    let status: SpecStatus = "passed";
    let error: unknown;
    let phase: "beforeEach" | "body" | "defer" | "forensics" | "timeout" = "body";
    let recordingNetwork = false;
    let recordingSetupError: unknown;
    if (recordNetwork) {
      try { await startNetworkRecording(host); recordingNetwork = true; }
      catch (startError) { recordingSetupError = startError; }
    }

    const shouldRelaunch = item.start !== undefined || item.restoreProfile || forceRelaunchNext;
    forceRelaunchNext = false;
    // `restoreProfile`: snapshot the isolated profile now and roll back to it
    // after the spec. Registered as the first cleanup, so it runs last.
    let profileRestored = false;
    // Timers and fetches from here on belong to this spec, so one it leaves
    // pending can be named.
    const grant = setPendingOwner(record.full_name);
    const stuckWork = (): PendingWork[] => [
      ...fixture.pendingCalls().map((work) => ({ ...work, owner: record.full_name })),
      ...pendingOf(record.full_name),
    ];
    // Work this spec left pending when the run stopped waiting for it.
    // `spec`: spec code (its body, cleanup or calls it did not await) may
    // still run; the runner's own evidence capture is not spec code.
    let stuck: { what: string; work: PendingWork[]; spec: boolean } | undefined;
    // The run gives up on spec code: from here its raw drivers refuse, and
    // what it may still do is decided below.
    const abandon = (what: string, work: PendingWork[]) => {
      stuck ??= { what, work, spec: true };
      revokeGrant(grant, `"${record.full_name}" was abandoned (${what})`);
    };
    // A body that returned with only fixture evals still running is waited
    // out, not abandoned: each eval ends by its own deadline, after which
    // nothing of the spec runs, so only this spec fails and the run goes on.
    const outwaitEvals = async (): Promise<boolean> => {
      if (pendingOf(record.full_name).length > 0) return false;
      if (!await fixture.outwaitEvals(WEDGED_DEFER_BUDGET_MS)) return false;
      forceRelaunchNext = true;
      return true;
    };
    const bodyPromise = (async () => {
      // Each spec starts with fresh mock handler state, before its hooks.
      phase = "beforeEach";
      if (dialogSetupError !== undefined) throw dialogSetupError;
      if (recordingSetupError !== undefined) throw recordingSetupError;
      if (ledger) {
        await within(Promise.resolve(fixture.raw.network.captureResponses()), CONTRACT_CALL_MS,
          "captureResponses timed out");
      }
      const mockNote = await resetMocks(fixture.raw, mockResetReasons).catch((error: unknown) =>
        `mock handler state was not reset: ${String((error as Error)?.message ?? error)}`);
      if (mockNote) await host.emit({ type: "diagnostic", phase: "mock", message: mockNote });
      if (item.holdFirstState.length) {
        const events = automationRoot().pageEvents;
        await events.holdFirstState(item.holdFirstState);
        fixture.defer(() => events.holdFirstState([]));
      }
      phase = "body";
      if (item.restoreProfile) {
        phase = "beforeEach";
        const checkpoint = await fixture.app.profile.checkpoint();
        fixture.defer(async () => {
          try {
            await fixture.app.profile.restore(checkpoint, item.restoreKeep ? { keep: item.restoreKeep } : undefined);
            profileRestored = true;
          } finally {
            // A failed rollback must not leave its copy on disk for the rest of the run.
            await Promise.resolve(fixture.app.profile.drop(checkpoint)).catch(() => {});
          }
        });
        phase = "body";
      }
      // The run's subject too: a spec before may have left another lxapp in front.
      const named = item.app ?? subject?.appid;
      const closed = await closeVisitors(visiting, named);
      if (closed.length) await fixture.diagnostic("app", `closed ${closed.join(", ")}, left open by a spec before`);
      if (named) {
        const over = await bringForward(named);
        if (over) await fixture.diagnostic("app", `brought ${named} forward over ${over}`);
      }
      if (shouldRelaunch) {
        // No longer than the spec has left: the host's wait outlives an abandoned body, and
        // the cleanup after a timeout would queue behind it past the run's hang watchdog.
        const left = timeout - (Date.now() - caseStarted);
        await relaunchHome(fixture.raw, item.start, Math.max(1_000, Math.min(START_READY_TIMEOUT_MS, left)));
        // Inside the spec's time too, leaving it a second for its own work.
        const settle = timeout - (Date.now() - caseStarted) - 1_000;
        const busy = await settleNetwork(fixture.raw, Math.max(0, Math.min(SETTLE_NETWORK_MS, settle)));
        if (busy) await fixture.diagnostic("network", busy);
      }
      phase = "beforeEach";
      for (const hook of resetHooks) { if (hookFiles.get(hook) === source.file) await hook.fn(fixture); }
      for (const hook of hooks) {
        if (hookFiles.get(hook) === source.file) await hook.fn(fixture);
      }
      phase = "body";
      await item.body(fixture);
    })();
    const bodyResult = bodyPromise.then(
      () => ({ ok: true as const }),
      (err: unknown) => ({ ok: false as const, err }),
    );

    const timeoutError = new TimeoutError(`test timed out after ${timeout}ms`);
    let timedOut = false;
    let bodySettled = false;
    void bodyResult.then(() => { bodySettled = true; });
    let timerHandle: unknown;
    const timer = new Promise<"timeout">((resolve) => {
      timerHandle = runnerSetTimeout(() => {
        timedOut = true;
        fixture.abort(timeoutError);
        resolve("timeout");
      }, timeout);
    });

    // A modal or action sheet with no answer queued fails the spec at once,
    // instead of leaving it waiting on a dialog nobody answers.
    const unanswered = fixture.dialogFailure.then((message) => ({ unanswered: message }));

    try {
      const winner = await Promise.race([bodyResult, timer, unanswered]);
      if (typeof winner === "object" && "unanswered" in winner) {
        const dialogError = new Error(`Unanswered dialog: ${winner.unanswered}`);
        status = "failed";
        error = dialogError;
        fixture.abort(dialogError, "failed");
        try { await within(bodyResult, WEDGED_DEFER_BUDGET_MS, "body did not settle after an unanswered dialog"); }
        catch {
          const work = stuckWork();
          abandon("its body after an unanswered dialog", work);
          dialogError.message += `\nThe body did not settle; still pending: ${describePending(work)}.`;
        }
      } else if (winner === "timeout") {
        status = "timeout";
        error = timeoutError;
        phase = "timeout";
        forceRelaunchNext = true;
        try { await within(bodyResult, WEDGED_DEFER_BUDGET_MS, "body did not settle after timeout"); }
        catch {
          const work = stuckWork();
          abandon("its timed-out body", work);
          timeoutError.message += `\nThe body did not settle; still pending: ${describePending(work)}.`;
        }
      } else if (!winner.ok) {
        // The first error wins; calls the body left running are stopped
        // before cleanup all the same.
        if (fixture.unsettledCalls().length > 0 && !timedOut && !fixture.aborted &&
            !await fixture.stopUnsettled(winner.err instanceof Error ? winner.err : new Error(String(winner.err)), WEDGED_DEFER_BUDGET_MS) &&
            !await outwaitEvals()) {
          abandon("fixture calls its body did not await", stuckWork());
        }
        if (timedOut || fixture.aborted) {
          status = "timeout";
          error = timeoutError;
          phase = "timeout";
          forceRelaunchNext = true;
        } else if (winner.err instanceof SkipSignal) {
          status = "skipped";
        } else if (winner.err instanceof XfailSignal) {
          status = "xfail";
        } else {
          status = "failed";
          error = winner.err;
          fixture.failurePhase = phase;
        }
      } else if (fixture.skipReason !== undefined) {
        // The body caught the signal; the skip was still requested.
        status = "skipped";
      } else if (fixture.xfailReason !== undefined) {
        status = "xfail";
      } else {
        // A call the body did not await would turn a failure into a pass.
        const unsettled = fixture.unsettledCalls();
        if (unsettled.length > 0) {
          status = "failed";
          error = new Error(unawaitedMessage(item.title, unsettled));
          fixture.failurePhase = "body";
          if (!await fixture.stopUnsettled(error as Error, WEDGED_DEFER_BUDGET_MS) && !await outwaitEvals()) {
            abandon("fixture calls its body did not await", stuckWork());
          }
        }
      }
    } finally {
      if (timerHandle !== undefined) runnerClearTimeout(timerHandle);
    }

    let evidenceCollected = false;
    let failurePage: FailurePage | undefined;
    const collectEvidence = async () => {
      if (evidenceCollected || !item.forensics) return;
      evidenceCollected = true;
      try {
        // The whole point of the timeout path is that a wedged app does not
        // stall the run, and these calls bypass `guard` on the raw driver.
        failurePage = await within(captureForensics(fixture), FORENSICS_BUDGET_MS, "failure evidence timed out");
      } catch (forensicsError) {
        // Evidence failures must never replace the product failure.
        if (forensicsError instanceof TimeoutError) {
          stuck ??= { what: "failure evidence capture", work: [{ kind: "action", detail: "screenshot, page and log capture", owner: record.full_name }], spec: false };
        }
        await host.emit({ type: "diagnostic", phase: "forensics", message: String(forensicsError) });
      }
    };
    if (status !== "passed" && status !== "skipped") await collectEvidence();
    // Before the defers remove it: the scenario and what reached it.
    const scenarioEvidence = status !== "passed" && status !== "skipped"
      ? await fixture.scenarioScope.report(SCENARIO_EVIDENCE_MS)
      : undefined;
    const selectedScenario = fixture.scenarioScope.current;
    if (selectedScenario) record.scenario = {
      label: selectedScenario.label,
      name: selectedScenario.raw.name,
      variant: selectedScenario.raw.variant,
    };

    phase = "defer";
    const deferErrors: unknown[] = [];
    const cleanupBudget = item.timeoutCleanup ?? (status === "timeout" ? WEDGED_DEFER_BUDGET_MS : MAX_DEFER_BUDGET_MS);
    const afterEach = afterHooks.filter(hook => hookFiles.get(hook) === source.file);
    const hasCleanup = afterEach.length > 0 || fixture.defers.length > 0;
    function* cleanupTasks() {
      for (const hook of afterEach) yield () => hook.fn(fixture);
      while (fixture.defers.length > 0) yield fixture.defers.pop()!;
    }
    // Never reopen a timed-out fixture while its body can still issue commands.
    if (hasCleanup && bodySettled) {
      fixture.allowCleanup(cleanupBudget);
      const deadline = Date.now() + cleanupBudget;
      for (const cleanup of cleanupTasks()) {
        let settled = false;
        const task = Promise.resolve().then(cleanup).finally(() => { settled = true; });
        try { await within(task, Math.max(0, deadline - Date.now()), "fixture cleanup budget exceeded"); }
        catch (err) { deferErrors.push(err); }
        if (!settled) { abandon("its cleanup (t.defer / afterEach)", stuckWork()); break; }
      }
    } else if (hasCleanup) {
      deferErrors.push(new Error("Cleanup skipped because the timed-out body is still running"));
    }
    fixture.endCleanup();

    // A spec that returned with fetches or raw driver calls still in flight
    // could act on the next spec when they settle: give them a moment, and
    // stop the run if they do not settle.
    if (!stuck) {
      const open = await settleCallsOf(record.full_name, WEDGED_DEFER_BUDGET_MS);
      if (open.length > 0) {
        abandon("calls it did not await", open);
        if (status === "passed" || status === "skipped") {
          status = "failed";
          error = new Error(`${JSON.stringify(item.title)} ended while ${describePending(open)} ` +
            `${open.length === 1 ? "was" : "were"} still running, and ${open.length === 1 ? "it" : "they"} did not settle ` +
            `within ${WEDGED_DEFER_BUDGET_MS}ms (was it awaited?)`);
          fixture.failurePhase = "body";
        }
      }
    }
    // Its timers must not fire into the next spec.
    let cancelled = cancelTimersOf(record.full_name);
    if (cancelled > 0 && !stuck) {
      await host.emit({ type: "diagnostic", phase: "cleanup",
        message: `"${record.full_name}" ended with ${cancelled} test-context ${cancelled === 1 ? "timer" : "timers"} pending; ` +
          `cancelled so ${cancelled === 1 ? "it never fires" : "they never fire"} into a later test.` });
    }

    // An answer the spec queued that no dialog used: the dialog it expected
    // never came.
    let dialogCleanupError: string | undefined;
    let unusedAnswers: string | undefined;
    if (!stuck) {
      try {
        const dialogs = await within(fixture.endDialogWatches(), WEDGED_DEFER_BUDGET_MS, "dialog unwatch timed out");
        unusedAnswers = dialogs.unused.length > 0 ? dialogs.unused.join("; ") : undefined;
        dialogCleanupError = dialogs.failures.length > 0 ? `dialog observation could not finish: ${dialogs.failures.join("; ")}` : undefined;
      } catch (error) {
        dialogCleanupError = `dialog observation could not finish: ${String(error)}`;
      }
    }
    // Native, so it runs for a stuck body too. What the answers did fails the
    // spec like an unused answer; what could not be removed stops the run.
    const systemCleanup: string[] = [];
    // Kept apart from the body's verdict: a broad `test.fail` must not absorb it.
    let systemFailure: (Error & { code: string }) | undefined;
    if (attempt !== undefined && host.systemAnswersEnd) {
      try {
        const ended = await within(host.systemAnswersEnd(attempt), SYSTEM_DIALOG_CLEANUP_BUDGET_MS,
          `ending the test's system dialog answers did not finish within ${SYSTEM_DIALOG_CLEANUP_BUDGET_MS}ms`);
        const failed = [...ended.unused, ...ended.incomplete, ...ended.mismatched, ...ended.errors];
        if (failed.length > 0) systemFailure = Object.assign(new Error(`${JSON.stringify(item.title)}: ${failed.join("; ")}.`), { code: "E_SYSTEM_DIALOG" });
        systemCleanup.push(...ended.cleanup.map((failure) => `system dialog cleanup: ${failure}`));
      } catch (endError) {
        systemCleanup.push(errorMessage(endError));
      }
    }
    if (unusedAnswers !== undefined) {
      if (status === "passed") {
        status = "failed";
        error = new Error(`${JSON.stringify(item.title)}: ${unusedAnswers}.`);
        fixture.failurePhase = "body";
      } else if (error instanceof Error) {
        error.message += `\nAlso: ${unusedAnswers}.`;
      }
    }

    // Framework cleanup is not the spec's: it runs whether or not the body
    // settled, and a resource it cannot remove fails the spec and stops the
    // run — a later spec would run against it.
    const reclaimFailures: string[] = [...(dialogCleanupError ? [dialogCleanupError] : []), ...systemCleanup];
    if (recordingNetwork) {
      const recordingError = await saveNetworkRecording(host, fixture, record.title);
      if (recordingError !== undefined) reclaimFailures.push(`the network recording could not be completed: ${recordingError}`);
    } else if (recordingSetupError !== undefined) {
      // Start may have reached the host before its acknowledgement failed.
      try { host.networkRecord?.("stop", record.title); }
      catch (stopError) { reclaimFailures.push(`the unconfirmed network recording could not be stopped: ${errorMessage(stopError)}`); }
    }
    try {
      reclaimFailures.push(...await within(fixture.reclaim(), RECLAIM_BUDGET_MS,
        `removing the test's routes, mock scenario and test clocks did not finish within ${RECLAIM_BUDGET_MS}ms`));
    } catch (reclaimError) {
      reclaimFailures.push(errorMessage(reclaimError));
    }
    // Closing the attempt removes what it installed and refuses installs
    // until the next opens, whether or not its code still runs: its drivers
    // were revoked when it was abandoned.
    if (attempt !== undefined) {
      try {
        const swept = await within(host.endAttempt!(attempt), RECLAIM_BUDGET_MS,
          `the host did not finish removing what the test installed within ${RECLAIM_BUDGET_MS}ms`);
        if (swept.droppedTimers > 0) forceRelaunchNext = true;
        // Left for the host to sweep: installed where the fixture could not
        // track it (the raw driver), so the spec did not clean it up.
        if (swept.clocks > 0) {
          await host.emit({ type: "diagnostic", phase: "clock",
            message: `"${record.full_name}" left ${swept.clocks} test clock${swept.clocks === 1 ? "" : "s"} installed outside t.app.clock; ` +
              `the test's end removed ${swept.clocks === 1 ? "it" : "them"}` +
              (swept.droppedTimers > 0 ? ` and dropped ${swept.droppedTimers} pending test timer${swept.droppedTimers === 1 ? "" : "s"}; they never fired.` : ".") });
        }
      } catch (sweepError) {
        reclaimFailures.push(`the host could not remove what the test installed: ${errorMessage(sweepError)}`);
      }
    }
    if (reclaimFailures.length > 0) {
      deferErrors.push(...reclaimFailures.map((failure) => new Error(failure)));
      if (!contaminated) {
        contaminated = true;
        const what = `"${record.full_name}" left test resources the run could not remove (${reclaimFailures.join("; ")}); ` +
          "a later test would run against them.";
        contaminationReason = `Not run: ${what} Recover: ${RECOVER_COMMAND}`;
        await host.emit({ type: "diagnostic", phase: "run_stopped",
          message: `${what} The remaining tests are not run. Recover: ${RECOVER_COMMAND}` });
      }
    }
    // Test timers dropped with the spec's clock leave the app's polling loops
    // and debounces dead; the next spec starts from a relaunched home page.
    if (fixture.clockScope.dropped > 0) forceRelaunchNext = true;
    // An abandoned spec stops the run below with its own reason.
    if (item.restoreProfile && !profileRestored && !contaminated && !stuck) {
      // The next spec would start on this spec's data.
      contaminated = true;
      const what = `"${record.full_name}" could not roll the app's data back (restoreProfile); a later test would run on its data.`;
      contaminationReason = `Not run: ${what} Restart the run.`;
      await host.emit({ type: "diagnostic", phase: "run_stopped",
        message: `${what} The remaining tests are not run.` });
    }

    // Routed responses that break the contract fail the spec like a body
    // failure would, so `test.fail({ expected: { code: 'E_OPENAPI_CONTRACT' } })`
    // can declare one.
    if (ledger) {
      let checked: Awaited<ReturnType<typeof checkContract>> = undefined;
      try {
        checked = await checkContract(ledger, fixture, id, host);
      } catch (captureError) {
        const message = `OpenAPI response capture failed: ${captureError instanceof Error ? captureError.message : String(captureError)}`;
        if (error instanceof Error) error.message += `\n${message}`;
        else error = new Error(message);
        if (status === "passed") status = "failed";
        fixture.failurePhase = "capture";
      }
      if (checked) {
        record.contract = checked;
        if (checked.violations.length > 0 && status !== "skipped") {
          const contractError = new ContractError(checked.violations);
          if (status === "failed" || status === "timeout") {
            if (error instanceof Error) error.message += `\n${contractError.message}`;
            else error = contractError;
          } else {
            status = "failed";
            error = contractError;
            fixture.failurePhase = "contract";
          }
        }
      }
    }

    if (item.annotation === "fail") {
      // Without `expected`, the declared failure is whatever the body does to
      // fail: a product rejection counts as much as an assertion. With it,
      // only a matching failure is the known one; anything else — a mistyped
      // selector, a dead fixture server — is a real failure. Setup failures,
      // skips and timeouts keep their own verdicts.
      if (status === "failed" && (fixture.failurePhase === "body" || fixture.failurePhase === "contract")) {
        const mismatch = item.expected ? expectedMismatch(error, item.expected) : undefined;
        if (mismatch === undefined) status = "xfail";
        else error = mismatch;
      } else if (status === "passed") {
        status = "xpass";
        error = new Error("test.fail passed (xpass)");
        fixture.failurePhase = "body";
      }
    }

    // A system dialog answer that did not do what the test said is the declared
    // failure only for a `test.fail` whose `expected` names it.
    if (systemFailure !== undefined && status !== "skipped") {
      const declared = item.annotation === "fail" && item.expected !== undefined &&
        expectedMismatch(Object.assign(new Error(systemFailure.message), { code: systemFailure.code }), item.expected) === undefined;
      if (declared && (status === "xpass" || status === "xfail")) {
        status = "xfail";
        error = systemFailure;
      } else if (!declared) {
        if (status === "failed" || status === "timeout") {
          if (error instanceof Error) error.message += `\nAlso: ${systemFailure.message}`;
          else error = systemFailure;
        } else {
          status = "failed";
          error = systemFailure;
          fixture.failurePhase = "body";
        }
      }
    }

    // A page failure or a logged error is never the one `test.fail` declared:
    // they have their own declarations, `expectPageFailure` and `expectErrors`.
    let pageWindowEnd: number | undefined;
    if (status !== "skipped") {
      let pageRead: Awaited<ReturnType<typeof pageEvents.read>>;
      // A stall the test began is reported by the frame that ends it: that frame is still its own.
      if (pageWindow && item.pageHealth?.frameGap !== false) await host.owedFramesPresented().catch(() => undefined);
      pageWindowEnd = host.pageEventsNow();
      try { pageRead = await pageEvents.read(automationRoot); }
      catch (readError) {
        await host.emit({ type: "diagnostic", phase: "page_health", level: "warn",
          message: `"${record.full_name}": page events could not be read: ${readError instanceof Error ? readError.message : String(readError)}` });
      }
      if (pageRead) {
        const parts = partLate(pageRead.events, pageWindows);
        pageRead = { ...pageRead, events: parts.rest };
        await noteLateGaps(parts.late);
      }
      if (pageEvents.available) {
        const graded = gradePageHealth(pageRead, item.expectPageFailure, item.pageHealth, item.expectErrors);
        if (graded.record.events.length > 0 || graded.record.opted_out.length > 0 || graded.record.unavailable) {
          record.page_health = graded.record;
        }
        for (const found of [graded.error, graded.errorLog]) {
          if (!found) continue;
          if (status === "failed" || status === "timeout") {
            if (error instanceof Error) error.message += `\n${found.message}`;
            else error = found;
          } else {
            status = "failed";
            error = found;
            fixture.failurePhase = "page";
          }
        }
      }
    }

    if (pageWindow) pageWindow.to = pageWindowEnd ?? host.pageEventsNow() ?? pageWindow.from;

    if (deferErrors.length > 0) {
      // A spec that hung is reported as a timeout; cleanup that could not
      // finish afterwards is a consequence of the hang, not a different
      // verdict, and relabelling it hides what actually happened.
      if (status !== "timeout") {
        status = "failed";
        fixture.failurePhase = "defer";
      }
      const cleanupText = deferErrors
        .map((item) => (item instanceof Error ? item.message : String(item)))
        .join("\n");
      if (error instanceof Error) {
        error.message += `\nCleanup failures:\n${cleanupText}`;
      } else {
        error = new Error(`t.defer failed:\n${cleanupText}`);
      }
    }

    // Overlapping steps are a misuse even when the body swallowed the error,
    // and never the failure `test.fail` declared.
    if (fixture.stepConflict) {
      if (status === "passed" || status === "xfail" || status === "xpass") {
        status = "failed";
        error = fixture.stepConflict;
        fixture.failurePhase = "body";
      } else if (status === "failed" && error instanceof Error && error !== fixture.stepConflict) {
        error.message += `\nAlso: ${fixture.stepConflict.message}`;
      }
    }

    // A timed-out remote task may still run in the app: the case fails even
    // if it caught the timeout, and the next spec starts from a relaunch.
    if (fixture.remoteTimeoutKind) {
      const reason = `a timed-out ${fixture.remoteTimeoutKind} may still run in the app`;
      // An xfail may have declared this very timeout; the relaunch still applies.
      if ((status === "passed" || status === "xpass") && !fixture.stepConflict) {
        status = "failed";
        error = new Error(`${reason}; the next test starts from a relaunched app`);
        fixture.failurePhase = "body";
      }
      forceRelaunchNext = true;
      await host.emit({ type: "diagnostic", phase: "recovery",
        message: `"${record.full_name}": ${reason}; the next test starts from a relaunched app.` });
    } else if (fixture.detachedInFlight()) {
      forceRelaunchNext = true;
      await host.emit({ type: "diagnostic", phase: "recovery",
        message: `"${record.full_name}": a read t.waitFor gave up on is still running in the app; the next test starts from a relaunched app.` });
    }

    if (status !== "passed" && status !== "skipped") await collectEvidence();
    if (status === "skipped") record.reason = fixture.skipReason ?? record.reason;
    if (status === "xfail" && fixture.xfailReason !== undefined) record.reason = fixture.xfailReason;
    fixture.close();
    record.status = status;
    record.duration_ms = Date.now() - caseStarted;
    // Copies: code of this spec that is still running cannot change a
    // finished record.
    record.steps = fixture.steps.map(copyStepRecord);
    record.assertions = fixture.assertions.map((entry) => ({ ...entry }));
    if (fixture.traceTruncated) record.trace_truncated = true;
    // Counted over the host's whole call log; only the latest are listed.
    const attemptNetwork = networkCalls(host, caseStarted, SUMMARIZED_NETWORK_CALLS);
    const recentNetwork = attemptNetwork.slice(-REPORTED_NETWORK_CALLS);
    if (recentNetwork.length > 0) {
      record.network_calls = recentNetwork.map((call) => {
        const at_ms = Math.max(0, call.time - caseStarted);
        const observed_during = observedStepAt(fixture.steps, at_ms);
        return { ...call, at_ms,
          ...(observed_during ? { observed_during } : {}),
          ...(call.route ? { route: { ...call.route } } : {}) };
      });
      record.network_summary = {
        observed: attemptNetwork.length,
        routed: attemptNetwork.filter((call) => call.source === "route").length,
        real: attemptNetwork.filter((call) => call.source === "network").length,
        limit_reached: attemptNetwork.length > REPORTED_NETWORK_CALLS,
      };
    }
    if (fixture.observed.size > 0) record.observed = [...fixture.observed].sort();
    if (fixture.renderers.size > 0) record.renderers = [...fixture.renderers].sort();
    if (fixture.actDropped > 0) record.act_dropped = fixture.actDropped;
    if (fixture.actPressed > 0) record.act_pressed = fixture.actPressed;
    if (fixture.actDispatched > 0) record.act_dispatched = fixture.actDispatched;
    for (const reason of fixture.dispatchReasons) dispatchReasons.add(reason);
    if (fixture.gestures.length > 0) {
      record.gestures = fixture.gestures.map(({ api, input, delivered, events, durationMs, reason }) =>
        ({ api, input, delivered, events, duration_ms: Math.round(durationMs), ...(reason ? { reason } : {}) }));
    }
    record.attachments = [...fixture.attachments];
    setExpectScope();
    if (error) record.error = toReportError(error, fixture.currentStepPath());
    if (readScreenLock() && host.runsWhileLocked && record.error && (status === "failed" || status === "timeout")) {
      record.error.message += `\n${LOCKED_FAILURE_NOTE}`;
    }
    if (record.error) {
      record.error.phase = status === "timeout" ? "timeout" : fixture.failurePhase ?? phase;
      // JSC tail calls can omit the authored assertion frame.
      record.error.location ??= `${source.file}:${source.line}:1`;
      // Only the action that produced this very error explains it: an action
      // the spec expected to fail (`t.reject`) must not be blamed later.
      if (fixture.failedAction && fixture.failedAction.error === error) {
        record.error.failedAction = fixture.failedAction.action;
      }
      // A spec that never reached a page is not "on" the app's current one.
      const current = fixture.usedPage || item.start ? failurePage : undefined;
      const page = current ? uiFailureNote(current, record.error, error, fixture) : pageFromErrorData(record.error.data);
      if (page) record.error.page = page;
      const calls = withFunctionCalls(networkCalls(host, caseStarted), scenarioEvidence?.functionCalls ?? []);
      if (calls.length > 0) record.error.network = calls;
      if (scenarioEvidence) record.error.scenario = scenarioEvidence.scenario;
    }
    const history = attempts.get(key) ?? [];
    history.push(record);
    attempts.set(key, history);
    const finished = { ...record, attempts: history.length > 1 ? history.map(attempt => ({ ...attempt })) : undefined,
      flaky: record.status === "passed" && history.length > 1 };
    pageWindow?.owner.records.push(finished);
    const previous = cases.findIndex(item => item.id === id && (item.repeat ?? 1) === repeat);
    if (previous >= 0) cases[previous] = finished; else cases.push(finished);
    await finishCase(host, finished);
    if (stuck) {
      // Shared-context user continuations cannot be proven dead. Reclaim and
      // recover for inspection, then stop; only runner-owned evidence work can
      // time out without abandoning user code.
      if (stuck.spec) lastAbandoned = record.full_name;
      const inFlight = stuck.spec ? await abandonedWorkInFlight(record.full_name, fixture) : [];
      cancelled += cancelTimersOf(record.full_name);
      const failure = await recoverAppUnderTest(item.app ?? subject?.appid);
      cancelled += cancelTimersOf(record.full_name);
      const unfenced = stuck.spec && grant ? [...grant.unfenced] : [];
      const summary = `"${record.full_name}" left ${stuck.what} pending: ${describePending(stuck.work)}` +
        (cancelled > 0 ? `; cancelled its ${cancelled} pending ${cancelled === 1 ? "timer" : "timers"}` : "");
      const unsafe = [
        ...(stuck.spec ? ["abandoned code can resume through an untracked promise in this shared JS context"] : []),
        ...(inFlight.length > 0
          ? [`${describePending(inFlight)} ${inFlight.length === 1 ? "is" : "are"} still running after ${WEDGED_DEFER_BUDGET_MS}ms and would resume its code during a later test`]
          : []),
        ...(unfenced.length > 0
          ? [`it holds host drivers the run cannot revoke (${unfenced.map((name) => `rawAutomation().${name}`).join(", ")})`]
          : []),
      ];
      if (stuck.spec) {
        // Isolation cannot be guaranteed: stop, and revoke all spec code.
        const revokeError = await revokeSpecAuthority(host, undefined, `${summary}; the run stopped`);
        const recovered = failure === undefined
          ? "Relaunched the app under test on its home page for inspection"
          : `Recovering the app failed: ${failure}`;
        const reason = `${summary}. The run stopped: ${unsafe.join("; ")}. ${recovered}` +
          (revokeError ? `; revoking its automation access failed: ${revokeError}` : "") +
          ". Make the test settle (await its work), or give it a longer timeout.";
        const recover = failure !== undefined || revokeError ? ` Recover: ${RECOVER_COMMAND}` : "";
        if (!contaminated) {
          contaminated = true;
          contaminationReason = `Not run: ${reason}${recover}`;
        }
        forceRelaunchNext = false;
        await host.emit({ type: "diagnostic", phase: failure === undefined ? "run_stopped" : "recovery_failed",
          message: `${reason} The remaining tests are not run.${recover}` });
      } else if (failure === undefined) {
        forceRelaunchNext = false;
        await host.emit({ type: "diagnostic", phase: "recovery",
          message: `${summary}. Relaunched the app under test on its home page; the run continues.` });
      } else if (!contaminated) {
        contaminated = true;
        contaminationReason = `Not run: ${summary}, and recovering the app failed: ${failure}. Recover: ${RECOVER_COMMAND}`;
        if (stuck.spec) await revokeSpecAuthority(host, undefined, `${summary}; the run stopped`);
        await host.emit({ type: "diagnostic", phase: "recovery_failed",
          message: `${summary}, and recovering the app failed: ${failure}. The remaining tests are not run. Recover: ${RECOVER_COMMAND}` });
      }
    }
    setPendingOwner(undefined);
    if (!contaminated && (status === "failed" || status === "timeout") && history.length <= retries) {
      queue.splice(queue.indexOf(planned) + 1, 0, { item: { ...item }, repeat });
    }
  }

  uninstallPendingTracker();
  unfenceGlobalAutomation();
  setStrayAssertionSink();
  const ranLast = [...cases].reverse().find((entry) => entry.status !== "skipped");
  if (ranLast) await notePageEventsOutside(ranLast.full_name, "before the run ended");

  // The run ends as each spec starts: with the app under test running, so
  // what comes next (a rerun, `lxdev app`, a developer) does not meet a
  // closed app. Not after pending async work, which reopening could race.
  if (!contaminated && cases.length > 0) {
    // A visitor the run opened goes with it: left open, the next run counts it as the
    // person's own, never closes it, and its specs find it in front.
    const closed = await closeVisitors(visiting, undefined);
    if (closed.length) {
      await host.emit({ type: "diagnostic", phase: "app", message: `closed ${closed.join(", ")}, opened by this run` });
    }
    const reopened = await reopenAppUnderTest(subject?.appid);
    if (reopened) {
      await host.emit({ type: "diagnostic", phase: reopened.error ? "recovery_failed" : "recovery",
        message: `The app under test (${reopened.appId}) was not running at the end of the run` +
          (reopened.error ? `, and reopening it failed: ${reopened.error}` : "; reopened it on its home page.") });
    }
  }

  const dispatchedTests = cases.filter((entry) => (entry.act_dispatched ?? 0) > 0).length;
  if (dispatchedTests > 0 || dispatchReasons.size > 0) {
    const pressedTests = cases.filter((entry) => (entry.act_pressed ?? 0) > 0).length;
    await host.emit({ type: "diagnostic", phase: "input_dispatch",
      message: `${dispatchedTests} test${dispatchedTests === 1 ? "" : "s"} dispatched, not pressed; ` +
        `${pressedTests} pressed; reasons: ${[...dispatchReasons].sort().join(", ") || "none"}` });
  }
  const counts = countStatuses(cases);
  const duration_ms = Date.now() - started;
  const reportedControl: Record<string, string> = { ...control };
  for (const key of PAYLOAD_CONTROL_KEYS) delete reportedControl[key];
  const json: JsonReport = {
    schema_version: 1,
    framework: { name: PACKAGE_NAME, version: VERSION },
    meta: {
      started_at: new Date(started).toISOString(),
      duration_ms,
      args: redact.args(args),
      run: redact.deep(reportedControl),
      platform: control.platform,
      framework: args.framework,
      subject,
      surface_coverage: trackSurface,
      ...(budget ? { budget: { ms: budget.ms, auto: budget.auto, planned: plan.length,
        ...(budgetExhausted ? { exhausted_after: budgetExhausted.after } : {}) } } : {}),
      ...(screenLock.length ? { screen_lock: screenLock } : {}),
      ...(shuffleSeed !== undefined ? { shuffle_seed: shuffleSeed } : {}),
      ...(repeatEach > 1 ? { repeat_each: repeatEach } : {}),
    },
    partial: contaminated || budgetExhausted !== undefined || screenLocked !== undefined,
    filtered: Boolean(grep || control.id || control.ids || shard || locations || tagFilter.length > 0) || hasOnly,
    duration_ms,
    ...counts,
    cases: redact.deep(cases),
  };
  json.failures = failureRecords(json.cases);
  const tagRows = tagSummary(json.cases);
  if (tagRows.length > 0) json.tag_summary = tagRows;
  if (manifest) {
    json.coverage = coverageSummary(manifest, json.cases,
      specs.map((item) => ({ id: resolvedId(item), title: item.title, covers: item.covers })));
  }
  if (ledger) json.openapi = redact.deep(ledger.summary);
  const pageSummary = pageHealthSummary(json.cases, pageOutside, pageLate);
  if (pageSummary) json.page_health = redact.deep(pageSummary);
  if (skipUnused.length > 0) json.skipUnused = [...skipUnused];

  await attachText(host, "report.json", JSON.stringify(json, null, 2), "application/json");
  await attachText(host, "report.html", renderHtml(json), "text/html; charset=utf-8");
  await attachText(host, "junit.xml", renderJUnit(json), "application/xml; charset=utf-8");

  return json;
}

/** Calls a body returned without awaiting; more than this many are counted. */
const LISTED_UNAWAITED = 5;

function unawaitedMessage(title: string, calls: Array<{ call: string; at: string; ageMs: number }>): string {
  const count = calls.length === 1 ? "1 fixture call was" : `${calls.length} fixture calls were`;
  const lines = calls.slice(0, LISTED_UNAWAITED).map((entry) => `  ${entry.call}  at ${entry.at} (started ${entry.ageMs}ms ago)`);
  if (calls.length > LISTED_UNAWAITED) lines.push(`  … and ${calls.length - LISTED_UNAWAITED} more`);
  return [`${JSON.stringify(title)} returned while ${count} still running (was it awaited?):`, ...lines].join("\n");
}

/**
 * `undefined` when `error` is the failure `test.fail` declared; otherwise the
 * error to report, saying what was expected instead.
 */
function expectedMismatch(error: unknown, expected: RejectExpected): Error | undefined {
  const record = (error && typeof error === "object" ? error : {}) as { code?: unknown; message?: unknown };
  const message = error instanceof Error ? error.message : typeof record.message === "string" ? record.message : String(error);
  const problems: string[] = [];
  if (expected.code !== undefined && !matchesErrorCode(error, expected.code)) {
    problems.push(`code ${formatValue(expected.code)}, got ${formatValue(record.code)}`);
  }
  if (typeof expected.message === "string" && !message.includes(expected.message)) {
    problems.push(`a message containing ${formatValue(expected.message)}`);
  }
  if (expected.message instanceof RegExp) {
    expected.message.lastIndex = 0;
    if (!expected.message.test(message)) problems.push(`a message matching ${String(expected.message)}`);
  }
  if (problems.length === 0) return undefined;
  const header = `test.fail expected a failure with ${problems.join(" and ")}; the body failed differently:`;
  if (error instanceof Error) {
    error.message = `${header}\n${error.message}`;
    return error;
  }
  return new Error(`${header}\n${message}`);
}

async function finishCase(
  host: ResolvedHost,
  record: CaseRecord,
): Promise<void> {
  await host.emit({
    type: "case_finished",
    name: record.name,
    full_name: record.full_name,
    status: record.status,
    id: record.id,
    duration_ms: record.duration_ms,
    error: record.error,
    record,

  });
}

/** How long a run start waits for the host to name its current lxapp. */
const SUBJECT_WAIT_MS = 15_000;

/**
 * The app under test: the host's current lxapp. A host whose runtime just
 * (re)connected may not have shown its app yet, so this waits for it, and
 * opens an app the host names but has not opened. Best-effort: a run
 * against an unreachable app still reports its cases.
 */
async function describeSubject(appId?: string): Promise<RunSubject | undefined> {
  const deadline = Date.now() + SUBJECT_WAIT_MS;
  let opened: string | undefined;
  for (;;) {
    try {
      const info = (await pinApp(appId).info()) as unknown as Record<string, unknown>;
      return {
        appid: asText(info.appId),
        app_name: asText(info.appName),
        version: asText(info.version),
        release_type: asText(info.releaseType),
        pages: typeof info.pagesCount === "number" ? info.pagesCount : undefined,
      };
    } catch (error) {
      const message = errorMessage(error);
      const inactive = /lxapp is not active: (\S+)/.exec(message)?.[1];
      if (inactive !== undefined && opened !== inactive) {
        opened = inactive;
        await reopenAppUnderTest(inactive);
        continue;
      }
      if (!(inactive !== undefined || /no current lxapp/.test(message)) || Date.now() >= deadline) return undefined;
      await new Promise<void>((resolve) => { runnerSetTimeout(resolve, 200); });
    }
  }
}

function capitalize(text: string): string {
  return text.charAt(0).toUpperCase() + text.slice(1);
}

function asText(value: unknown): string | undefined {
  return typeof value === "string" && value.length > 0 ? value : undefined;
}

/** The current page as a driver error's `data.current` names it. */
function pageFromErrorData(data: unknown): FailurePage | undefined {
  const current = data && typeof data === "object" ? (data as { current?: unknown }).current : undefined;
  return current && typeof current === "object" ? toFailurePage(current) : undefined;
}

function toFailurePage(value: unknown): FailurePage | undefined {
  if (!value || typeof value !== "object") return undefined;
  const page = value as { name?: unknown; instanceId?: unknown };
  const name = typeof page.name === "string" ? page.name : null;
  const instanceId = typeof page.instanceId === "string" ? page.instanceId : null;
  return name === null && instanceId === null ? undefined : { name, instanceId };
}

/** `failures[]`: every failing case, flat, with what failed and where. */
export function failureRecords(cases: CaseRecord[]): FailureRecord[] {
  return cases
    .filter((item) => item.status === "failed" || item.status === "timeout" || item.status === "xpass")
    .map((item) => {
      const error = item.error;
      const screenshot = item.attachments.find((attachment) => attachment.name === "failure.png")?.path;
      return {
        id: item.id,
        title: item.title,
        file: item.file,
        line: item.line,
        phase: error?.phase,
        code: error?.code,
        message: error?.message ?? item.status,
        failedAction: error?.failedAction,
        page: error?.page,
        screenshot,
        ...(error?.network && error.network.length > 0 ? { network: error.network } : {}),
        ...(error?.scenario ? { scenario: error.scenario } : {}),
      };
    });
}

/** The per-spec attachment `lxdev test --record-network` collects. */
const RECORDED_SCENARIO = "network.scenario.json";

/** Logic network calls a failed spec reports: the last 20 since it started. */
const REPORTED_NETWORK_CALLS = 20;
/** The host's call log bound: a summary counts every call it still holds. */
const SUMMARIZED_NETWORK_CALLS = 200;

function networkCalls(host: ResolvedHost, since: number, limit = REPORTED_NETWORK_CALLS): FailureNetworkCall[] {
  if (!host.networkLog) return [];
  try {
    const calls = host.networkLog(since, limit);
    return Array.isArray(calls) ? (calls as FailureNetworkCall[]).slice(-limit) : [];
  } catch {
    // The call log is evidence; it never replaces the failure.
    return [];
  }
}

/** Only a temporal association: app work can start during a step for unrelated reasons. */
function observedStepAt(steps: StepRecord[], atMs: number): string | undefined {
  for (const step of steps) {
    if (step.kind === "action" || step.at_ms === undefined || step.duration_unknown) continue;
    if (atMs < step.at_ms || atMs > step.at_ms + step.duration_ms) continue;
    return observedStepAt(step.steps, atMs) ?? step.path;
  }
  return undefined;
}

/** How long a failed spec waits for its scenario's calls. */
const SCENARIO_EVIDENCE_MS = 2_000;

/** The Logic calls and the scenario's Function calls, newest 20 by time. */
function withFunctionCalls(calls: FailureNetworkCall[], functions: ScenarioCall[]): FailureNetworkCall[] {
  if (functions.length === 0) return calls;
  const converted: FailureNetworkCall[] = functions.map((call) => ({
    time: call.time,
    kind: "function",
    method: "",
    url: "",
    function: call.function,
    outcome: call.outcome,
    status: null,
    durationMs: null,
    source: call.rule === null ? "network" : "route",
    answeredBy: call.answeredBy,
    ...(call.noMatch ? { noMatch: call.noMatch } : {}),
  }));
  return [...calls, ...converted].sort((a, b) => a.time - b.time).slice(-REPORTED_NETWORK_CALLS);
}

/** `--record-network`: capture this spec's real Logic traffic. */
async function startNetworkRecording(host: ResolvedHost): Promise<void> {
  try {
    host.networkRecord!("start");
  } catch (error) {
    const message = `network recording could not start: ${errorMessage(error)}`;
    await host.emit({ type: "diagnostic", phase: "record-network", message });
    throw new Error(message);
  }
}

/** Stop this spec's recording and attach it; resolves why it failed, if it did. */
async function saveNetworkRecording(host: ResolvedHost, fixture: LiveFixture, title: string): Promise<string | undefined> {
  let scenario: unknown;
  try {
    scenario = host.networkRecord?.("stop", title);
  } catch (error) {
    return errorMessage(error);
  }
  try {
    if (scenario && typeof scenario === "object") await fixture.attachRaw(RECORDED_SCENARIO, scenario);
  } catch (error) {
    return `network recording could not be attached: ${errorMessage(error)}`;
  }
  return undefined;
}

/** How long removing one spec's routes, scenario and clocks may take. */
const RECLAIM_BUDGET_MS = 10_000;

/** The run's dialog operator: ready, a reason its tests are skipped, or a run error. */
interface SystemDialogsPrepared { skip?: string; error?: string }

/**
 * Prepare the dialog operator once, before the first test that needs it. No
 * operator for this platform skips those tests; one that will not start, or
 * that another client holds, stops the run.
 */
async function prepareSystemDialogs(host: ResolvedHost): Promise<SystemDialogsPrepared> {
  if (!host.systemDialogs) return { skip: "Not run: this host cannot show system dialog answers (a dev build run by `lingxia dev` can)." };
  const started = Date.now();
  // Between `preparing` and `prepared` no case runs: the CLI watchdog and the run's deadlines wait.
  await host.emit({ type: "diagnostic", phase: "preparing", level: "info", message: "Preparing the dialog operator." });
  let prepared = "The dialog operator is not used.";
  try {
    const doctor = await host.systemDialogs("doctor");
    if (doctor.state === "unavailable") {
      return { skip: `Not run: no dialog operator on ${doctor.platform}${doctor.detail ? `: ${doctor.detail}` : ""}.` };
    }
    const ready = await host.systemDialogs("ensure");
    prepared = `The dialog operator is ready on ${doctor.platform} (${ready.backend ?? "no backend"}, ${Date.now() - started}ms).`;
    return {};
  } catch (error) {
    if (errorCode(error) === "E_NOT_SUPPORTED") return { skip: `Not run: ${errorMessage(error)}.` };
    const message = `The dialog operator could not be prepared: ${errorMessage(error)}.`;
    await host.emit({ type: "diagnostic", phase: "system_dialogs", message });
    return { error: message };
  } finally {
    await host.emit({ type: "diagnostic", phase: "prepared", level: "info", message: prepared });
  }
}

function errorMessage(error: unknown): string {
  return String((error as Error)?.message ?? error);
}

/**
 * Stop spec code of this run from driving the app: `rawAutomation()` and
 * every proxy it handed out refuse from now on, and the host refuses the
 * context's driver calls and removes what the open attempt installed.
 * Resolves why the host could not, if it could not.
 */
async function revokeSpecAuthority(host: ResolvedHost, attempt: number | undefined, reason: string): Promise<string | undefined> {
  revokeRawAuthority(reason);
  try {
    if (host.revoke) await within(host.revoke(reason), RECLAIM_BUDGET_MS, `the host did not finish revoking within ${RECLAIM_BUDGET_MS}ms`);
    else if (attempt !== undefined && host.endAttempt) await within(host.endAttempt(attempt), RECLAIM_BUDGET_MS, `the host did not finish removing what the test installed within ${RECLAIM_BUDGET_MS}ms`);
    return undefined;
  } catch (error) {
    return errorMessage(error);
  }
}

/**
 * Work an abandoned spec dispatched that is still running after a grace
 * period: fetches and raw driver calls (and what their continuations start
 * meanwhile), and fixture calls the abort could not stop. Empty when all
 * settled.
 */
async function abandonedWorkInFlight(name: string, fixture: LiveFixture): Promise<PendingWork[]> {
  const deadline = Date.now() + WEDGED_DEFER_BUDGET_MS;
  const open = await settleCallsOf(name, WEDGED_DEFER_BUDGET_MS);
  let calls = fixture.pendingCalls();
  while (calls.length > 0 && Date.now() < deadline) {
    await new Promise<void>((resolve) => { runnerSetTimeout(resolve, 50); });
    calls = fixture.pendingCalls();
  }
  return [...open, ...calls.map((work) => ({ ...work, owner: name }))];
}

/** Assertions noted while no spec ran, beyond which they are only counted. */
const LISTED_STRAY_ASSERTIONS = 5;

/** A diagnostic for each assertion that ran while no spec was running. */
function strayAssertionSink(host: ResolvedHost, abandoned: () => string | undefined): (entry: LoggedAssertion) => void {
  let seen = 0;
  return (entry) => {
    seen += 1;
    if (seen > LISTED_STRAY_ASSERTIONS) return;
    const from = abandoned();
    const message = `An assertion ran while no test was running, so no case records it: ` +
      `expect(received).${entry.matcher} ${entry.passed ? "passed" : "failed"} (expected ${entry.expected}, received ${entry.actual}). ` +
      (from !== undefined
        ? `It comes from ${JSON.stringify(from)}, which the run abandoned; its verdict stands.`
        : "Code of a test the run stopped waiting for is still running.") +
      (seen === LISTED_STRAY_ASSERTIONS ? " Further ones are not listed." : "");
    void host.emit({ type: "diagnostic", phase: "late_assertion", message, ...(from !== undefined ? { case: from } : {}) }).catch(() => {});
  };
}

/** Locator actions and one-shot reads, as the trace names them: `page.<verb> [#instance] selector`. */
const LOCATOR_ACTION = /^page\.(?:click|fill|type|press|waitFor|count|isVisible|isEnabled|textContent|inputValue|getAttribute)(?: #(\S+))?/;

/**
 * Whether the page looked hidden explains a failure only when a locator
 * failed; and when the locator's page was not the current one, that is the
 * explanation instead.
 */
function uiFailureNote(page: FailurePage, report: ReportError, error: unknown, fixture: LiveFixture): FailurePage {
  const { hidden, ...rest } = page;
  const asserted = error && typeof error === "object" ? fixture.locatorFailures.get(error) : undefined;
  const acted = report.failedAction ? LOCATOR_ACTION.exec(report.failedAction) : null;
  if (report.phase === "contract" || (asserted === undefined && !acted)) return rest;
  // `#foo` may be a CSS id selector on the current page, not a bound instance.
  const actedOn = acted?.[1] !== undefined && fixture.boundPages.has(acted[1]) ? acted[1] : null;
  const target = asserted !== undefined ? asserted : actedOn;
  if (target !== null && page.instanceId && target !== page.instanceId) {
    return { ...rest, hidden: `the locator's page #${target} was not the current page` };
  }
  return hidden ? { ...rest, hidden } : rest;
}

/** Attach failure evidence; resolves to the page that was current, if known. */
async function captureForensics(fixture: LiveFixture): Promise<FailurePage | undefined> {
  try {
    // Evidence takes the page as it is, a web view still loading included.
    const shot = await fixture.raw.page.screenshot({ allowNotReady: true });
    const payload = encodeScreenshot(shot);
    if (payload) {
      await fixture.attachRaw("failure.png", payload, "failure_evidence");
    }
  } catch {
    // Screenshot is best-effort.
  }

  let route: unknown;
  let info: unknown;
  try {
    route = await fixture.raw.nav.current();
  } catch {
    route = undefined;
  }
  try {
    info = await fixture.raw.info();
  } catch {
    info = undefined;
  }
  let visibility: PageVisibility | undefined;
  try {
    visibility = pageVisibility(await fixture.raw.page.eval({
      script: VISIBILITY_PROBE_SCRIPT, timeoutMs: VISIBILITY_PROBE_BUDGET_MS }));
  } catch {
    visibility = undefined;
  }
  const forensics = {
    route,
    info,
    step: fixture.currentStepPath() ?? null,
    visibility: visibility ?? null,
  };
  await fixture.attachRaw("forensics.json", forensics, "failure_evidence");

  const logs = await fixtureHostLogs();
  if (logs !== undefined) {
    await fixture.attachRaw("logs.txt", logs, "failure_evidence");
  }
  const page = toFailurePage(route);
  const hidden = hiddenCause(visibility?.note);
  return page && hidden ? { ...page, hidden } : page;
}

async function fixtureHostLogs(): Promise<string | undefined> {
  const host = resolveHost();
  return host.logs();
}

function encodeScreenshot(shot: unknown): { mimeType: string; base64: string } | undefined {
  if (!shot || typeof shot !== "object") return undefined;
  const record = shot as { base64?: unknown; mimeType?: unknown };
  if (typeof record.base64 !== "string") return undefined;
  return { mimeType: "image/png", base64: record.base64 };
}

function reset(): void {
  specs.length = 0;
  fileConfigs.length = 0;
  setActiveOpenApi(undefined);
  hooks.length = 0;
  afterHooks.length = 0;
  resetHooks.length = 0;
  trackSurface = false;
  fileSkips.clear();
  skipUnused = [];
  forceRelaunchNext = false;
  uninstallPendingTracker();
  unfenceGlobalAutomation();
  restoreRawAuthority();
  clearInline();
  setExpectScope();
  setStrayAssertionSink();
}

const controller: LingxiaTestController = {
  run,
  list,
  version: VERSION,
  reset,
};

if (!globalThis.__LINGXIA_TEST__) {
  Object.defineProperty(globalThis, "__LINGXIA_TEST__", {
    value: controller,
    enumerable: false,
    configurable: false,
    writable: false,
  });
}

export { test, expect, run, list, reset, resolvedId, trackPublicSurface, skipTestFiles };
export type { TestOptions, TestBody, Fixture };

/** Bound on the capture driver calls a contract check makes. */
const CONTRACT_CALL_MS = 5_000;

const pageEvents = new PageEventReader();

function pageHealthSummary(cases: readonly CaseRecord[], outside: PageHealthSummary["outside"], late: PageHealthSummary["late"]): PageHealthSummary | undefined {
  let events = 0;
  let failed = 0;
  for (const entry of cases) {
    const graded = entry.page_health?.events.filter((event) => !event.expected && !event.opted_out && !event.late).length ?? 0;
    events += graded;
    if (entry.error?.code === "E_PAGE_HEALTH" || entry.error?.code === "E_UNEXPECTED_ERROR" || (graded > 0 && entry.status === "failed")) failed += 1;
  }
  if (events === 0 && outside.length === 0 && late.length === 0) return undefined;
  return { events, cases: failed, outside, late };
}
/** Newest captured response already checked, per run. */
let contractSeq = 0;

/**
 * Check the responses captured since the last spec: routed mismatches come
 * back as violations, the real server's as warnings (also a diagnostic).
 */
async function checkContract(
  ledger: ContractLedger,
  fixture: LiveFixture,
  id: string,
  host: ResolvedHost,
): Promise<NonNullable<CaseRecord["contract"]> | undefined> {
  let records;
  try {
    records = await within(Promise.resolve(fixture.raw.network.responses({ since: contractSeq, waitMs: 2500 })), CONTRACT_CALL_MS,
      "reading captured responses timed out");
  } catch (readError) {
    await host.emit({ type: "diagnostic", phase: "contract",
      message: `${id}: captured responses could not be read: ${readError instanceof Error ? readError.message : String(readError)}` });
    throw readError;
  }
  for (const record of records) contractSeq = Math.max(contractSeq, record.seq);
  if (records.length === 0) return undefined;
  const result = ledger.checkSpec(id, records);
  for (const warning of result.warnings.slice(0, 3)) {
    const first = warning.issues[0];
    await host.emit({ type: "diagnostic", phase: "contract",
      message: `${id}: ${warning.operation} → ${warning.status} from the server does not match ${warning.schema}` +
        (first ? ` (at ${first.path || "/"}: ${first.message})` : "") });
  }
  return result;
}

async function within<T>(task: Promise<T>, ms: number, message: string): Promise<T> {
  let handle: unknown;
  try {
    return await Promise.race([task, new Promise<never>((_, reject) => {
      handle = runnerSetTimeout(() => reject(new TimeoutError(message)), ms);
    })]);
  } finally { if (handle !== undefined) runnerClearTimeout(handle); }
}

/**
 * `control.locations`, sent for `lxdev test FILE:LINE`: every entry file,
 * mapped to the line ranges of the spec calls it selects, or `null` for the
 * whole file. A spec registered from any other file is not selected.
 */
type Locations = Map<string, Array<[number, number]> | null>;

function parseLocations(raw: string | undefined): Locations | undefined {
  if (raw === undefined) return undefined;
  const parsed: unknown = JSON.parse(raw);
  if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
    throw new Error(`the host's locations control is not an object: ${JSON.stringify(raw)}`);
  }
  const out: Locations = new Map();
  for (const [file, ranges] of Object.entries(parsed as Record<string, unknown>)) {
    if (ranges !== null && !(Array.isArray(ranges) && ranges.every((r) =>
      Array.isArray(r) && r.length === 2 && r.every((n) => Number.isInteger(n))))) {
      throw new Error(`the host's locations control has a bad range for ${file}`);
    }
    out.set(normalizeFile(file), ranges as Array<[number, number]> | null);
  }
  return out;
}

function normalizeFile(file: string): string {
  return file.replace(/\\/g, "/");
}

function atLocation(source: { file: string; line: number }, locations: Locations): boolean {
  const file = normalizeFile(source.file);
  if (!locations.has(file)) return false;
  const ranges = locations.get(file);
  return ranges === null || ranges!.some(([from, to]) => source.line >= from && source.line <= to);
}

/** `lxdev test list`: the selection, with nothing run. */
function listing(listed: ListedSpec[]): ProtocolReport {
  return {
    schema_version: 1,
    framework: { name: PACKAGE_NAME, version: VERSION },
    meta: { started_at: new Date().toISOString(), duration_ms: 0, args: {} },
    partial: false,
    filtered: true,
    total: 0, passed: 0, failed: 0, skipped: 0, xfail: 0, xpass: 0, timeout: 0,
    duration_ms: 0,
    cases: [],
    listed,
  };
}

function stableHash(value: string): number {
  let hash = 2166136261;
  for (let i = 0; i < value.length; i++) hash = Math.imul(hash ^ value.charCodeAt(i), 16777619);
  return hash >>> 0;
}
