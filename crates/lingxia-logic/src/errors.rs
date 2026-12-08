//! Every error an `lx` call raises is an `LxError`, refusals included: one `catch`
//! and `instanceof LxError` cover them all.

use rong::{JSContext, JSFunc, JSObject, JSResult, Source};

/// Every `lx` error is named `LxError`, except `AbortError` and `TimeoutError`, the names
/// other code checks to recognise a cancel or a timeout. The subclasses are internal.
/// With `checkCodes`, `new LxError(message, { code })` refuses a code outside the grammar the
/// published type states, which TS cannot express in full.
const CLASSES: &str = r#"((checkCodes) => {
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
})"#;

const NAMES: [&str; 5] = [
    "Error",
    "TypeError",
    "RangeError",
    "AbortError",
    "TimeoutError",
];

pub(crate) fn init(ctx: &JSContext) -> JSResult<()> {
    install(
        ctx,
        lxapp::is_dev_session() || lingxia_host_config::runner_active(),
    )
}

fn install(ctx: &JSContext, check_codes: bool) -> JSResult<()> {
    let framework = format!("{:?}", lingxia_error::code::ALL);
    let source = CLASSES.replacen("FRAMEWORK_CODES", &framework, 1);
    let make: JSFunc = ctx.eval(Source::from_bytes(source))?;
    let classes: JSObject = make.call(None, (check_codes,))?;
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

    /// In a dev session the constructor refuses a code outside the grammar; otherwise any code passes.
    #[test]
    fn a_dev_session_refuses_a_code_outside_the_grammar() {
        for (check, expected) in [
            (
                true,
                "OUT_OF_STOCK E_IO E_INVALID_ARG E_INVALID_ARG E_INVALID_ARG E_INVALID_ARG",
            ),
            (
                false,
                "OUT_OF_STOCK E_IO E_FOO VIEW_X out_of_stock undefined",
            ),
        ] {
            let runtime = <rong::RongJS as JSEngine>::runtime();
            let ctx = runtime.context();
            super::install(&ctx, check).unwrap();
            let seen: String = ctx
                .eval(Source::from_bytes(
                    r#"(() => {
                      const LxError = globalThis[Symbol.for('lingxia.LxError')];
                      return ['OUT_OF_STOCK', 'E_IO', 'E_FOO', 'VIEW_X', 'out_of_stock', undefined].map((code) => {
                        try { return String(new LxError('x', { code }).code); }
                        catch (e) { return e instanceof LxError && e.data.path === 'code' ? e.code : 'other'; }
                      }).join(' ');
                    })()"#,
                ))
                .unwrap();
            assert_eq!(seen, expected, "check {check}");
        }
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
