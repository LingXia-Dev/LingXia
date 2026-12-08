//! JavaScript engine adapters for View isolates.
pub(crate) mod budget;
// Only QuickJS keeps compiled scripts yet; the lowered-style cache is every engine's.
#[cfg_attr(not(view_engine = "quickjs"), allow(dead_code))]
pub(crate) mod bytecode;
pub mod chunks;
pub(crate) mod compatibility;
pub(crate) mod console;
pub mod intl;
pub(crate) mod script;
pub(crate) mod thread_clock;

pub use bytecode::set_bytecode_dir;

// The View engine is Logic's (`view_engine`, from build.rs); the rest of the crate names engine
// types only through here.
#[cfg(view_engine = "jscore")]
mod jscore;
#[cfg(view_engine = "jscore")]
pub(crate) use rong::jscore::{
    JSArray, JSArrayBuffer, JSContext, JSEngineValue, JSFunc, JSObject, JSRuntime, JSTypedArray,
    JSValue, PropertyDescriptor, RongJS,
};
#[cfg(view_engine = "jscore")]
pub(crate) type Active = jscore::JavaScriptCore;

#[cfg(view_engine = "jsvm")]
mod jsvm;
#[cfg(view_engine = "jsvm")]
pub(crate) use rong::jsvm::{
    JSArray, JSArrayBuffer, JSContext, JSEngineValue, JSFunc, JSObject, JSRuntime, JSTypedArray,
    JSValue, PropertyDescriptor, RongJS,
};
#[cfg(view_engine = "jsvm")]
pub(crate) type Active = jsvm::Jsvm;

#[cfg(view_engine = "quickjs")]
mod quickjs;
#[cfg(view_engine = "quickjs")]
pub(crate) use rong::quickjs::{
    JSArray, JSArrayBuffer, JSContext, JSEngineValue, JSFunc, JSObject, JSRuntime, JSTypedArray,
    JSValue, PropertyDescriptor, RongJS,
};
#[cfg(view_engine = "quickjs")]
pub(crate) type Active = quickjs::QuickJs;

/// A module feature an engine adapter implements for compiled UI bundles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feature {
    /// Candidate render/commit/discard of View output.
    CandidateTransactions,
    /// Microtasks drain inside the frame budget and a runaway job can be interrupted.
    BoundedJobs,
    /// Shared per-lxapp View chunks and per-language catalogues via `lx:view/*`.
    ViewChunks,
    /// Files are classic scripts completing to `function (require, module, exports, __lx_abort, __lx_load)`.
    ScriptModules,
}

impl Feature {
    pub const fn name(self) -> &'static str {
        match self {
            Self::CandidateTransactions => "candidate-transactions",
            Self::BoundedJobs => "bounded-jobs",
            Self::ViewChunks => "view-chunks",
            Self::ScriptModules => "script-modules",
        }
    }
}

/// The per-engine half of a View isolate. Capabilities come from the impl, never from target lists.
pub(crate) trait Engine {
    const FEATURES: &'static [Feature];
    /// Whether the budget watchdog can interrupt running script natively; without it, only the
    /// page's checkpoints stop it.
    const PREEMPTIBLE: bool;
    /// Whether compiled scripts are kept by source hash (`bytecode`).
    #[cfg(test)]
    const CODE_CACHE: bool = false;
    /// Whether `Intl` is rong's, whose defaults follow the page's language, zone and clock; a
    /// native `Intl` follows the system's.
    #[cfg(test)]
    const PAGE_INTL: bool = false;
    /// Whether pending jobs wait for `drain_jobs`; JavaScriptCore runs them as the outermost
    /// call returns.
    #[cfg(test)]
    const HOST_DRAINS_JOBS: bool = true;
    /// Re-reads the stack this thread has left, before a guest call.
    fn refresh_stack(_context: &JSContext) {}
    /// Per-context / per-runtime engine initialization (e.g. enabling the QuickJS JIT).
    fn init_context(_context: &JSContext) {}
    /// Hands this isolate's collections to the host where supported.
    fn defer_collections(_context: &JSContext) {}
    /// Runs a between-frames collection where the engine defers GC to the host.
    fn collect_between_frames(_context: &JSContext) {}
    /// Compiles what the JIT queued since the last frame, within `budget`; whether it did any.
    fn compile_between_frames(_context: &JSContext, _budget: std::time::Duration) -> bool {
        false
    }
    /// Evaluates a classic script through the code cache: its completion value, and the cache
    /// key, which also names what the script persists beside its code.
    fn evaluate_script(
        context: &JSContext,
        name: &str,
        source: &str,
    ) -> Result<(JSValue, bytecode::Key), String>;
    fn drain_jobs(context: &JSContext) -> Result<(), String>;
    /// Drain under interruption before dropping a failed context or running a sibling page.
    fn discard_jobs(context: &JSContext);
}

/// Features the linked engine provides.
pub fn features() -> &'static [Feature] {
    <Active as Engine>::FEATURES
}

pub(crate) fn supports(feature: Feature) -> bool {
    features().contains(&feature)
}

#[cfg(test)]
use rong::JSEngine;
use rong::Source;

/// A bare classic-script render for engine tests: no budget, console or microtask drain, so
/// pages run through [`crate::ViewSession`]. `environment` gains the viewport.
#[cfg(test)]
pub(crate) fn evaluate(
    module: &str,
    environment: &crate::platform::FrameEnvironment,
) -> Result<Vec<crate::protocol::Record>, String> {
    let (width, height) = (f32::from(environment.width), f32::from(environment.height));
    crate::engine::compatibility::validate(module)?;
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return Err("VIEW_VIEWPORT: invalid dimensions".into());
    }
    let runtime = RongJS::runtime();
    let context = runtime.context();
    crate::engine::compatibility::install(&context)?;
    context
        .eval::<()>(Source::from_bytes(module.as_bytes()))
        .map_err(|e| js_error(&context, e))?;
    let mut env = environment.value.to_json();
    env["viewport"] = serde_json::json!({"width": width, "height": height});
    let invoke = format!(
        "__lingxiaDescribe(__lingxiaRender, {{data: Object.freeze({{}}), actions: Object.freeze({{}}), env: Object.freeze({env})}})"
    );
    decode_context(&context, &invoke).map(|records| records.to_vec())
}

#[cfg(test)]
pub(crate) fn decode_context(
    context: &JSContext,
    invoke: &str,
) -> Result<std::sync::Arc<[crate::protocol::Record]>, String> {
    decode_context_timed(context, invoke).map(|(records, _)| records)
}

/// A JS failure as text. Thrown values keep their own message, which carries
/// the `VIEW_*` code and the JSX trace; rong's display of them drops both.
pub(crate) fn js_error(context: &JSContext, error: rong::RongJSError) -> String {
    if error.is_thrown() {
        if let Some(host) = error.into_host_in(context).into_host_error() {
            return host.message;
        }
        return "JavaScript threw a value".into();
    }
    error.to_string()
}

#[cfg(test)]
fn decode_context_timed(
    context: &JSContext,
    invoke: &str,
) -> Result<
    (
        std::sync::Arc<[crate::protocol::Record]>,
        crate::session::metrics::ViewTimings,
    ),
    String,
> {
    decode_buffer(context, invoke, false, None)
}

/// Re-reads the stack this thread has left, before a guest call.
pub(crate) fn refresh_stack(context: &JSContext) {
    <Active as Engine>::refresh_stack(context);
}

/// Per-context / per-runtime engine initialization (e.g. enabling the QuickJS JIT).
pub(crate) fn init_context(context: &JSContext) {
    <Active as Engine>::init_context(context);
}

/// Hands this isolate's collections to the host where supported.
pub(crate) fn defer_collections(context: &JSContext) {
    <Active as Engine>::defer_collections(context);
}

/// Runs a between-frames collection where the engine defers GC to the host.
pub(crate) fn collect_between_frames(context: &JSContext) {
    <Active as Engine>::collect_between_frames(context);
}

/// Compiles what the JIT queued, within `budget`; whether it did any.
pub(crate) fn compile_between_frames(context: &JSContext, budget: std::time::Duration) -> bool {
    <Active as Engine>::compile_between_frames(context, budget)
}

static DEV_GLOBALS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Dev diagnostics one isolate raised through `__lingxiaWarn`, kept for its own page to log.
#[derive(Clone, Default)]
pub(crate) struct DevWarnings(std::sync::Arc<std::sync::Mutex<(Vec<String>, usize)>>);
const DEV_WARNINGS_KEPT: usize = 32;

impl DevWarnings {
    fn push(&self, message: String) {
        let mut kept = self.0.lock().unwrap_or_else(|p| p.into_inner());
        if kept.0.len() < DEV_WARNINGS_KEPT {
            kept.0.push(message);
        } else {
            kept.1 += 1;
        }
    }

    /// The warnings since the last call, and how many did not fit.
    pub(crate) fn take(&self) -> Vec<String> {
        let (mut warnings, dropped) =
            std::mem::take(&mut *self.0.lock().unwrap_or_else(|p| p.into_inner()));
        if dropped > 0 {
            warnings.push(format!(
                "VIEW_LIMIT: {dropped} more dev warnings were left out"
            ));
        }
        warnings
    }
}

/// Isolates created from now on carry the dev-session globals (`__lingxiaClock`, `__lingxiaWarn`).
pub fn enable_dev_globals() {
    DEV_GLOBALS.store(true, std::sync::atomic::Ordering::Release);
}

pub(crate) fn dev_globals() -> bool {
    DEV_GLOBALS.load(std::sync::atomic::Ordering::Acquire)
}

/// Installs the dev-session globals when a dev session asked for them before this isolate.
pub(crate) fn install_dev_globals(
    context: &JSContext,
    warnings: &DevWarnings,
) -> Result<(), String> {
    if !DEV_GLOBALS.load(std::sync::atomic::Ordering::Acquire) {
        return Ok(());
    }
    static STARTED: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let started = *STARTED.get_or_init(std::time::Instant::now);
    let clock = JSFunc::new(context, move || started.elapsed().as_secs_f64() * 1e6)
        .map_err(|e| e.to_string())?;
    let warnings = warnings.clone();
    let warn = JSFunc::new(context, move |message: String| warnings.push(message))
        .map_err(|e| e.to_string())?;
    let global = context.global();
    global
        .set("__lingxiaClock", clock)
        .map_err(|e| e.to_string())?;
    global
        .set("__lingxiaWarn", warn)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// `allow_empty`: an empty buffer is no records rather than an error (a deferred render).
/// `wire`: the page's last decoded buffer, which the View may reference for subtrees it reuses;
/// replaced by this buffer once it decodes.
#[cfg(test)]
pub(crate) fn decode_buffer(
    context: &JSContext,
    invoke: &str,
    allow_empty: bool,
    wire: Option<&mut crate::protocol::Wire>,
) -> Result<
    (
        std::sync::Arc<[crate::protocol::Record]>,
        crate::session::metrics::ViewTimings,
    ),
    String,
> {
    decode_call(
        context,
        |held| {
            if held > 0 {
                let invoke = format!(
                    "(typeof __lingxiaWireAck === 'function' && __lingxiaWireAck({held}), {invoke})"
                );
                context.eval(Source::from_bytes(invoke.as_bytes()))
            } else {
                context.eval(Source::from_bytes(invoke.as_bytes()))
            }
        },
        allow_empty,
        wire,
    )
}

/// Calls a held JS frame entry point with the wire serial the host keeps, then decodes its
/// returned wire array without parsing fresh JS source per frame.
pub(crate) fn decode_call(
    context: &JSContext,
    call: impl FnOnce(u64) -> Result<JSArray, rong::RongJSError>,
    allow_empty: bool,
    wire: Option<&mut crate::protocol::Wire>,
) -> Result<
    (
        std::sync::Arc<[crate::protocol::Record]>,
        crate::session::metrics::ViewTimings,
    ),
    String,
> {
    let started = std::time::Instant::now();
    let held = wire.as_ref().map_or(0, |wire| wire.serial());
    let values: JSArray = call(held).map_err(|e| js_error(context, e))?;
    let eval_us = crate::session::metrics::micros(started);
    let started = std::time::Instant::now();
    let count = values.len().map_err(|e| e.to_string())?;
    if allow_empty && count == 0 {
        let timings = crate::session::metrics::ViewTimings {
            eval_us,
            transfer_us: 0,
            decode_us: 0,
            values: 0,
        };
        return Ok((Default::default(), timings));
    }
    let mut budget = crate::protocol::limits::WIRE_VALUES
        .checked_sub(count as usize)
        .ok_or_else(wire_values_exceeded)?;
    let mut buffer = (0..count)
        .map(|index| {
            let value = values.get_value(index).map_err(|e| e.to_string())?;
            js_to_wire_value(value, 0, &mut budget)
        })
        .collect::<Result<Vec<_>, String>>()?;
    drop(values);
    let transfer_us = crate::session::metrics::micros(started);
    let started = std::time::Instant::now();
    let records = match wire {
        Some(wire) => {
            let (records, next) = crate::protocol::decode_wire_owned(&mut buffer, Some(wire))?;
            *wire = next;
            records
        }
        None => crate::protocol::decode_wire_owned(&mut buffer, None)?.0,
    };
    let decode_us = crate::session::metrics::micros(started);
    Ok((
        records,
        crate::session::metrics::ViewTimings {
            eval_us,
            transfer_us,
            decode_us,
            values: count as usize,
        },
    ))
}

fn wire_values_exceeded() -> String {
    format!(
        "VIEW_LIMIT: buffer too large: one frame carries at most {} values, nested arrays and objects included; render fewer elements or move bulk data into a <canvas> or <List>",
        crate::protocol::limits::WIRE_VALUES
    )
}

/// Convert a JS wire value (primitive, array, or plain object) natively into `serde_json::Value`
/// without a JSON string round-trip. Nested elements spend `budget`, checked before allocating.
fn js_to_wire_value(
    value: JSValue,
    depth: u8,
    budget: &mut usize,
) -> Result<serde_json::Value, String> {
    if depth > 16 {
        return Err("VIEW_BUFFER: structured value too deep".into());
    }
    if value.is_number() {
        let n: f64 = value.to_rust().map_err(|e| e.to_string())?;
        if n.is_finite() && n.fract() == 0.0 && n.abs() < 9_007_199_254_740_992.0 {
            return Ok(serde_json::Value::from(n as i64));
        }
        return serde_json::Number::from_f64(n)
            .map(serde_json::Value::Number)
            .ok_or_else(|| "VIEW_BUFFER: non-finite number".into());
    }
    if value.is_string() {
        return value
            .to_rust::<String>()
            .map(serde_json::Value::String)
            .map_err(|e| e.to_string());
    }
    if value.is_boolean() {
        return value
            .to_rust::<bool>()
            .map(serde_json::Value::Bool)
            .map_err(|e| e.to_string());
    }
    if value.is_null() || value.is_undefined() {
        return Ok(serde_json::Value::Null);
    }
    if let Some(obj) = value.into_object() {
        if let Some(arr) = JSArray::from_object(obj.clone()) {
            let len = arr.len().map_err(|e| e.to_string())?;
            *budget = budget
                .checked_sub(len as usize)
                .ok_or_else(wire_values_exceeded)?;
            let mut out = Vec::with_capacity(len as usize);
            for i in 0..len {
                let item = arr.get_value(i).map_err(|e| e.to_string())?;
                out.push(js_to_wire_value(item, depth + 1, budget)?);
            }
            return Ok(serde_json::Value::Array(out));
        }
        let keys = obj.keys().map_err(|e| e.to_string())?;
        let mut map = serde_json::Map::new();
        for key_value in keys {
            *budget = budget.checked_sub(1).ok_or_else(wire_values_exceeded)?;
            let key: String = key_value.to_rust().map_err(|e| e.to_string())?;
            let val: JSValue = obj.get(key.as_str()).map_err(|e| e.to_string())?;
            if !val.is_undefined() {
                map.insert(key, js_to_wire_value(val, depth + 1, budget)?);
            }
        }
        return Ok(serde_json::Value::Object(map));
    }
    Err("VIEW_BUFFER: unsupported wire value".into())
}

#[cfg(test)]
mod tests {

    #[test]
    fn dev_warnings_belong_to_their_isolate_and_count_what_did_not_fit() {
        let (first, second) = (super::DevWarnings::default(), super::DevWarnings::default());
        for n in 0..super::DEV_WARNINGS_KEPT + 3 {
            first.push(format!("w{n}"));
        }
        assert!(second.take().is_empty());
        let taken = first.take();
        assert_eq!(taken.len(), super::DEV_WARNINGS_KEPT + 1);
        assert_eq!(
            taken.last().unwrap(),
            "VIEW_LIMIT: 3 more dev warnings were left out"
        );
        assert!(first.take().is_empty());
    }
    use super::*;
    use crate::Renderer;

    #[test]
    fn transfer_rejects_oversized_arrays_before_reading_any_element() {
        let runtime = RongJS::runtime();
        let context = runtime.context();
        let error=decode_context(&context,"(()=>{const values=[];values.length=100001;Object.defineProperty(values,0,{get(){throw Error('element read before bound')}});return values})()").unwrap_err();
        assert!(error.contains("VIEW_LIMIT: buffer too large"), "{error}");
        let valid = decode_context(&context, "[2,-1,'','label','Still usable',0]").unwrap();
        assert_eq!(&*valid[0].text, "Still usable");
    }

    #[test]
    fn transfer_bounds_nested_arrays_and_objects_before_allocating() {
        let runtime = RongJS::runtime();
        let context = runtime.context();
        // A nested length near 2^32 must be refused before any element is read or allocated.
        let error = decode_context(&context, "(()=>{const huge=[];huge.length=2**32-1;Object.defineProperty(huge,0,{get(){throw Error('element read before bound')}});return [2,-1,'','label','x',1,0,huge]})()").unwrap_err();
        assert!(error.contains("VIEW_LIMIT: buffer too large"), "{error}");
        assert!(error.contains("100000 values"), "{error}");
        // Nested values add up across fields: two arrays each under the limit, together over it.
        let half = crate::protocol::limits::WIRE_VALUES / 2;
        let error = decode_context(&context, &format!("(()=>{{const a=new Array({half}).fill(0);return [2,-1,'','label','x',2,0,a,1,a]}})()")).unwrap_err();
        assert!(error.contains("VIEW_LIMIT: buffer too large"), "{error}");
        let error = decode_context(&context, &format!("(()=>{{const o={{}};for(let i=0;i<{};i++)o['k'+i]=0;return [2,-1,'','label','x',1,0,o]}})()", crate::protocol::limits::WIRE_VALUES)).unwrap_err();
        assert!(error.contains("VIEW_LIMIT: buffer too large"), "{error}");
        assert!(decode_context(&context, "[2,-1,'','label','Still usable',0]").is_ok());
    }

    #[test]
    fn transfer_preserves_primitive_validation_and_getter_errors() {
        let runtime = RongJS::runtime();
        let context = runtime.context();
        for value in [
            "null",
            "true",
            "{}",
            "()=>0",
            "1n",
            "NaN",
            "Infinity",
            "undefined",
        ] {
            let expression = format!("[2,-1,'','label',{value},0]");
            assert!(decode_context(&context, &expression).is_err(), "{value}");
        }
        let error=decode_context(&context,"(()=>{const values=[2,-1,'','label','text',0];Object.defineProperty(values,4,{get(){globalThis.getterReads=1;throw Error('getter failure')}});return values})()").unwrap_err();
        assert!(!error.is_empty());
        let reads: u32 = context
            .eval(Source::from_bytes("globalThis.getterReads"))
            .unwrap();
        assert_eq!(reads, 1);
        assert!(decode_context(&context, "[2,-1,'','label','Recovered',0]").is_ok());
    }

    #[test]
    fn transfer_carries_a_scale_step_as_three_numbers_only() {
        let runtime = RongJS::runtime();
        let context = runtime.context();
        let gap = crate::protocol::field::GAP;
        let records =
            decode_context(&context, &format!("[0,-1,'','','',1,{gap},[23,4,0.5]]")).unwrap();
        // `space` is 4 points in the built-in pack.
        assert_eq!(records[0].fields[0].1, serde_json::json!(16.5));
        for step in [
            "[23,4]",
            "[23,4,'0']",
            "[23,4,NaN]",
            "[[23],4,0]",
            "[23,4,0,0]",
        ] {
            let wire = format!("[0,-1,'','','',1,{gap},{step}]");
            // Refused in transfer, or left off its node by the decoder.
            let refused = decode_context(&context, &wire)
                .map_or(true, |records| !records[0].refused.is_empty());
            assert!(refused, "{step}");
        }
    }

    fn environment(width: u16, height: u16) -> crate::platform::FrameEnvironment {
        crate::platform::FrameEnvironment {
            width,
            height,
            scale: 1.0,
            value: crate::platform::test_environment(serde_json::json!({})),
            tab_bar: None,
        }
    }

    #[test]
    fn view_has_no_host_capabilities_and_transfers_primitive_buffer() {
        let script = "if (typeof lx !== 'undefined' || typeof fetch !== 'undefined' || typeof setTimeout !== 'undefined') throw Error('host capability leaked'); globalThis.__lingxiaRender = () => {}; globalThis.__lingxiaDescribe = () => [2,-1,'','hello','Hello, world!',0];";
        let records = evaluate(script, &environment(393, 760)).unwrap();
        assert_eq!(&*records[0].text, "Hello, world!");
        assert!(evaluate(script, &environment(0, 760)).is_err());
    }

    #[test]
    fn failed_view_does_not_poison_next_context() {
        assert!(evaluate("throw Error('bad view')", &environment(300, 600)).is_err());
        let script = "globalThis.__lingxiaRender = () => {}; globalThis.__lingxiaDescribe = () => [0,-1,'','','',0,2,0,'','hello','Hello',0];";
        let records = evaluate(script, &environment(300, 600)).unwrap();
        let frame = Renderer::default().render(&records, 300, 600, 1.0).unwrap();
        assert_eq!(frame.nodes.len(), 2);
        assert!(frame.nodes[1].bounds[2] > 0.0);
        assert!(frame.nodes[1].bounds[3] > 0.0);
        let pixels = frame.pixels.data_as_u8_slice().as_chunks::<4>().0;
        assert!(
            pixels
                .iter()
                .any(|pixel| *pixel != pixels[pixels.len() - 1])
        );
    }
}
