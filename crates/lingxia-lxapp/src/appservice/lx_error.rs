use rong::{JSContext, JSFunc, JSObject, JSResult, Source};

/// Evaluate the `LxError` classes and register `LxError` under
/// `Symbol.for('lingxia.LxError')`. Returns `{ Error, TypeError, RangeError, AbortError,
/// TimeoutError }`, the classes the engine raises host errors as.
pub fn lx_error_classes(ctx: &JSContext, check_codes: bool) -> JSResult<JSObject> {
    let framework = format!("{:?}", lingxia_error::code::ALL);
    let source = include_str!("scripts/LxError.js").replacen("FRAMEWORK_CODES", &framework, 1);
    let make: JSFunc = ctx.eval(Source::from_bytes(source))?;
    make.call(None, (check_codes,))
}
