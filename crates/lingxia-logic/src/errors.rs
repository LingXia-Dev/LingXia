//! Every error an `lx` call raises is an `LxError`, refusals included: one `catch`
//! and `instanceof LxError` cover them all.

use rong::{JSContext, JSFunc, JSObject, JSResult, Source};

/// Every `lx` error is named `LxError`, except `AbortError` and `TimeoutError`, the names
/// other code checks to recognise a cancel or a timeout. The subclasses are internal.
const CLASSES: &str = r#"(() => {
  // The host builds its errors as `new LxError(message)` and sets the fields after, so the
  // options are optional here though the published type requires them.
  class LxError extends Error {
    constructor(message, options) {
      super(message);
      if (!options) return;
      this.code = options.code;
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
})()"#;

const NAMES: [&str; 5] = [
    "Error",
    "TypeError",
    "RangeError",
    "AbortError",
    "TimeoutError",
];

pub(crate) fn init(ctx: &JSContext) -> JSResult<()> {
    let classes: JSObject = ctx.eval(Source::from_bytes(CLASSES))?;
    for name in NAMES {
        let class: JSFunc = classes.get(name)?;
        ctx.register_error_class(name, class)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use rong::{HostError, JSEngine, JSFunc, Source};

    /// `read(undefined)` takes the same strict `String` path as `lx.fs.read(undefined as never)`.
    #[test]
    fn a_refusal_and_a_host_error_are_both_lx_errors() {
        let runtime = <rong::RongJS as JSEngine>::runtime();
        let ctx = runtime.context();
        super::init(&ctx).unwrap();
        let read = JSFunc::new(&ctx, |path: String| path).unwrap();
        ctx.global().set("read", read).unwrap();
        let fail = JSFunc::new(&ctx, |kind: String| -> rong::JSResult<()> {
            let error = HostError::new(rong::error::E_NOT_FOUND, "missing");
            Err(if kind == "abort" {
                HostError::new(rong::error::E_ABORT, "stopped")
                    .with_name("AbortError")
                    .into()
            } else {
                error.into()
            })
        })
        .unwrap();
        ctx.global().set("fail", fail).unwrap();
        let seen: String = ctx
            .eval(Source::from_bytes(
                r#"(() => {
                  const LxError = globalThis[Symbol.for('lingxia.LxError')];
                  const shape = (run) => {
                    try { run(); return 'no throw'; }
                    catch (e) { return [e instanceof LxError, e.code, e.name, typeof e.data?.argument].join(' '); }
                  };
                  return [shape(() => read(undefined)), shape(() => fail('plain')), shape(() => fail('abort'))].join(' | ');
                })()"#,
            ))
            .unwrap();
        assert_eq!(
            seen,
            "true E_INVALID_ARG LxError number | true E_NOT_FOUND LxError undefined | true E_ABORT AbortError undefined"
        );
    }

    /// A mock builds an error as the host does; the host's own `new LxError(message)` still works.
    #[test]
    fn an_lx_error_takes_its_fields_from_the_options() {
        let runtime = <rong::RongJS as JSEngine>::runtime();
        let ctx = runtime.context();
        super::init(&ctx).unwrap();
        let seen: String = ctx
            .eval(Source::from_bytes(
                r#"(() => {
                  const LxError = globalThis[Symbol.for('lingxia.LxError')];
                  const e = new LxError('no photos', { code: 'E_PERMISSION_DENIED', reason: 'r', data: { n: 1 } });
                  const bare = new LxError('bare');
                  return [e.code, e.reason, e.data.n, 'code' in bare, 'reason' in new LxError('x', { code: 'E_IO' })].join(' ');
                })()"#,
            ))
            .unwrap();
        assert_eq!(seen, "E_PERMISSION_DENIED r 1 false false");
    }
}
