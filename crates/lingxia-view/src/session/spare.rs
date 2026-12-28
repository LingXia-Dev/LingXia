//! A View context with everything but its page run in it: what a page open would otherwise do
//! first, done ahead by the worker for its app's next page.
use super::*;
use crate::engine::{Active, Engine as _};

pub(crate) struct Prepared {
    pub(super) context: crate::engine::JSContext,
    pub(super) dev_warnings: crate::engine::DevWarnings,
    pub(super) canvas_due: Arc<std::sync::atomic::AtomicBool>,
    pub(super) timer_link: Arc<timers::TimerLink>,
    pub(super) standard_timers: std_timers::StandardTimers,
    pub(super) canvas_animating: canvas::Animating,
    pub(super) renderer: Renderer,
    pub(super) canvas_measure: Arc<std::sync::Mutex<canvas::Measurer>>,
    pub(super) canvas_pictures: canvas::Pictures,
    pub(super) abort: crate::engine::budget::Abort,
    pub(super) words: crate::engine::words::HostWords,
    pub(super) console: crate::engine::console::ConsoleSlot,
    pub(super) modules: crate::engine::script::Modules,
    pub(super) clipboard: clipboard::Shared,
    pub(super) fetches: fetch::Shared,
    pub(super) bitmaps: bitmaps::Bitmaps,
    pub(super) bitmap_decodes: bitmaps::Shared,
    pub(super) offscreen2d_encodes: offscreen2d::SharedEncodes,
    pub(super) yield_wanted: std::rc::Rc<Cell<bool>>,
    #[cfg(feature = "audio")]
    pub(super) audio: audio::AudioState,
    pub(super) task_window: std::rc::Rc<Cell<bool>>,
    pub(super) web_commands: webview::Commands,
    #[cfg(feature = "gpu")]
    pub(super) webgpu: webgpu::WebGpuState,
    #[cfg(feature = "gpu")]
    pub(super) webgpu_pending: std::rc::Rc<Cell<bool>>,
    chunk_build_id: Option<String>,
    /// The chunks run ahead, which the page must require for this context to fit it.
    chunks_run: Vec<String>,
    dev_globals: bool,
}

impl Prepared {
    /// A fresh context of `runtime` with its installs, hardening and module host, and `warm`
    /// (`lx:view/<id>` chunks) already required.
    pub(crate) fn new(
        runtime: &crate::engine::JSRuntime,
        budget: &crate::engine::budget::Budget,
        chunks: Option<crate::engine::chunks::ChunkLoader>,
        chunk_build_id: Option<String>,
        warm: &[String],
        contract: &str,
    ) -> Result<Self, String> {
        let dev_globals = crate::engine::dev_globals();
        let context = runtime.context();
        let dev_warnings = crate::engine::DevWarnings::default();
        let canvas_due = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let timer_link = Arc::new(timers::TimerLink::default());
        let canvas_animating = canvas::Animating::default();
        let renderer = Renderer::default();
        let canvas_measure = Arc::new(std::sync::Mutex::new(canvas::Measurer::new(&renderer)));
        let canvas_pictures = canvas::Pictures::default();
        let clipboard = clipboard::Shared::default();
        let fetches = fetch::Shared::default();
        let bitmaps = bitmaps::Bitmaps::default();
        let bitmap_decodes = bitmaps::Shared::default();
        let offscreen2d_encodes = offscreen2d::SharedEncodes::default();
        let yield_wanted = std::rc::Rc::new(Cell::new(false));
        #[cfg(feature = "audio")]
        let audio = audio::Audio::new();
        let task_window = std::rc::Rc::new(Cell::new(false));
        let web_commands = webview::Commands::default();
        #[cfg(feature = "gpu")]
        let webgpu = webgpu::WebGpu::new(renderer.videos.scope(), &bitmaps);
        #[cfg(feature = "gpu")]
        let webgpu_pending = std::rc::Rc::new(Cell::new(false));
        let video_scope = renderer.videos.scope();
        let video_orientation = renderer.videos.presentation_writer();
        let (abort, abort_view) = crate::engine::budget::Abort::install(&context)?;
        let words = crate::engine::words::HostWords::install(&context)?;
        let standard_timers = std_timers::install(&context)?;
        let (installed, _) = budget.run(&abort, eval_limit(), eval_limit(), || {
            crate::engine::compatibility::install_reader(&context, contract)?;
            crate::engine::install_dev_globals(&context, &dev_warnings)?;
            canvas::install(
                &context,
                &canvas_due,
                &canvas_animating,
                &canvas_measure,
                &canvas_pictures,
            )?;
            timers::install(&context, &timer_link)?;
            let console = crate::engine::console::install(&context)?;
            crate::engine::refresh_stack(&context);
            crate::engine::intl::install(&context)?;
            crate::engine::web::install(&context)?;
            clipboard::install(&context, &clipboard)?;
            fetch::install(&context, &fetches)?;
            bitmaps::install(&context, &bitmaps, &bitmap_decodes)?;
            offscreen2d::install(&context, &bitmaps, &canvas_measure, &offscreen2d_encodes)?;
            task::install(&context, &yield_wanted)?;
            task::install_window(&context, &task_window)?;
            webview::install(&context, &web_commands)?;
            #[cfg(feature = "gpu")]
            webgpu::install(&context, &webgpu, &webgpu_pending)?;
            video::install(&context, video_scope, video_orientation)?;
            #[cfg(feature = "audio")]
            audio::install(&context, &audio)?;
            crate::engine::init_context(&context);
            crate::engine::defer_collections(&context);
            crate::engine::script::harden(&context)?;
            let modules = crate::engine::script::Modules::boot(
                &context,
                abort_view,
                chunks,
                chunk_build_id.clone(),
                contract,
            )?;
            for specifier in warm {
                modules.require(&context, specifier)?;
            }
            Active::drain_jobs(&context)?;
            Ok((console, modules))
        });
        let (console, modules) = installed.inspect_err(|_| Active::discard_jobs(&context))?;
        Ok(Self {
            context,
            dev_warnings,
            canvas_due,
            timer_link,
            standard_timers,
            canvas_animating,
            renderer,
            canvas_measure,
            canvas_pictures,
            abort,
            words,
            console,
            modules,
            clipboard,
            fetches,
            bitmaps,
            bitmap_decodes,
            offscreen2d_encodes,
            yield_wanted,
            #[cfg(feature = "audio")]
            audio,
            task_window,
            web_commands,
            #[cfg(feature = "gpu")]
            webgpu,
            #[cfg(feature = "gpu")]
            webgpu_pending,
            chunk_build_id,
            chunks_run: warm.to_vec(),
            dev_globals,
        })
    }

    /// Whether page `source`, built against `chunk_build_id`, can run here: it requires every
    /// chunk run ahead, and the dev globals are as they were.
    pub(crate) fn fits(&self, source: &str, chunk_build_id: Option<&str>) -> bool {
        self.chunk_build_id.as_deref() == chunk_build_id
            && self.dev_globals == crate::engine::dev_globals()
            && self.chunks_run.iter().all(|specifier| {
                source.contains(&format!("\"{specifier}\""))
                    || source.contains(&format!("'{specifier}'"))
            })
    }
}
