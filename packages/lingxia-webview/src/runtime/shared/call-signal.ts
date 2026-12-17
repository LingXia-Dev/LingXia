const isSignal = (value: unknown): value is AbortSignal =>
  typeof AbortSignal !== "undefined" && value instanceof AbortSignal;
const isPlain = (value: unknown): value is Record<string, unknown> =>
  !!value && typeof value === "object" && Object.getPrototypeOf(value) === Object.prototype;

/** Only the second position is configuration. Catch old untyped callers before JSON drops a signal. */
export function callSignal(payload: unknown, options: unknown): AbortSignal | undefined {
  if (isSignal(payload) || (isPlain(payload) && isSignal(payload.signal))) {
    throw new TypeError("Pass cancellation options second: (undefined, { signal })");
  }
  if (options === undefined) return undefined;
  if (!isPlain(options) || Object.keys(options).some(key => key !== "signal") ||
      (options.signal !== undefined && !isSignal(options.signal))) {
    throw new TypeError("Page action options are { signal?: AbortSignal }");
  }
  return options.signal;
}
