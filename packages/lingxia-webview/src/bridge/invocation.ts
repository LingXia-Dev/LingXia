import type { LxChannel, LxError, LxStream } from "./types";
import { BRIDGE_ERROR } from "./types";

export type ParamsSource<T> = T | (() => T);

/** The one payload a method takes: `undefined` for none, `P | undefined` when optional. */
export type MethodParams<TMethod> = TMethod extends (...args: infer A) => any
  ? A extends []
    ? undefined
    : A extends [infer P]
      ? P
      : A extends [(infer P)?]
        ? P | undefined
        : never
  : never;

/** Whether calling `TMethod` needs its payload. */
export type RequiresParams<TMethod> = TMethod extends (...args: infer A) => any
  ? [] extends A
    ? false
    : true
  : never;

/** `params`, required exactly when the method requires its payload. */
export type ParamsOption<TMethod, TSource> = RequiresParams<TMethod> extends true
  ? { params: TSource }
  : { params?: TSource };

/** A hook's options argument: required when `params` is. */
export type OptionsArg<TMethod, TOptions> = RequiresParams<TMethod> extends true
  ? [options: TOptions]
  : [options?: TOptions];

export type StreamData<TMethod> =
  TMethod extends (...args: any[]) => LxStream<infer TData, any> ? TData : never;

export type StreamResult<TMethod> =
  TMethod extends (...args: any[]) => LxStream<any, infer TResult>
    ? TResult
    : never;

export type ChannelIn<TMethod> =
  TMethod extends (...args: any[]) => Promise<LxChannel<infer TIn, any>>
    ? TIn
    : never;

export type ChannelOut<TMethod> =
  TMethod extends (...args: any[]) => Promise<LxChannel<any, infer TOut>>
    ? TOut
    : never;

class BridgeLxError extends Error implements LxError {
  override name: LxError["name"];
  code: string;
  reason?: string;
  data?: unknown;

  constructor(code: string, message: string, reason?: string, data?: unknown) {
    super(message);
    this.name = code === "E_ABORT" ? "AbortError" : code === "E_TIMEOUT" ? "TimeoutError" : "LxError";
    this.code = code;
    if (reason !== undefined) this.reason = reason;
    if (data !== undefined) this.data = data;
  }
}

const CODE_GRAMMAR = /^[A-Z][A-Z0-9]*(_[A-Z0-9]+)*$/;

/**
 * Normalizes any rejection to an `LxError`. A value without a code is `E_INTERNAL`, and so is one
 * whose code is outside the grammar, with that code and its message in `data`.
 */
export function toLxError(err: unknown): LxError {
  if (err instanceof BridgeLxError) return err;
  if (err && typeof err === "object") {
    const source = err as { code?: unknown; message?: unknown; reason?: unknown; data?: unknown };
    const message =
      typeof source.message === "string" && source.message.trim() !== ""
        ? source.message
        : "Unknown error";
    if (typeof source.code !== "string" || source.code.trim() === "") {
      return new BridgeLxError("E_INTERNAL", message);
    }
    if (!CODE_GRAMMAR.test(source.code)) {
      return new BridgeLxError("E_INTERNAL", message, undefined, { code: source.code, message });
    }
    return new BridgeLxError(
      source.code,
      message,
      typeof source.reason === "string" ? source.reason : undefined,
      "data" in source ? source.data : undefined,
    );
  }
  const message =
    err instanceof Error ? err.message : typeof err === "string" ? err : "Unknown error";
  return new BridgeLxError("E_INTERNAL", message);
}

type CodeOf<E> = unknown extends E ? string : E extends { readonly code: infer K extends string } ? K : never;

/**
 * Whether `error` is an `LxError`, with `code` when given: `isLxError(e, "E_NOT_FOUND")`. On a
 * typed error (an action's `error`) the code must be one it can carry, and the match types `data`.
 */
export function isLxError<E = unknown, C extends CodeOf<E> = CodeOf<E>>(error: E, code?: C): error is E & LxError<C> {
  if (!error || typeof error !== "object") return false;
  const candidate = error as { code?: unknown; message?: unknown };
  // `@lingxia/logic/error`'s structural test. The bridge runtime is bundled from source at
  // `cargo build`, before any package is built, so it cannot import Logic's; a test keeps them equal.
  if (typeof candidate.code !== "string" || !CODE_GRAMMAR.test(candidate.code)) return false;
  if (typeof candidate.message !== "string") return false;
  return code === undefined || candidate.code === code;
}

export function resolveParams<T>(source?: ParamsSource<T>): T | undefined {
  if (typeof source === "function") {
    return (source as () => T)();
  }
  return source;
}

export function stableParamKey(value: unknown): string {
  if (value === undefined) return "undefined";
  try {
    return JSON.stringify(value) ?? "undefined";
  } catch {
    return String(value);
  }
}

export function invokeMethod<TMethod extends (...args: any[]) => any>(
  method: TMethod,
  params: unknown,
): ReturnType<TMethod> {
  if (params === undefined) {
    return method() as ReturnType<TMethod>;
  }
  return method(params) as ReturnType<TMethod>;
}

export function getMethodKey(method: unknown): string | undefined {
  if (typeof method !== "function") return undefined;
  const candidate = (method as { __funcName?: unknown }).__funcName;
  return typeof candidate === "string" && candidate !== "" ? candidate : undefined;
}
