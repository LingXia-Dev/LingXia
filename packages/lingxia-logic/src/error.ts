import type { LxReasonByCode } from './generated/logic.js';

/** Every code an `lx` call documents with `@throws`. */
export const LX_ERROR_CODES = [
  'E_ABORT',
  'E_ALREADY_EXISTS',
  'E_INTERNAL',
  'E_INVALID_ARG',
  'E_INVALID_DATA',
  'E_INVALID_STATE',
  'E_IO',
  'E_NETWORK',
  'E_NOT_FOUND',
  'E_NOT_SUPPORTED',
  'E_PERMISSION_DENIED',
  'E_QUOTA',
  'E_TIMEOUT',
] as const;

/** A closed union, so a mistyped literal in `error.code === …` is a type error. */
export type LxErrorCode = (typeof LX_ERROR_CODES)[number];

/** The `reason` values framework code `C` may carry; an app's own code has none of them. */
export type LxReasonOf<C extends string> = C extends LxErrorCode ? LxReasonByCode[C] : never;

/** Prefixes only LingXia defines codes under. */
type ReservedCode = `E_${string}` | `BRIDGE_${string}` | `VIEW_${string}`;

/**
 * `C` when it is an app's own code, upper snake case outside the `E_`, `BRIDGE_` and `VIEW_`
 * prefixes (`'OUT_OF_STOCK'`); `never` otherwise. Declare a page's codes in `definePage({ errors })`
 * so its View narrows them.
 */
export type AppErrorCode<C extends string> = C extends ReservedCode ? never : C extends Uppercase<C> ? C : never;

// `& {}` keeps the framework literals from being absorbed by `string`, so they still complete.
/** A code an `LxError` can carry: the framework's, or an app's own. */
export type ErrorCode = LxErrorCode | (string & {});

/**
 * What an `lx` call throws or rejects with, argument refusals included, so one `catch` handles it.
 * Branch on `code` with `isLxError`, never on `message`; a refusal is `E_INVALID_ARG` with
 * `data.argument`, `path`, `expected` and `got`:
 *
 * ```ts
 * async function pickFolder() {
 *   try {
 *     return await lx.pick.directory()
 *   } catch (e) {
 *     if (isLxError(e, 'E_NOT_SUPPORTED')) return null
 *     throw e
 *   }
 * }
 * ```
 */
export interface LxError<C extends string = LxErrorCode, D = unknown> extends Error {
  /** `'AbortError'` for `E_ABORT` and `'TimeoutError'` for `E_TIMEOUT`, as other code recognises them; else `'LxError'`. */
  readonly name: 'LxError' | 'AbortError' | 'TimeoutError';
  /** Plain English for a log line; it can change between releases. Show users text chosen by `code` and `reason`. */
  readonly message: string;
  /** What went wrong, stable across releases. */
  readonly code: C;
  /** Why it failed, where `code` alone does not say, such as `'locationPermissionDenied'`. */
  readonly reason?: LxReasonOf<C> | (string & {});
  /** Structured facts about the failure, such as the refused argument. */
  readonly data?: D;
}

/**
 * A failure as data, the shape that crosses to the View: what a channel's `close(error)` takes and
 * its close event carries, and what a page action's error is when the View receives it.
 */
export interface LxFailure<C extends string = ErrorCode, D = unknown> {
  /** What went wrong, stable across releases. */
  readonly code: C;
  /** Plain English for a log line. */
  readonly message: string;
  /** Why it failed, where `code` alone does not say. */
  readonly reason?: LxReasonOf<C> | (string & {});
  /** Structured facts about the failure. */
  readonly data?: D;
}

/** What an `LxError` carries besides its message; `code` is what a caller branches on. */
export interface LxErrorOptions<C extends string = ErrorCode, D = unknown> {
  /** What went wrong: a framework code, or the app's own (`'OUT_OF_STOCK'`). */
  code: C;
  /** Why, where `code` alone does not say. */
  reason?: LxReasonOf<C> | (string & {});
  /** Structured facts about the failure. */
  data?: D;
  /** The error that caused this one. */
  cause?: unknown;
}

/** A type error unless `C` is a framework code or an app's own. */
type ThrowableCode<C extends string> = C extends LxErrorCode
  ? unknown
  : [AppErrorCode<C>] extends [never]
    ? { 'LingXia type error': `'${C}' is not an error code: use an E_ code LingXia defines, or the app's own in upper snake case without E_, BRIDGE_ or VIEW_` }
    : unknown;

interface LxErrorConstructor {
  /**
   * An error as an `lx` call would raise it, or the app's own coded failure:
   * `throw new LxError('out of stock', { code: 'OUT_OF_STOCK', data: { sku } })`.
   */
  new <C extends string, D = unknown>(message: string, options: LxErrorOptions<C, D> & ThrowableCode<NoInfer<C>>): LxError<C, D>;
  /** The prototype every `lx` error shares, which `instanceof LxError` checks. */
  readonly prototype: LxError<ErrorCode>;
}

/** The class the Logic runtime builds every host error from; the same class elsewhere (Node tests). */
export const LxError: LxErrorConstructor =
  ((globalThis as Record<symbol, unknown>)[Symbol.for('lingxia.LxError')] as LxErrorConstructor | undefined) ??
  standaloneLxError();

const FRAMEWORK_CODES: ReadonlySet<unknown> = new Set(LX_ERROR_CODES);

/** Whether `code` is a framework code or fits the app-code grammar, which TS cannot state in full. */
function throwableCode(code: unknown): boolean {
  return FRAMEWORK_CODES.has(code) ||
    (typeof code === 'string' && /^[A-Z][A-Z0-9]*(_[A-Z0-9]+)*$/.test(code) && !/^(E|BRIDGE|VIEW)_/.test(code));
}

// Outside the Logic runtime (Node tests, mocks) the class checks every code it is given.
function standaloneLxError(): LxErrorConstructor {
  class LxError extends Error {
    // The host builds its errors as `new LxError(message)` and sets the fields after, so the
    // options are optional at run time though the type requires them.
    constructor(message: string, options?: LxErrorOptions) {
      super(message);
      if (!options) return;
      if (!throwableCode(options.code)) {
        const got = typeof options.code === 'string' ? options.code : typeof options.code;
        const refusal = new LxError(`'${got}' is not an error code: use an E_ code LingXia defines, or the app's own in upper snake case without E_, BRIDGE_ or VIEW_`);
        Object.assign(refusal, {
          code: 'E_INVALID_ARG',
          data: { argument: 2, path: 'code', expected: 'an LxErrorCode or an AppErrorCode', got },
        });
        throw refusal;
      }
      const self = this as unknown as Record<string, unknown>;
      self.code = options.code;
      if (options.reason !== undefined) self.reason = options.reason;
      if (options.data !== undefined) self.data = options.data;
      if ('cause' in options) self.cause = options.cause;
    }
  }
  Object.defineProperty(LxError.prototype, 'name', { value: 'LxError', writable: true, configurable: true });
  // Registered as the runtime registers its own, so the page runtime `mount` runs raises this class.
  Object.defineProperty(globalThis, Symbol.for('lingxia.LxError'), { value: LxError });
  return LxError as unknown as LxErrorConstructor;
}

/** The codes `isLxError` takes for `error`: those of a typed error, else any code. */
type CodeOf<E> = unknown extends E ? ErrorCode : E extends { readonly code: infer K extends string } ? K : never;

/**
 * Whether `error` is an `lx` rejection, a View failure or an app's coded failure, with `code` when
 * given: `isLxError(e, 'E_NOT_FOUND')`. On a typed error the code must be one it can carry, and the
 * match narrows `data`. It reads the shape, so it also sees one from another context or a mock.
 */
export function isLxError<E = unknown, C extends CodeOf<E> = CodeOf<E>>(
  error: E,
  code?: C,
): error is E & LxError<C> {
  const target = toRecord(error);
  const coded =
    error instanceof LxError ||
    Boolean(
      target &&
        typeof target.code === "string" &&
        /^[A-Z][A-Z0-9]*(_[A-Z0-9]+)*$/.test(target.code) &&
        typeof target.message === "string",
    );
  return coded && (code === undefined || target?.code === code);
}

function toRecord(value: unknown): Record<string, unknown> | null {
  if (typeof value !== "object" || value === null) return null;
  return value as Record<string, unknown>;
}

