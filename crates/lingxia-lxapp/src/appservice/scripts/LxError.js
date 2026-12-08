// Every `lx` error is named `LxError`, except `AbortError` and `TimeoutError`, the names
// other code checks to recognise a cancel or a timeout. The subclasses are internal.
// With `checkCodes`, `new LxError(message, { code })` refuses a code outside the grammar the
// published type states, which TS cannot express in full. The host fills in the framework's
// codes before evaluation.
((checkCodes) => {
  const FRAMEWORK = new Set(FRAMEWORK_CODES);
  const GRAMMAR = /^[A-Z][A-Z0-9]*(_[A-Z0-9]+)*$/;
  const RESERVED = /^(E|BRIDGE|VIEW)_/;
  const refuse = (code) => {
    const got = typeof code === 'string' ? code : typeof code;
    const error = new LxError(`'${got}' is not an error code: use an E_ code LingXia defines, or the app's own in upper snake case without E_, BRIDGE_ or VIEW_`);
    error.code = 'E_INVALID_ARG';
    error.data = { argument: 2, path: 'code', expected: 'an LxErrorCode or an AppErrorCode', got };
    return error;
  };
  // The host builds its errors as `new LxError(message)` and sets the fields after, so the
  // options are optional here though the published type requires them.
  class LxError extends Error {
    constructor(message, options) {
      super(message);
      if (!options) return;
      const code = options.code;
      if (checkCodes && !(FRAMEWORK.has(code) || (typeof code === 'string' && GRAMMAR.test(code) && !RESERVED.test(code)))) {
        throw refuse(code);
      }
      this.code = code;
      if (options.reason !== undefined) this.reason = options.reason;
      if (options.data !== undefined) this.data = options.data;
      if ('cause' in options) this.cause = options.cause;
    }
  }
  Object.defineProperty(LxError.prototype, 'name', { value: 'LxError', writable: true, configurable: true });
  const kind = (name) => {
    const C = class extends LxError {};
    Object.defineProperty(C, 'name', { value: `Lx${name}` });
    Object.defineProperty(C.prototype, 'name', { value: name, writable: true, configurable: true });
    return C;
  };
  Object.defineProperty(globalThis, Symbol.for('lingxia.LxError'), { value: LxError });
  // `fetch` is the Web's, not an `lx` call: a network failure rejects with a `TypeError`, the
  // `LxError` behind it as its `cause`.
  const nativeFetch = globalThis.fetch;
  if (typeof nativeFetch === 'function') {
    globalThis.fetch = function fetch(input, init) {
      return nativeFetch.apply(this, arguments).catch((error) => {
        throw error instanceof LxError && error.name === 'LxError' ? new TypeError(error.message, { cause: error }) : error;
      });
    };
  }
  return {
    Error: LxError,
    // An argument refusal is raised by its JS kind; it is an `LxError` like any other.
    TypeError: LxError,
    RangeError: LxError,
    AbortError: kind('AbortError'),
    TimeoutError: kind('TimeoutError'),
  };
})
