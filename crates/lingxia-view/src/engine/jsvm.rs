//! JSVM adapter. Nothing preempts script: the budget sets the page's flag and the page's
//! checkpoints stop it. The host decides when microtasks run; JSVM collects on its own schedule.
use super::Engine;
use super::bytecode::{self, Key, Outcome};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

const CACHE_BYTES: usize = 24 << 20;

struct CodeCache {
    entries: HashMap<Key, (rong::Source, u64)>,
    bytes: usize,
    tick: u64,
}

static CODE_CACHE: LazyLock<Mutex<CodeCache>> = LazyLock::new(|| {
    Mutex::new(CodeCache {
        entries: HashMap::new(),
        bytes: 0,
        tick: 0,
    })
});

fn cache_get(key: &Key) -> Option<rong::Source> {
    let mut cache = CODE_CACHE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    cache.tick += 1;
    let tick = cache.tick;
    let (source, used) = cache.entries.get_mut(key)?;
    *used = tick;
    Some(source.clone())
}

fn cache_put(key: Key, source: rong::Source) {
    let size = source.code().len();
    if size > CACHE_BYTES {
        return;
    }
    let mut cache = CODE_CACHE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    cache.tick += 1;
    let tick = cache.tick;
    if let Some((old, _)) = cache.entries.insert(key, (source, tick)) {
        cache.bytes -= old.code().len();
    }
    cache.bytes += size;
    while cache.bytes > CACHE_BYTES && cache.entries.len() > 1 {
        let Some(oldest) = cache
            .entries
            .iter()
            .filter(|(k, _)| **k != key)
            .min_by_key(|(_, (_, used))| *used)
            .map(|(k, _)| *k)
        else {
            break;
        };
        if let Some((evicted, _)) = cache.entries.remove(&oldest) {
            cache.bytes -= evicted.code().len();
        }
    }
}

pub(crate) struct Jsvm;

impl Engine for Jsvm {
    const PREEMPTIBLE: bool = false;
    #[cfg(test)]
    const PAGE_INTL: bool = true;

    /// Keeps compiled JSVM code caches in memory by source hash so reopening a page skips parsing.
    fn evaluate_script(
        context: &super::JSContext,
        name: &str,
        source: &str,
    ) -> Result<(super::JSValue, Key), String> {
        let started = std::time::Instant::now();
        let key = bytecode::key_for(name, source);
        if !source.as_bytes().contains(&0) {
            if let Some(cached) = cache_get(&key) {
                let size = cached.code().len();
                let value = context
                    .eval::<super::JSValue>(cached)
                    .map_err(|e| format!("VIEW_MODULE: {}", super::js_error(context, e)))?;
                bytecode::report(Outcome::Memory, size, started.elapsed());
                return Ok((value, key));
            }
            // V8 names a script when it loads it, so the bytecode carries the name for stack traces.
            let compiled = context
                .compile_to_bytecode(source.as_bytes())
                .map(|compiled| compiled.with_name(name));
            if let Ok(compiled) = compiled {
                let size = compiled.code().len();
                cache_put(key, compiled.clone());
                let value = context
                    .eval::<super::JSValue>(compiled)
                    .map_err(|e| format!("VIEW_MODULE: {}", super::js_error(context, e)))?;
                bytecode::report(Outcome::Miss, size, started.elapsed());
                return Ok((value, key));
            }
        }
        let value = context
            .eval::<super::JSValue>(rong::Source::from_bytes(source).with_name(name))
            .map_err(|e| format!("VIEW_MODULE: {}", super::js_error(context, e)))?;
        bytecode::report(Outcome::Miss, 0, started.elapsed());
        Ok((value, key))
    }

    /// Bounded by the checkpoints: a runaway job ends once the budget sets the page's flag.
    fn drain_jobs(context: &super::JSContext) -> Result<(), String> {
        context.runtime().run_pending_jobs();
        Ok(())
    }

    /// A failed page's flag stays set, so a job of its that still runs exits at its first
    /// checkpoint.
    fn discard_jobs(_context: &super::JSContext) {}
}
