//! Words the View runtime and the host share without a call (`__lingxiaHostWords`): word 0 marks
//! what waits for a take, word 1 holds the last render's environment reads. The runtime sets a
//! mark whenever it queues; a mark left after its queue emptied only costs a take that finds nothing.
use std::sync::atomic::Ordering;

/// The runtime's `runtime/host-words.js` names the same bits. `LOCAL` is exact: set exactly
/// while a local update or an invalidation waits.
pub(crate) const FAILURE: u32 = 2;
pub(crate) const PICKER: u32 = 4;
pub(crate) const HAPTIC: u32 = 8;
pub(crate) const REVEALS: u32 = 16;
pub(crate) const MEASURES: u32 = 32;
pub(crate) const KEYS: u32 = 64;
pub(crate) const REQUESTS: u32 = 128;
pub(crate) const ERRORS: u32 = 256;
pub(crate) const AUTOMATION: u32 = 512;
pub(crate) const TIMERS: u32 = 1024;
pub(crate) const LOCAL: u32 = 2048;
/// Set exactly while `requestAnimationFrame` callbacks wait for a frame.
pub(crate) const FRAME: u32 = 4096;
/// Set when any 2D `OffscreenCanvas` has draw ops waiting to flush at task end.
pub(crate) const OFFSCREEN_2D: u32 = 8192;
/// What a handler leaves for a render to show, or for the host to take with a rendered frame.
pub(crate) const DRAWS: u32 = LOCAL | REVEALS | MEASURES;
/// What a bridge step takes.
pub(crate) const BRIDGE: u32 = FAILURE | REQUESTS | ERRORS | AUTOMATION | TIMERS | LOCAL;

pub(crate) struct HostWords(rong::SharedBytes);

impl HostWords {
    /// Shares two words with `context` as a fixed global, before any runtime code loads.
    pub(crate) fn install(context: &super::JSContext) -> Result<Self, String> {
        let (buffer, shared) =
            super::JSArrayBuffer::new_shared(context, 8).map_err(|e| e.to_string())?;
        let view = super::JSTypedArray::<u32>::from_array_buffer(context, buffer, 0, Some(2))
            .map_err(|e| e.to_string())?;
        let define: super::JSFunc = context
            .eval(rong::Source::from_bytes(
                "(words => Object.defineProperty(globalThis, '__lingxiaHostWords', { value: words }))",
            ))
            .map_err(|e| super::js_error(context, e))?;
        let view = rong::IntoJSValue::into_js_value(view, context);
        define
            .call::<_, ()>(None, (view,))
            .map_err(|e| super::js_error(context, e))?;
        Ok(Self(shared))
    }

    /// Whether any of `bits` is marked: a take for them has something to hand over.
    pub(crate) fn marked(&self, bits: u32) -> bool {
        self.0.u32_at(0).load(Ordering::Relaxed) & bits != 0
    }

    /// Clears `bits` and returns whether any of them was set.
    pub(crate) fn take(&self, bits: u32) -> bool {
        self.0.u32_at(0).fetch_and(!bits, Ordering::Relaxed) & bits != 0
    }

    /// The environment reads the last render left.
    pub(crate) fn env_reads(&self) -> u32 {
        self.0.u32_at(1).load(Ordering::Relaxed)
    }
}
