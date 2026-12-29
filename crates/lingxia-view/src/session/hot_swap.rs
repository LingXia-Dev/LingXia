//! Dev sessions: replace the page module in place. A module built against the runtime this
//! isolate holds runs in it, and hook state stays by reference; one that brings another runtime
//! takes a new isolate and starts afresh. Scroll, focus and selection stay on the native side.
use super::*;

/// Where a swapped-in module runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Swapped {
    /// In this isolate, keeping its state, timers and resources.
    InPlace,
    /// In a new isolate, which starts with no state and no timers.
    Fresh,
}

impl ViewSession {
    /// Evaluate `source` as this page's module and render it once. On any failure the previous
    /// module keeps running as it was and the error is returned.
    pub fn swap_module(&mut self, source: &str) -> Result<Swapped, String> {
        let manifest = crate::engine::compatibility::validate(source)?;
        let hot = self.modules.contract == manifest.contract
            && self
                .modules
                .shares_runtime(manifest.chunk_build_id.as_deref())
            && self.execute(|| {
                self.context
                    .eval::<bool>(Source::from_bytes(
                        "typeof globalThis.__lingxiaHotSwap === 'object'",
                    ))
                    .map_err(|e| crate::engine::js_error(&self.context, e))
            })?;
        if hot {
            self.swap_in_place(source)?;
            Ok(Swapped::InPlace)
        } else {
            self.swap_isolate(source)?;
            Ok(Swapped::Fresh)
        }
    }

    /// Whether this isolate ran out of time and can run nothing more.
    pub(crate) fn interrupted(&self) -> bool {
        self.poisoned.get() || self.abort.is_set()
    }

    fn swap_in_place(&mut self, source: &str) -> Result<(), String> {
        self.eval("__lingxiaHotSwap.begin()")?;
        let module = self.module;
        let reads = (
            self.reads_host_context,
            self.reads_appearance,
            self.reads_viewport,
            self.reads_capsule,
        );
        let swapped = (|| {
            self.module = self.execute(|| {
                task::mark_module(&self.context, false)?;
                self.standard_timers.module(false);
                let module = self.modules.run_page(&self.context, source)?;
                let missing: String = self
                    .context
                    .eval(Source::from_bytes(format!(
                        "{RUNTIME_HOOKS:?}.find(name=>typeof globalThis['__lingxia'+name]!=='function')??''"
                    )))
                    .map_err(|e| e.to_string())?;
                if !missing.is_empty() {
                    return Err(format!(
                        "VIEW_MODULE: the page publishes no __lingxia{missing}; rebuild the lxapp"
                    ));
                }
                Ok(module)
            })?;
            seed_lowered(&self.context, &self.module);
            self.started(true)
        })();
        // Old module or new, page code runs as the page's tasks again.
        if !self.poisoned.get() {
            self.eval("__lingxiaPageTasks(true)")?;
        }
        self.standard_timers.module(true);
        match swapped {
            Ok(()) => self.eval("__lingxiaHotSwap.settle()"),
            Err(error) => {
                self.module = module;
                (
                    self.reads_host_context,
                    self.reads_appearance,
                    self.reads_viewport,
                    self.reads_capsule,
                ) = reads;
                // An interrupted isolate runs nothing more; the host replaces the page.
                if !self.poisoned.get()
                    && let Err(rollback) = self.eval("__lingxiaHotSwap.rollback()")
                {
                    log::warn!(target: "lingxia_view", "hot swap rollback failed: {rollback}");
                }
                Err(error)
            }
        }
    }

    fn swap_isolate(&mut self, source: &str) -> Result<(), String> {
        let runtime = RongJS::runtime();
        let budget = crate::engine::budget::Budget::new(&runtime);
        let mut fresh = Self::with_runtime(
            runtime,
            budget,
            source,
            false,
            self.console.clone(),
            self.chunks.clone(),
        )?;
        self.exchange_isolate(&mut fresh);
        self.set_package_base(self.package_base.clone())?;
        self.tell_os()?;
        // The new isolate's boxes, scroll visibility and players start unmeasured: report each anew.
        let reported = (
            std::mem::take(&mut self.boxes),
            std::mem::take(&mut self.boxes_due),
            std::mem::take(&mut self.visibility),
            std::mem::take(&mut self.video_reported),
        );
        if let Err(error) = self.started(false) {
            self.exchange_isolate(&mut fresh);
            (
                self.boxes,
                self.boxes_due,
                self.visibility,
                self.video_reported,
            ) = reported;
            return Err(error);
        }
        Ok(())
    }

    /// The swapped-in module takes the page's language and actions, and renders once now, so a
    /// module that cannot render never replaces one that can.
    fn started(&mut self, in_place: bool) -> Result<(), String> {
        // Until the new module has run, it is taken to read everything.
        self.reads_host_context = true;
        self.reads_appearance = true;
        self.reads_viewport = true;
        self.reads_capsule = true;
        if in_place {
            // Its first frame warms the engine, as a loaded one's does.
            self.warm.set(true);
        }
        let language = self.environment["language"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        self.ensure_language_catalogue(&language)?;
        if self.connected {
            self.eval("__lingxiaConfigureActions(globalThis.__lingxiaActionCatalog)")?;
        }
        self.typing = Default::default();
        if let Some((width, height, scale)) = self.viewport {
            self.prepare_trial(width, height, scale)?;
        }
        Ok(())
    }

    fn exchange_isolate(&mut self, other: &mut Self) {
        std::mem::swap(&mut self.context, &mut other.context);
        std::mem::swap(&mut self._runtime, &mut other._runtime);
        std::mem::swap(&mut self.budget, &mut other.budget);
        std::mem::swap(&mut self.abort, &mut other.abort);
        std::mem::swap(&mut self.modules, &mut other.modules);
        std::mem::swap(&mut self.dev_warnings, &mut other.dev_warnings);
        // Canvas ids belong to their isolate: each keeps its own drawings and signal.
        std::mem::swap(&mut self.canvas_due, &mut other.canvas_due);
        std::mem::swap(&mut self.canvas_animating, &mut other.canvas_animating);
        // Timers and overlay wakes belong to their isolate too.
        std::mem::swap(&mut self.timers, &mut other.timers);
        std::mem::swap(&mut self.standard_timers, &mut other.standard_timers);
        std::mem::swap(&mut self.bitmaps, &mut other.bitmaps);
        std::mem::swap(&mut self.bitmap_decodes, &mut other.bitmap_decodes);
        std::mem::swap(
            &mut self.offscreen2d_encodes,
            &mut other.offscreen2d_encodes,
        );
        std::mem::swap(&mut self.isolate, &mut other.isolate);
        // Fetch ids are unique across isolates: one the old isolate started lands on nothing.
        std::mem::swap(&mut self.clipboard, &mut other.clipboard);
        std::mem::swap(&mut self.fetches, &mut other.fetches);
        std::mem::swap(&mut self.yield_wanted, &mut other.yield_wanted);
        std::mem::swap(&mut self.task_window, &mut other.task_window);
        std::mem::swap(&mut self.web_commands, &mut other.web_commands);
        // Devices belong to their isolate: the old one's go with it.
        #[cfg(feature = "gpu")]
        {
            std::mem::swap(&mut self.webgpu, &mut other.webgpu);
            std::mem::swap(&mut self.webgpu_pending, &mut other.webgpu_pending);
            // Canvas rings are the page's, keyed by its renderer's scope: the new isolate draws
            // into the rings the old one showed, whose frames stay on show until it does.
            self.webgpu
                .borrow_mut()
                .set_scope(self.renderer.videos.scope());
            other
                .webgpu
                .borrow_mut()
                .set_scope(other.renderer.videos.scope());
        }
        #[cfg(feature = "audio")]
        {
            // Contexts belong to their isolate; the page's lxapp, visibility and wake stay.
            std::mem::swap(&mut self.audio, &mut other.audio);
            audio::carry(&other.audio, &self.audio);
        }
        std::mem::swap(&mut self.renderer.canvases, &mut other.renderer.canvases);
        // Requests and answers carry the isolate's tokens; the old isolate's die with it.
        std::mem::swap(&mut self.canvas_pictures, &mut other.canvas_pictures);
        std::mem::swap(&mut self.canvas_answers, &mut other.canvas_answers);
        std::mem::swap(&mut self.canvas_deferred, &mut other.canvas_deferred);
        std::mem::swap(&mut self.catalogue_chunk, &mut other.catalogue_chunk);
        std::mem::swap(&mut self.catalogue_source, &mut other.catalogue_source);
        std::mem::swap(
            &mut self.catalogue_languages,
            &mut other.catalogue_languages,
        );
        std::mem::swap(&mut self.loaded_languages, &mut other.loaded_languages);
        crate::engine::intl::update(&self.context, &self.intl);
        // Each isolate drives its own page's players, and hears loudness from its page.
        let _ = video::install(
            &self.context,
            self.renderer.videos.scope(),
            self.renderer.videos.presentation_writer(),
        );
        let _ = video::install(
            &other.context,
            other.renderer.videos.scope(),
            other.renderer.videos.presentation_writer(),
        );
        self.loud_sent.set(None);
        other.loud_sent.set(None);
        // The buffers each isolate referenced are its own, and so are the words it marks when
        // it queues something for a take.
        self.wire.swap(&other.wire);
        std::mem::swap(&mut self.words, &mut other.words);
        // Each keeps resolving against its own page's scales.
        let _ = self.wire.borrow_mut().set_scales(self.scales.clone());
        let _ = other.wire.borrow_mut().set_scales(other.scales.clone());
        // A swapped-in module's first frame warms the engine, as a loaded one's does.
        self.warm.swap(&other.warm);
        self.overrun.swap(&other.overrun);
        let poisoned = self.poisoned.get();
        self.poisoned.set(other.poisoned.get());
        other.poisoned.set(poisoned);
    }
}
