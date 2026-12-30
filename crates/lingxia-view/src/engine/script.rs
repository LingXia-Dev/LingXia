//! Script modules. Every page, chunk and catalogue file is a classic script whose completion
//! value is `function (require, module, exports, __lx_abort)`; the host calls it. `require`
//! serves the SDK runtime and `lx:view/*` chunks and caches their exports per context.
use super::{JSContext, JSFunc, JSValue};
use rong::Source;
use std::{cell::RefCell, rc::Rc};

/// Declares the checkpoints' realm-global `__lx_b` and `__lx_cp`, which View code cannot name,
/// and returns `run(fn)`, which calls a module function and returns its exports. `require` stays
/// reachable for catalogues as a fixed `__lingxiaRequire`; `abort` only through the closures.
/// `Atomics.load` is taken before guest code runs, so a page cannot replace its own check.
const BOOT: &str = r#"let __lx_b = 0, __lx_cp;
(function (load, abort) {
"use strict";
const check = Atomics.load, cache = new Map(), loading = new Set();
// A set flag empties the budget for good, so every later checkpoint throws again.
__lx_cp = () => { if (check(abort, 0) !== 0) { __lx_b = 0; return true; } __lx_b = CHECKS; return false; };
const run = (fn) => { const module = { exports: {} }; fn(require, module, module.exports, abort); return module.exports; };
function require(id) {
  id = String(id);
  if (cache.has(id)) return cache.get(id);
  if (loading.has(id)) throw new Error("VIEW_MODULE: the View chunk " + id + " requires itself");
  loading.add(id);
  try { cache.set(id, run(load(id))); } finally { loading.delete(id); }
  return cache.get(id);
}
Object.defineProperty(globalThis, "__lingxiaRequire", { value: require });
return run;
})"#;

/// Checkpoints passed between two reads of the abort flag: an empty loop still stops within
/// microseconds of it, on every engine.
const CHECKS_PER_READ: u32 = 1000;

/// Dynamic code would run without checkpoints. Constructors keep their prototypes, so
/// `instanceof Function` still holds.
const HARDEN: &str = r#"(() => {
"use strict";
const refuse = (name) => function () { throw new EvalError("VIEW_MODULE: " + name + " is disabled in View code"); };
const lock = (proto, name) => {
  const stub = refuse(name);
  Object.defineProperty(stub, "prototype", { value: proto });
  Object.defineProperty(proto, "constructor", { value: stub });
  return stub;
};
const fixed = { writable: false, enumerable: false, configurable: false };
Object.defineProperty(globalThis, "Function", { ...fixed, value: lock(Function.prototype, "Function") });
Object.defineProperty(globalThis, "eval", { ...fixed, value: refuse("eval") });
lock(Object.getPrototypeOf(async function () {}), "AsyncFunction");
lock(Object.getPrototypeOf(function* () {}), "GeneratorFunction");
lock(Object.getPrototypeOf(async function* () {}), "AsyncGeneratorFunction");
})()"#;

/// Removes `eval`, `Function` and the async/generator function constructors.
pub(crate) fn harden(context: &JSContext) -> Result<(), String> {
    context
        .eval::<()>(Source::from_bytes(HARDEN))
        .map_err(|e| super::js_error(context, e))
}

/// A context's module host: the first chunk failure, reported in place of what script made of it.
pub(crate) struct Modules {
    pub(crate) contract: String,
    failure: Rc<RefCell<Option<String>>>,
    /// The chunks `require` has run, in order: what a spare context for this app runs ahead.
    loaded: Rc<RefCell<Vec<String>>>,
    /// Runs a module function with this context's `require`, as the page was run.
    run: JSFunc,
    /// The dev chunk build the page was built against, which `require` caches.
    #[cfg(feature = "hot-swap")]
    chunk: Option<String>,
}

impl Modules {
    /// Installs `require` into `context`; [`Self::run_page`] then runs a page in it.
    pub(crate) fn boot(
        context: &JSContext,
        abort: JSValue,
        chunks: Option<super::chunks::ChunkLoader>,
        expected_dev_build_id: Option<String>,
        contract: &str,
    ) -> Result<Self, String> {
        let chunk_contract = contract.to_owned();
        let failure = Rc::new(RefCell::new(None::<String>));
        let recorded = failure.clone();
        let loaded = Rc::new(RefCell::new(Vec::new()));
        let ran = loaded.clone();
        #[cfg(feature = "hot-swap")]
        let chunk = expected_dev_build_id.clone();
        let load = JSFunc::new(
            context,
            move |ctx: JSContext, specifier: String| -> rong::JSResult<JSValue> {
                let loaded = std::panic::catch_unwind(std::panic::AssertUnwindSafe(
                    || -> Result<JSValue, String> {
                        // The SDK module never aliases a dist path. Its parent chunk loads
                        // it again when warming a spare context, just like on first open.
                        if let Some(abi) = specifier.strip_prefix("lx:sdk-view/") {
                            if abi != "1" || expected_dev_build_id.is_some() {
                                return Err(format!(
                                    "VIEW_COMPAT: unsupported View runtime {specifier}"
                                ));
                            }
                            return function(
                                &ctx,
                                &specifier,
                                sdk_runtime(&chunk_contract)?,
                                &chunk_contract,
                            )
                            .map(|(value, _)| value);
                        }
                        let source = super::chunks::load_chunk(
                            &specifier,
                            chunks.as_ref(),
                            expected_dev_build_id.as_deref(),
                        )?;
                        let value = function(&ctx, &specifier, &source, &chunk_contract)
                            .map(|(value, _)| value)?;
                        ran.borrow_mut().push(specifier);
                        Ok(value)
                    },
                ))
                .unwrap_or_else(|_| Err("VIEW_MODULE: the chunk loader panicked".into()));
                loaded.map_err(|error| {
                    recorded.borrow_mut().get_or_insert_with(|| error.clone());
                    rong::HostError::new(rong::error::E_INVALID_DATA, error).into()
                })
            },
        )
        .map_err(|e| e.to_string())?;
        let boot: JSFunc = context
            .eval(Source::from_bytes(
                BOOT.replace("CHECKS", &CHECKS_PER_READ.to_string()),
            ))
            .map_err(|e| super::js_error(context, e))?;
        let run: JSFunc = boot
            .call(None, (load, abort))
            .map_err(|e| super::js_error(context, e))?;
        Ok(Self {
            contract: contract.to_owned(),
            failure,
            loaded,
            run,
            #[cfg(feature = "hot-swap")]
            chunk,
        })
    }

    /// The `lx:view/<id>` chunks run so far, catalogues left out.
    pub(crate) fn chunks_run(&self) -> Vec<String> {
        self.loaded
            .borrow()
            .iter()
            .filter(|specifier| !specifier["lx:view/".len().min(specifier.len())..].contains('/'))
            .cloned()
            .collect()
    }

    /// Whether a page built against dev chunk `chunk` runs on the runtime this context already
    /// holds: only a page of the same chunk build finds it in `require`'s cache.
    #[cfg(feature = "hot-swap")]
    pub(crate) fn shares_runtime(&self, chunk: Option<&str>) -> bool {
        self.chunk.is_some() && self.chunk.as_deref() == chunk
    }

    /// Runs page module `source` in `context`; its cache key.
    pub(crate) fn run_page(
        &self,
        context: &JSContext,
        source: &str,
    ) -> Result<super::bytecode::Key, String> {
        self.failure.borrow_mut().take();
        let (page, key) = function(context, "page.js", source, &self.contract)?;
        self.run
            .call::<_, ()>(None, (page,))
            .map_err(|e| self.error(super::js_error(context, e)))?;
        Ok(key)
    }

    /// Requires `specifier` (a catalogue) into `context`, whose page this host loaded.
    pub(crate) fn require(&self, context: &JSContext, specifier: &str) -> Result<(), String> {
        self.failure.borrow_mut().take();
        let call = format!(
            "void __lingxiaRequire({})",
            serde_json::to_string(specifier).map_err(|e| e.to_string())?
        );
        context
            .eval::<()>(Source::from_bytes(call))
            .map_err(|e| self.error(super::js_error(context, e)))
    }

    /// A chunk failure outranks whatever script made of it; the rest is the module's own.
    fn error(&self, error: String) -> String {
        if let Some(failure) = self.failure.borrow_mut().take() {
            return failure;
        }
        if error.starts_with("VIEW_") || error.contains(rong::error::E_INTERRUPTED) {
            error
        } else {
            format!("VIEW_MODULE: {error}")
        }
    }
}

// A historical decoder also needs the JS bindings for that exact wire.
fn sdk_runtime(contract: &str) -> Result<&'static str, String> {
    const HISTORY: &[(u32, &str, &str)] = include!(concat!(env!("OUT_DIR"), "/sdk-runtimes.rs"));
    if contract == crate::protocol::VIEW_CONTRACT {
        return Ok(include_str!("sdk-runtime.js"));
    }
    let abi =
        super::compatibility::reader_abi(contract).ok_or("VIEW_COMPAT: unsupported reader")?;
    HISTORY
        .iter()
        .find_map(|&(version, hash, script)| (version == abi && hash == contract).then_some(script))
        .ok_or_else(|| format!("VIEW_COMPAT: no SDK View runtime for {contract}"))
}

/// The module function a script file completes to.
fn function(
    context: &JSContext,
    name: &str,
    source: &str,
    contract: &str,
) -> Result<(JSValue, super::bytecode::Key), String> {
    if super::compatibility::validate(source)?.contract != contract {
        return Err(format!(
            "VIEW_COMPAT: {name} and its page use different View contracts"
        ));
    }
    let (value, key) = <super::Active as super::Engine>::evaluate_script(context, name, source)?;
    if !value.is_function() {
        return Err(format!(
            "VIEW_MODULE: {name} does not complete to a module function; rebuild the lxapp"
        ));
    }
    Ok((value, key))
}

#[cfg(test)]
mod tests {
    use crate::{
        ViewApp,
        session::tests::{page, source},
    };

    #[test]
    fn module_locals_stay_in_their_page() {
        let mut app = ViewApp::new(2).unwrap();
        let module =
            source("let opened=0;function render(){opened++;return h('text',{},'opened '+opened)}");
        let first = app.create(&module, false).unwrap();
        let second = app.create(&module, false).unwrap();
        app.page(first).unwrap().layout(320, 640, 1.0).unwrap();
        for id in [first, second] {
            assert_eq!(
                app.page(id).unwrap().layout(320, 640, 1.0).unwrap().nodes[0].text,
                if id == first { "opened 2" } else { "opened 1" }
            );
        }
    }

    #[test]
    fn failed_modules_do_not_admit_a_page_or_poison_siblings() {
        let mut app = ViewApp::new(1).unwrap();
        let header = |contract: &str| {
            let mut manifest = crate::session::tests::manifest();
            manifest["contract"] = contract.into();
            format!("// LingXia View module; {manifest}\n")
        };
        for (module, code) in [
            (page("const broken = ;"), "VIEW_MODULE"),
            (page("throw Error('module rejected');"), "VIEW_MODULE"),
            (page("await new Promise(()=>{});"), "VIEW_MODULE"),
            (page("import 'unbundled-package';"), "VIEW_MODULE"),
            (page("globalThis.__lingxiaRender = 42;"), "VIEW_MODULE"),
            (header(crate::protocol::VIEW_CONTRACT) + "42", "VIEW_MODULE"),
            // A bundle built for another contract, and a file with no manifest.
            (
                header("0000000000000000") + "export const render = 1;",
                "VIEW_COMPAT",
            ),
            ("globalThis.ran = 1;".to_owned(), "VIEW_COMPAT"),
        ] {
            let error = app.create(&module, false).unwrap_err();
            assert!(error.starts_with(code), "{module}: {error}");
        }
        let id = app
            .create(
                &source("function render(){return h('text',{},'healthy')}"),
                false,
            )
            .unwrap();
        assert_eq!(
            app.page(id).unwrap().layout(320, 640, 1.0).unwrap().nodes[0].text,
            "healthy"
        );
    }

    #[test]
    fn view_code_cannot_compile_code_at_run_time() {
        let probe = |expression: &str| {
            format!(
                "try{{{expression};globalThis.__allowed.push({:?})}}catch(e){{if(!(e instanceof EvalError))throw e}}",
                expression
            )
        };
        let probes = [
            "eval('1')",
            "(0,eval)('1')",
            "Function('return 1')()",
            "new Function('return 1')",
            "(function(){}).constructor('return 1')",
            "(async function(){}).constructor('return 1')",
            "(function*(){}).constructor('yield 1')",
            "(async function*(){}).constructor('yield 1')",
            "Reflect.construct(Function,['return 1'])",
            "(()=>{try{globalThis.Function=function(){}}catch{}})(),Function('1')",
        ]
        .map(probe)
        .join("");
        let module = source(&format!(
            "globalThis.__allowed=[];{probes}function render(){{return h('text',{{}},(()=>1) instanceof Function?globalThis.__allowed.join(','):'instanceof broke')}}"
        ));
        let mut app = ViewApp::new(1).unwrap();
        let id = app.create(&module, false).unwrap();
        assert_eq!(
            app.page(id).unwrap().layout(320, 640, 1.0).unwrap().nodes[0].text,
            ""
        );
    }

    #[test]
    fn deep_component_tree_with_select_renders_within_stack_budget() {
        let worker = crate::session::host::ViewWorker::spawn("stack-budget-test").unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        worker.run(move |app| {
            let module = source(
                "function Layer({depth,children}){return depth<=0?children:h('view',{style:{padding:1}},h(Layer,{depth:depth-1},children));}\
                 function Field({children}){return h('view',{style:{gap:4}},children({'aria-label':'Font'}));}\
                 function Select({items,value}){return h(Field,{},c=>h('select',{value,options:items,'aria-label':c['aria-label'],style:{minHeight:32,paddingLeft:12,paddingRight:12,borderWidth:1,borderColor:'line-strong',backgroundColor:'surface',color:'text'}}));}\
                 const ITEMS=Array.from({length:64},(_,i)=>({value:`Font-${i}`,label:`Font Family ${i}`}));\
                 function render(){return h('page',{},h('scroll',{},h(Layer,{depth:24},h(Select,{items:ITEMS,value:'Font-0'}))));}",
            );
            let result = app
                .create(&module, false)
                .and_then(|page| app.page(page)?.layout(480, 640, 1.0));
            let _ = tx.send(result);
        });
        let display = rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap()
            .unwrap();
        assert!(
            display.nodes.iter().any(|n| n.text == "Font Family 0"),
            "deeply nested <select> on ViewWorker must render without exhausting QuickJS stack"
        );
    }
}
