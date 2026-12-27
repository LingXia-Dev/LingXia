import type { HostRunAutomation, PageEvent } from "@lingxia/logic/automation";
import type { CasePageHealth, PageHealthEvent } from "./report-types.js";
import type { ErrorLogMatch, PageFailureMatch, PageHealthOptions } from "./types.js";

/** Bounds each read of the host's page events. */
export const PAGE_EVENTS_CALL_MS = 5_000;

const CHECKS = ["events", "frameGap", "blank"] as const;
type Check = typeof CHECKS[number];

const OPT_OUT_KIND: Partial<Record<PageEvent["kind"], Check>> = { frame_gap: "frameGap", blank_page: "blank" };

/** Throws on a malformed `expectPageFailure`, `pageHealth` or `expectErrors`. */
export function validatePageHealthOptions(
  expect: unknown,
  health: unknown,
  errors: unknown,
  where: string,
): void {
  if (errors !== undefined) {
    const ok = Array.isArray(errors) && errors.length > 0
      && errors.every((entry) => entry instanceof RegExp || (typeof entry === "string" && entry.length > 0));
    if (!ok) throw new TypeError(`${where} expectErrors must be a non-empty array of RegExps or non-empty strings`);
  }
  if (expect !== undefined && !(expect instanceof RegExp) && !(typeof expect === "string" && expect.length > 0)) {
    const ok = expect !== null && typeof expect === "object" && !Array.isArray(expect)
      && Object.keys(expect).every((key) => key === "code" || key === "page")
      && ((expect as { code?: unknown }).code !== undefined || (expect as { page?: unknown }).page !== undefined)
      && ["code", "page"].every((key) => {
        const value = (expect as Record<string, unknown>)[key];
        return value === undefined || value instanceof RegExp || (typeof value === "string" && value.length > 0);
      });
    if (!ok) throw new TypeError(`${where} expectPageFailure must be a RegExp, a code, or { code?, page? }`);
  }
  if (health !== undefined) {
    const ok = health !== null && typeof health === "object" && !Array.isArray(health)
      && Object.entries(health).every(([key, value]) => (key === "frameGap" || key === "blank") && value === false);
    if (!ok) throw new TypeError(`${where} pageHealth takes only { frameGap?: false, blank?: false }`);
  }
}

function test(pattern: RegExp | string, value: string | undefined): boolean {
  if (value === undefined) return false;
  if (typeof pattern === "string") return pattern === value;
  pattern.lastIndex = 0;
  return pattern.test(value);
}

/** Whether `event` is the failure the test declared. */
export function matchesPageFailure(match: PageFailureMatch, event: PageEvent): boolean {
  if (match instanceof RegExp) return test(match, `${event.kind} ${event.code ?? ""} ${event.message}`);
  if (typeof match === "string") return event.code === match;
  if (match.code !== undefined && !test(match.code, event.code)) return false;
  if (match.page !== undefined && !test(match.page, event.page)) return false;
  return true;
}

function describeMatch(match: PageFailureMatch): string {
  if (match instanceof RegExp || typeof match === "string") return String(match);
  return JSON.stringify({ code: match.code?.toString(), page: match.page?.toString() });
}

export function describeEvent(event: PageEvent | PageHealthEvent): string {
  const where = [("atMs" in event ? event.appId : event.app_id), event.page, event.surface].filter(Boolean).join(" ");
  if (event.kind === "error_log") return `${event.source ?? "host"} error${where ? ` on ${where}` : ""}: ${event.message}`;
  const code = event.code ? ` ${event.code}` : "";
  return `${event.kind}${code} on ${where}: ${event.message}`;
}

/** A page problem the test did not declare. */
export class PageHealthError extends Error {
  override readonly name = "PageHealthError";
  readonly code = "E_PAGE_HEALTH";
}

/** An error log record the test did not declare. */
export class UnexpectedErrorLogError extends Error {
  override readonly name = "UnexpectedErrorLogError";
  readonly code = "E_UNEXPECTED_ERROR";
}

function matchesErrorLog(match: ErrorLogMatch, event: PageEvent): boolean {
  if (typeof match === "string") return event.message.includes(match);
  match.lastIndex = 0;
  return match.test(event.message);
}

function listEvents(head: string, events: readonly PageEvent[]): string[] {
  const lines = [head, ...events.slice(0, 5).map((event) => `  ${describeEvent(event)}`)];
  if (events.length > 5) lines.push(`  …and ${events.length - 5} more`);
  return lines;
}

/** A test's time on the page events' clock; `to` once its events were graded. */
export interface TestWindow<T> {
  owner: T;
  from: number;
  to?: number;
}

/**
 * Takes out the gaps that began in a test that is over: the frame that ends a gap reports it, and
 * may come in a later test. What began between two tests is left to who reads it.
 */
export function partLate<T>(events: readonly PageEvent[], windows: readonly TestWindow<T>[]): {
  rest: PageEvent[];
  late: Array<{ owner: T; event: PageEvent }>;
} {
  const rest: PageEvent[] = [];
  const late: Array<{ owner: T; event: PageEvent }> = [];
  for (const event of events) {
    const began = event.gapMs === undefined ? undefined : event.atMs - event.gapMs;
    const window = began === undefined ? undefined : [...windows].reverse().find((each) => each.from <= began);
    if (window?.to !== undefined && began! <= window.to) late.push({ owner: window.owner, event });
    else rest.push(event);
  }
  return { rest, late };
}

/** Reads the host's run-wide page events from where the last read stopped. */
export class PageEventReader {
  private seq = 0;
  /** `false` once the host answered that it has no page events. */
  available = true;

  reset(): void {
    this.seq = 0;
    this.available = true;
  }

  async read(root: () => HostRunAutomation): Promise<{ events: PageEvent[]; dropped: number } | undefined> {
    if (!this.available) return undefined;
    const driver = (() => {
      try { return root().pageEvents; } catch { return undefined; }
    })();
    if (!driver || typeof driver.read !== "function") {
      this.available = false;
      return undefined;
    }
    let handle: unknown;
    try {
      const result = await Promise.race([
        Promise.resolve(driver.read({ since: this.seq })),
        new Promise<never>((_, reject) => {
          handle = setTimeout(() => reject(new Error("reading page events timed out")), PAGE_EVENTS_CALL_MS);
        }),
      ]);
      for (const event of result.events) this.seq = Math.max(this.seq, event.seq);
      return { events: result.events, dropped: result.dropped ?? 0 };
    } finally {
      clearTimeout(handle as ReturnType<typeof setTimeout>);
    }
  }
}

/**
 * Grades one attempt's page events. Undeclared events fail it; with
 * `expectPageFailure`, every page event must match and one must occur, and
 * with `expectErrors` every `error_log` record must match an entry and every
 * entry a record. Events of an opted-out check are recorded, not graded.
 */
export function gradePageHealth(
  read: { events: PageEvent[]; dropped: number } | undefined,
  expect: PageFailureMatch | undefined,
  health: PageHealthOptions | undefined,
  expectErrors?: readonly ErrorLogMatch[],
): { record: CasePageHealth; error?: PageHealthError; errorLog?: UnexpectedErrorLogError } {
  const optedOut = CHECKS.filter((check) => health?.[check as keyof PageHealthOptions] === false);
  const events = read?.events ?? [];
  const graded: PageHealthEvent[] = [];
  const unexpected: PageEvent[] = [];
  const unexpectedErrors: PageEvent[] = [];
  const unmatchedErrors = new Set(expectErrors ?? []);
  let matched = 0;
  for (const event of events) {
    const optOut = OPT_OUT_KIND[event.kind];
    const skipped = optOut !== undefined && optedOut.includes(optOut);
    let expected: boolean;
    if (event.kind === "error_log") {
      const hits = (expectErrors ?? []).filter((match) => matchesErrorLog(match, event));
      for (const hit of hits) unmatchedErrors.delete(hit);
      expected = hits.length > 0;
      if (!expected) unexpectedErrors.push(event);
    } else {
      expected = !skipped && expect !== undefined && matchesPageFailure(expect, event);
      if (expected) matched += 1;
      else if (!skipped) unexpected.push(event);
    }
    graded.push({
      seq: event.seq,
      run_ms: event.atMs,
      ...(event.appId !== undefined ? { app_id: event.appId } : {}),
      ...(event.page !== undefined ? { page: event.page } : {}),
      ...(event.instance !== undefined ? { instance: event.instance } : {}),
      ...(event.surface !== undefined ? { surface: event.surface } : {}),
      kind: event.kind,
      ...(event.code !== undefined ? { code: event.code } : {}),
      message: event.message,
      ...(event.gapMs !== undefined ? { gap_ms: event.gapMs } : {}),
      ...(event.source !== undefined ? { source: event.source } : {}),
      ...(event.target !== undefined ? { target: event.target } : {}),
      expected,
      ...(skipped ? { opted_out: true } : {}),
    });
  }
  const record: CasePageHealth = {
    events: graded,
    dropped: read?.dropped ?? 0,
    checks: read ? CHECKS.filter((check) => !optedOut.includes(check)) : [],
    opted_out: optedOut,
    ...(read ? {} : { unavailable: true }),
  };
  if (!read) return { record };
  const lines: string[] = [];
  if (unexpected.length > 0) {
    lines.push(...listEvents(unexpected.length === 1 ? "A page failed during the test:" : `${unexpected.length} page failures during the test:`, unexpected));
    if (expect !== undefined) lines.push(`expectPageFailure ${describeMatch(expect)} does not match them.`);
  } else if (expect !== undefined && matched === 0) {
    lines.push(`expectPageFailure ${describeMatch(expect)}: no page failed during the test.`);
  }
  // Hundreds of events in one test are a failure even if the lost ones matched.
  if (record.dropped > 0) lines.push(`${record.dropped} page events were lost to the host's bound.`);
  const errorLines: string[] = [];
  if (unexpectedErrors.length > 0) {
    errorLines.push(...listEvents(unexpectedErrors.length === 1 ? "The host logged an error during the test:" : `The host logged ${unexpectedErrors.length} errors during the test:`, unexpectedErrors));
    errorLines.push(expectErrors === undefined
      ? "Fix it, or declare it with expectErrors if the test causes it on purpose."
      : "expectErrors does not match them.");
  }
  for (const match of unmatchedErrors) errorLines.push(`expectErrors ${typeof match === "string" ? JSON.stringify(match) : String(match)}: no such error was logged during the test.`);
  return {
    record,
    ...(lines.length > 0 ? { error: new PageHealthError(lines.join("\n")) } : {}),
    ...(errorLines.length > 0 ? { errorLog: new UnexpectedErrorLogError(errorLines.join("\n")) } : {}),
  };
}
