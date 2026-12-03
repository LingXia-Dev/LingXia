import { isEqual, objectContaining } from "./equal.js";
import { firstDifference, formatValue } from "./format.js";
import { activeOpenApi, type SchemaTarget } from "./openapi.js";
import { formatIssues } from "./schema.js";
import { decodePng, dominantColour, type PixelRegion } from "./png.js";
import { displayLocation, parseFrames, resolveOrigin } from "./ids.js";
import type { Expect, ExpectOptions, FunctionMatchers, Locator, LocatorMatchers, Matchers, RetryMatchers } from "./types.js";

/** `toShowContent` options. */
export interface ShowContentOptions {
  /** The part of the screenshot to read, in its pixels; default the whole of it. */
  region?: PixelRegion;
  /** The screenshot's pixels per point: ink is an area the user sees, whatever the window's size. */
  scale: number;
  /** Fails under this much area, in square points, off the region's main colour (default 1500). */
  minInk?: number;
  /** Per-channel distance (0-255) still counted as the dominant colour (default 10). */
  tolerance?: number;
}

declare module "./types.js" {
  interface Matchers<T> {
    /**
     * A screenshot (`{ base64 }` of an 8-bit RGB/RGBA PNG) shows content in `region`: at least
     * `minInk` square points off its main colour. A blank page fails, naming that colour. Await it.
     */
    toShowContent(options: ShowContentOptions): Promise<void>;
  }
}

export interface LoggedAssertion {
  matcher: string;
  expected: string;
  actual: string;
  passed: boolean;
  target?: string;
  message?: string;
  location?: string;
  duration_ms?: number;
  difference?: string;
}

/**
 * The running spec, as `expect` needs it: to record assertions, and to run
 * the retrying forms (`expect(locator)`, `expect.poll`) inside its budget.
 */
export interface ExpectScope {
  note(entry: LoggedAssertion): void;
  locator(locator: Locator, message?: string): LocatorMatchers;
  poll(read: () => unknown, options: ExpectOptions | undefined): RetryMatchers<unknown>;
}

let activeScope: ExpectScope | undefined;
let assertionSilence = 0;
let assertionMeta: Pick<LoggedAssertion, "target" | "message" | "location"> | undefined;
/** Where an assertion goes that ran while no spec was running. */
let straySink: ((entry: LoggedAssertion) => void) | undefined;

/** The spec `expect` reports to; `undefined` between specs. */
export function setExpectScope(scope?: ExpectScope): void {
  activeScope = scope;
}

/**
 * During a run, assertions made while no spec runs — a continuation of a
 * spec the run already finished — are handed here instead of to whichever
 * spec runs next.
 */
export function setStrayAssertionSink(sink?: (entry: LoggedAssertion) => void): void {
  straySink = sink;
}

export function pushAssertionSilence(): void {
  assertionSilence += 1;
}

export function popAssertionSilence(): void {
  assertionSilence = Math.max(0, assertionSilence - 1);
}

function recordAssertion(entry: LoggedAssertion): void {
  if (assertionSilence > 0) return;
  const record = { ...entry, ...assertionMeta };
  if (activeScope) activeScope.note(record);
  else straySink?.(record);
}

/** Bind one synchronous value matcher to the authored expect call. */
function annotateMatchers<M extends object>(matchers: M, meta: NonNullable<typeof assertionMeta>): M {
  return new Proxy(matchers, {
    get(target, key, receiver) {
      const value = Reflect.get(target, key, receiver);
      if (key === "not" && value && typeof value === "object") return annotateMatchers(value, meta);
      if (key === "then" || typeof value !== "function") return value;
      return (...args: unknown[]) => {
        const previous = assertionMeta;
        assertionMeta = meta;
        try {
          return Reflect.apply(value, target, args);
        } catch (error) {
          if (meta.message && error instanceof AssertionError) error.message = `${meta.message}\n${error.message}`;
          throw error;
        } finally {
          assertionMeta = previous;
        }
      };
    },
  });
}

export class AssertionError extends Error {
  override readonly name = "AssertionError";
  readonly matcher: string;
  readonly actual: unknown;
  readonly expected: unknown;
  /** `E_TIMEOUT` when a retrying assertion ran out of time. */
  readonly code?: "E_TIMEOUT";

  constructor(matcher: string, actual: unknown, expected: unknown, message: string, code?: "E_TIMEOUT") {
    super(message);
    this.matcher = matcher;
    this.actual = actual;
    this.expected = expected;
    if (code) this.code = code;
  }
}


function contains(actual: unknown, expected: unknown): boolean {
  if (typeof actual === "string") return actual.includes(String(expected));
  if (Array.isArray(actual)) return actual.some((item) => isEqual(item, expected));
  return false;
}

function matches(actual: unknown, expected: string | RegExp): boolean {
  const text = typeof actual === "string" ? actual : formatValue(actual);
  return typeof expected === "string" ? text.includes(expected) : expected.test(text);
}

function message(
  matcher: string,
  actual: unknown,
  expected: unknown,
  inverted: boolean,
  extra?: string,
): string {
  const lines = [
    inverted ? `expect(received).not.${matcher}` : `expect(received).${matcher}`,
    extra ?? "",
    `Expected: ${inverted ? "not " : ""}${formatValue(expected)}`,
    `Received: ${formatValue(actual)}`,
    !inverted && ["toBe", "toEqual"].includes(matcher)
      ? firstDifference(expected, actual) ?? "" : "",
  ].filter((line) => line.length > 0);
  return lines.join("\n");
}

function settle(
  matcher: string,
  actual: unknown,
  expected: unknown,
  inverted: boolean,
  pass: boolean,
  extra?: string,
): void {
  const ok = pass !== inverted;
  recordAssertion({
    matcher: inverted ? `not.${matcher}` : matcher,
    expected: inverted ? `not ${formatValue(expected)}` : formatValue(expected),
    actual: formatValue(actual),
    passed: ok,
    difference: !ok && !inverted && ["toBe", "toEqual"].includes(matcher)
      ? firstDifference(expected, actual) : undefined,
  });
  if (!ok) fail(matcher, actual, expected, inverted, extra);
}

function fail(
  matcher: string,
  actual: unknown,
  expected: unknown,
  inverted: boolean,
  extra?: string,
): never {
  throw new AssertionError(
    inverted ? `not.${matcher}` : matcher,
    actual,
    expected,
    message(matcher, actual, expected, inverted, extra),
  );
}

const hex = (rgb: number[]) => `#${rgb.map((value) => value.toString(16).padStart(2, "0")).join("")}`;
const percent = (share: number) => `${(Math.floor(share * 1000) / 10).toFixed(1)}%`;

async function showContent(
  actual: unknown,
  inverted: boolean,
  options: ShowContentOptions | undefined,
  meta: typeof assertionMeta,
): Promise<void> {
  const matcher = "toShowContent";
  // Recorded after the decode, when the authored call's meta is no longer current.
  const note = (entry: LoggedAssertion) => {
    const previous = assertionMeta;
    assertionMeta = meta;
    try {
      recordAssertion(entry);
    } finally {
      assertionMeta = previous;
    }
  };
  // About two words of body text: a sparse page's single line passes, a blank page under the
  // host's own navigation bar (its title and divider, ~1100 pt²) does not.
  const minInk = options?.minInk ?? 1500;
  const scale = options?.scale;
  const tolerance = options?.tolerance ?? 10;
  const base64 = (actual as { base64?: unknown } | null | undefined)?.base64;
  let reading: ReturnType<typeof dominantColour> | undefined;
  let pixels = 0;
  let broken: string | undefined;
  if (typeof base64 !== "string") broken = "received value must be a screenshot: { base64 } of a PNG";
  else if (!(typeof scale === "number" && scale > 0 && Number.isFinite(scale))) broken = "scale must be the screenshot's pixels per point";
  else if (!(minInk > 0 && Number.isFinite(minInk))) broken = "minInk must be a positive area in square points";
  else {
    try {
      const image = await decodePng(base64);
      const area = options?.region;
      reading = dominantColour(image, area, tolerance);
      pixels = area ? area.width * area.height : image.width * image.height;
    } catch (error) {
      broken = error instanceof Error ? error.message : String(error);
    }
  }
  const region = options?.region ? `region ${JSON.stringify(options.region)}` : "the screenshot";
  const expected = `${region} with ${minInk} pt² or more off one colour (within ${tolerance})`;
  if (!reading) {
    // An unreadable picture is a broken assertion: it fails under `.not` too.
    note({ matcher: inverted ? `not.${matcher}` : matcher, expected, actual: broken ?? "", passed: false });
    throw new AssertionError(inverted ? `not.${matcher}` : matcher, actual, expected, `expect(received).${matcher}: ${broken}`);
  }
  const { colour, share, samples } = reading;
  const ink = Math.round((1 - share) * pixels / (scale! * scale!));
  const shown = `${ink} pt² off rgb(${colour.join(", ")}) ${hex(colour)}, which is ${percent(share)} of ${samples} sampled pixels`;
  const pass = ink >= minInk;
  note({ matcher: inverted ? `not.${matcher}` : matcher, expected: inverted ? `not ${expected}` : expected, actual: shown, passed: pass !== inverted });
  if (pass === inverted) {
    throw new AssertionError(inverted ? `not.${matcher}` : matcher, shown, expected, [
      inverted ? `expect(received).not.${matcher}` : `expect(received).${matcher}`,
      inverted ? `${region} shows content` : `${region} is blank: one colour, rgb(${colour.join(", ")}) ${hex(colour)}`,
      `Expected: ${inverted ? "under" : "at least"} ${minInk} pt² off one colour (within ${tolerance})`,
      `Received: ${shown}`,
    ].join("\n"));
  }
}

function isComparable(value: unknown): value is number {
  return typeof value === "number" && !Number.isNaN(value);
}

function createMatchers<T>(actual: T, inverted: boolean): Matchers<T> {
  const compare = (
    matcher: string,
    expected: number,
    pass: (actual: number, expected: number) => boolean,
  ) => {
    if (!isComparable(actual) || !isComparable(expected)) {
      // Comparing a non-number is a broken assertion, not a threshold that was
      // missed, so it fails even under `.not` -- otherwise a misspelled field
      // reads as "correctly not greater" and the spec passes on nothing.
      // Logged under the matcher the spec actually wrote, `.not` included.
      recordAssertion({
        matcher: inverted ? `not.${matcher}` : matcher,
        expected: formatValue(expected),
        actual: formatValue(actual),
        passed: false,
      });
      fail(matcher, actual, expected, inverted, "both values must be numbers");
    }
    settle(matcher, actual, expected, inverted, pass(actual, expected));
  };

  const self = {
    get not(): Matchers<T> {
      return createMatchers(actual, !inverted);
    },
    toBe(expected: unknown) {
      settle("toBe", actual, expected, inverted, Object.is(actual, expected));
    },
    toEqual(expected: unknown) {
      settle("toEqual", actual, expected, inverted, isEqual(actual, expected));
    },
    toContain(expected: unknown) {
      settle("toContain", actual, expected, inverted, contains(actual, expected));
    },
    toContainEqual(expected: unknown) {
      if (!Array.isArray(actual)) {
        // A non-array is a broken assertion: it fails under `.not` too.
        recordAssertion({ matcher: inverted ? "not.toContainEqual" : "toContainEqual", expected: formatValue(expected), actual: formatValue(actual), passed: false });
        fail("toContainEqual", actual, expected, inverted, "received value must be an array");
      }
      settle("toContainEqual", actual, expected, inverted, actual.some((item) => isEqual(item, expected)));
    },
    toMatch(expected: string | RegExp) {
      settle("toMatch", actual, expected, inverted, matches(actual, expected));
    },
    toBeTruthy() {
      settle("toBeTruthy", actual, true, inverted, Boolean(actual));
    },
    toBeFalsy() {
      settle("toBeFalsy", actual, false, inverted, !actual);
    },
    toBeDefined() {
      settle("toBeDefined", actual, undefined, inverted, actual !== undefined);
    },
    toBeUndefined() {
      settle("toBeUndefined", actual, undefined, inverted, actual === undefined);
    },
    toBeNull() {
      settle("toBeNull", actual, null, inverted, actual === null);
    },
    toBeInstanceOf(expected: Function) {
      const pass = actual instanceof (expected as new (...args: never[]) => unknown);
      settle("toBeInstanceOf", actual, expected, inverted, pass);
    },
    toHaveLength(expected: number) {
      const length = (actual as { length?: unknown } | null | undefined)?.length;
      if (typeof length !== "number") {
        recordAssertion({ matcher: inverted ? "not.toHaveLength" : "toHaveLength", expected: formatValue(expected), actual: formatValue(actual), passed: false });
        fail("toHaveLength", actual, expected, inverted, "received value must have a numeric length");
      }
      settle("toHaveLength", length, expected, inverted, length === expected);
    },
    toBeGreaterThan(expected: number) {
      compare("toBeGreaterThan", expected, (a, b) => a > b);
    },
    toBeGreaterThanOrEqual(expected: number) {
      compare("toBeGreaterThanOrEqual", expected, (a, b) => a >= b);
    },
    toBeLessThan(expected: number) {
      compare("toBeLessThan", expected, (a, b) => a < b);
    },
    toBeLessThanOrEqual(expected: number) {
      compare("toBeLessThanOrEqual", expected, (a, b) => a <= b);
    },
    toMatchSchema(schema: SchemaTarget) {
      const index = activeOpenApi();
      let result: ReturnType<NonNullable<typeof index>["validate"]> | undefined;
      let broken: string | undefined;
      if (!index) {
        broken = "toMatchSchema needs an OpenAPI document: run `lxdev test --openapi <spec.yaml|json>`";
      } else {
        try {
          result = index.validate(actual, schema);
        } catch (error) {
          broken = error instanceof Error ? error.message : String(error);
        }
      }
      if (!result) {
        // A schema that cannot be found is a broken assertion, not a
        // mismatch: it fails under `.not` too.
        recordAssertion({
          matcher: inverted ? "not.toMatchSchema" : "toMatchSchema",
          expected: formatValue(schema),
          actual: formatValue(actual),
          passed: false,
        });
        throw new AssertionError(inverted ? "not.toMatchSchema" : "toMatchSchema", actual, schema, broken ?? "toMatchSchema failed");
      }
      const label = `${result.pointer} in ${result.document}`;
      const detail = result.issues.length > 0 ? `Schema mismatches:\n${formatIssues(result.issues)}` : undefined;
      settle("toMatchSchema", actual, label, inverted, result.issues.length === 0, detail);
    },
    toShowContent(options?: ShowContentOptions) {
      // The authored call's location and message, read before the decode lets other code run.
      const meta = assertionMeta;
      return showContent(actual, inverted, options, meta).catch((error: unknown) => {
        if (meta?.message && error instanceof AssertionError) error.message = `${meta.message}\n${error.message}`;
        throw error;
      });
    },
    toThrow(expected?: unknown) {
      if (typeof actual !== "function") {
        settle("toThrow", actual, expected, inverted, false, "received value must be a function");
        return;
      }
      let thrown: unknown;
      let didThrow = false;
      try {
        (actual as () => unknown)();
      } catch (error) {
        didThrow = true;
        thrown = error;
      }
      let pass = didThrow;
      if (pass && expected !== undefined) {
        const text = thrown instanceof Error ? thrown.message : String(thrown);
        if (typeof expected === "string") pass = text.includes(expected);
        else if (expected instanceof RegExp) pass = expected.test(text);
        else if (typeof expected === "function") pass = thrown instanceof expected;
        else pass = isEqual(thrown, expected);
      }
      settle("toThrow", thrown, expected, inverted, pass);
    },
  };
  // `then` is added where `expect` hands the matchers out (`refuseAwait`).
  return self as unknown as Matchers<T>;
}

/** `LOCATOR_BRAND` in `locator.ts`; read by key to keep this module free of it. */
const LOCATOR_BRAND = Symbol.for("lingxia.test.locator");

function isLocator(value: unknown): value is Locator {
  return typeof value === "object" && value !== null && (value as { [LOCATOR_BRAND]?: unknown })[LOCATOR_BRAND] === true;
}

function isThenable(value: unknown): boolean {
  return (typeof value === "object" || typeof value === "function") && value !== null &&
    typeof (value as { then?: unknown }).then === "function";
}

function truncateTarget(value: unknown): string {
  const text = typeof value === "function" ? value.name || "function" : formatValue(value);
  return text.length > 120 ? `${text.slice(0, 119)}…` : text;
}

function runningScope(api: string): ExpectScope {
  if (!activeScope) throw new Error(`${api} retries inside a test's budget; call it from a running test`);
  return activeScope;
}

/**
 * `expect(fn)`: `toThrow` calls it once. Any other matcher would compare the
 * function itself, which is never what a spec means: a read to retry is
 * `expect.poll(read)`.
 */
function functionMatchers(fn: unknown, inverted: boolean): FunctionMatchers {
  const matchers = createMatchers(fn, inverted);
  const out: Record<string, unknown> = {};
  for (const key of Object.keys(matchers)) {
    if (key === "not") continue;
    out[key] = key === "toThrow"
      ? matchers.toThrow
      : () => {
        throw new TypeError(`expect(fn).${key}: a function is only called by toThrow; to retry a read until it passes, use expect.poll(read)`);
      };
  }
  Object.defineProperty(out, "not", { get: () => functionMatchers(fn, !inverted), enumerable: true, configurable: true });
  return out as unknown as FunctionMatchers;
}

/**
 * Awaiting the matchers object itself checks nothing. Make it reject, naming
 * where `expect` was called, instead of passing silently.
 */
function refuseAwait<M extends object>(matchers: M, api: string, example: string, origin: Error): M {
  const not = Object.getOwnPropertyDescriptor(matchers, "not");
  if (not?.get) {
    const get = not.get;
    Object.defineProperty(matchers, "not", {
      get: () => refuseAwait(get.call(matchers) as object, api, example, origin),
      enumerable: not.enumerable,
      configurable: true,
    });
  }
  Object.defineProperty(matchers, "then", {
    value: (_resolve: unknown, reject?: (reason: unknown) => void) => {
      const at = resolveOrigin(parseFrames(origin.stack));
      const error = new TypeError(
        `${api} checks nothing until a matcher is called: ${example}\nat ${displayLocation(at.file, at.line, at.column)}`,
      );
      if (typeof reject === "function") reject(error);
      else throw error;
    },
    enumerable: false,
    configurable: true,
  });
  return matchers;
}

/**
 * The one assertion entry point: a locator retries its matcher until the
 * element passes, any other value is checked once, and `expect.poll(read)`
 * calls `read` until the matcher passes.
 */
export const expect: Expect = Object.assign(
  (subject: unknown, description?: string) => {
    const origin = new Error();
    if (description !== undefined && (typeof description !== "string" || description.trim() === "")) {
      throw new TypeError("expect(subject, message) needs a non-empty message");
    }
    if (isLocator(subject)) {
      return refuseAwait(runningScope("expect(locator)").locator(subject, description), "expect(locator)",
        "await expect(locator).toBeVisible()", origin);
    }
    if (isThenable(subject)) {
      throw new TypeError("expect(promise): await the value first, or retry a read with expect.poll(() => promise)");
    }
    const at = resolveOrigin(parseFrames(origin.stack));
    const meta = { target: truncateTarget(subject), message: description,
      location: displayLocation(at.file, at.line, at.column) };
    if (typeof subject === "function") {
      return annotateMatchers(refuseAwait(functionMatchers(subject, false), "expect(fn)", "expect(fn).toThrow()", origin), meta);
    }
    return annotateMatchers(refuseAwait(createMatchers(subject, false), "expect(value)", "expect(value).toBe(expected)", origin), meta);
  },
  {
    objectContaining,
    poll: (read: () => unknown, options?: ExpectOptions) => {
      const origin = new Error();
      if (typeof read !== "function") throw new TypeError("expect.poll(read) takes a function to call until the matcher passes");
      return refuseAwait(runningScope("expect.poll(read)").poll(read, options), "expect.poll(read)",
        "await expect.poll(read).toBe(expected)", origin);
    },
  },
) as Expect;

/** Check `actual` once; the fixture's own checks use it. */
export function check<T>(actual: T): Matchers<T> {
  return createMatchers(actual, false);
}

export function applyMatcher(
  matcher: string,
  actual: unknown,
  expected: unknown,
  inverted: boolean,
): void {
  const assertion = createMatchers(actual, inverted);
  switch (matcher) {
    case "toBe":
      assertion.toBe(expected);
      return;
    case "toEqual":
      assertion.toEqual(expected);
      return;
    case "toContain":
      assertion.toContain(expected);
      return;
    case "toContainEqual":
      assertion.toContainEqual(expected);
      return;
    case "toMatch":
      assertion.toMatch(expected as string | RegExp);
      return;
    case "toBeTruthy":
      assertion.toBeTruthy();
      return;
    case "toBeFalsy":
      assertion.toBeFalsy();
      return;
    case "toBeDefined":
      assertion.toBeDefined();
      return;
    case "toBeUndefined":
      assertion.toBeUndefined();
      return;
    case "toBeNull":
      assertion.toBeNull();
      return;
    case "toBeInstanceOf":
      assertion.toBeInstanceOf(expected as Function);
      return;
    case "toHaveLength":
      assertion.toHaveLength(expected as number);
      return;
    case "toBeGreaterThan":
      assertion.toBeGreaterThan(expected as number);
      return;
    case "toBeGreaterThanOrEqual":
      assertion.toBeGreaterThanOrEqual(expected as number);
      return;
    case "toBeLessThan":
      assertion.toBeLessThan(expected as number);
      return;
    case "toBeLessThanOrEqual":
      assertion.toBeLessThanOrEqual(expected as number);
      return;
    default:
      throw new AssertionError(matcher, actual, expected, `Unknown matcher ${matcher}`);
  }
}

export { isEqual, contains, matches };
