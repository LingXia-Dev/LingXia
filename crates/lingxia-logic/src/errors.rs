//! Every error an `lx` call raises is an `LxError`, refusals included: one `catch`
//! and `instanceof LxError` cover them all.

use rong::{JSContext, JSFunc, JSResult};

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
    let classes = lxapp::lx_error_classes(ctx, check_codes)?;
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
