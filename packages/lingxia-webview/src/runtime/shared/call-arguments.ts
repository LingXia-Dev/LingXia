const isSignal = (value: unknown): value is AbortSignal =>
  typeof AbortSignal !== "undefined" && value instanceof AbortSignal;
const isPlain = (value: unknown): value is Record<string, unknown> =>
  !!value && typeof value === "object" && Object.getPrototypeOf(value) === Object.prototype;

/** Only the second position is configuration. Catch old untyped callers before JSON drops a signal. */
function callSignal(payload: unknown, options: unknown): AbortSignal | undefined {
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

/**
 * A DOM or framework event, in this realm or another. A JSON payload never
 * carries methods, so event methods tell the two apart.
 */
function isEventLike(value: unknown): boolean {
  if (typeof Event !== "undefined" && value instanceof Event) return true;
  if (!value || typeof value !== "object") return false;
  const event = value as { preventDefault?: unknown; stopPropagation?: unknown };
  return typeof event.preventDefault === "function" && typeof event.stopPropagation === "function";
}

/** A sole event supplies portable data. A trailing event belongs to the host callback. */
export function callArguments(args: unknown[]): { params: unknown; signal?: AbortSignal } {
  if (args.length > 2) throw new TypeError("A page action takes a payload and optional cancellation options");
  const [first, second] = args;
  let params = first;
  if (isEventLike(first)) {
    const event = first as { type?: unknown; detail?: unknown };
    params = typeof event.type === "string" && "detail" in event
      ? { type: event.type, detail: event.detail }
      : undefined;
  }
  return { params, signal: callSignal(params, isEventLike(second) ? undefined : second) };
}
