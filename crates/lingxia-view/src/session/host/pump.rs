//! Frame sequencing: sample, prepare on the worker, present on vsync, then run
//! the presented frame's effects, reach, images and animation wakeup.
use super::environment::HostEnvironment;
use super::{FrameSnapshot, FrameTiming, Guard, Inner, STALL_AFTER};
use crate::interaction::frame::PresentedFrame;
use crate::platform::{FrameEnvironment, PlatformAdapter};
use crate::session::lifecycle::{CommitTicket, PageTicket, SurfaceTicket};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A frame prepared on the worker, waiting for vsync.
pub(super) struct Prepared<F> {
    frame: F,
    environment: crate::platform::FrameEnvironment,
    snapshot: Arc<FrameSnapshot>,
    surface: SurfaceTicket,
    page: PageTicket,
    revision: u64,
    offsets: HashMap<String, f32>,
    timing: FrameTiming,
    prepared_at: Instant,
    /// Its View run read `(host_context, capsule)`.
    reads_host_context: bool,
    reads_capsule: bool,
    pacing: Pacing,
    flight: u64,
}

/// Ends a flight's landing: a frame start held back meanwhile runs now.
pub(super) struct Landed<A: PlatformAdapter>(pub(super) Arc<Inner<A>>);

impl<A: PlatformAdapter> Drop for Landed<A> {
    fn drop(&mut self) {
        let owed = {
            let mut main = self.0.main();
            std::mem::take(&mut main.landing).1
        };
        if owed {
            self.0.start_for_input();
        }
    }
}

/// A frame job on the worker.
#[derive(Clone, Copy)]
pub(super) struct Flight {
    pub(super) id: u64,
    /// Started while the frame before it waited for its vsync.
    pub(super) ahead: bool,
    /// The input sequence it ran.
    pub(super) input: u64,
    /// Dispatched while the page was hidden, behind a navigation hold.
    pub(super) background: bool,
}

/// What frame statistics need to know about a frame beyond its timing.
#[derive(Clone, Copy, Default)]
pub(super) struct Pacing {
    demand: Duration,
    input: Option<Duration>,
    /// The refresh it was meant for and the refresh interval, set at vsync.
    target: Duration,
    interval: Duration,
    /// When the display took the frame.
    done: Duration,
    /// When the frame was requested from the worker, and its vsync.
    requested: Duration,
    vsync: Duration,
    /// The newest pointer position the frame shows, for the HUD's trail.
    point: Option<[f32; 2]>,
}

impl<F> Prepared<F> {
    pub(super) fn input(&self) -> Option<Duration> {
        self.pacing.input
    }
}

/// A presented frame waiting for the adapter to put it on screen.
pub(super) struct Deferred {
    environment: crate::platform::FrameEnvironment,
    snapshot: Arc<FrameSnapshot>,
    surface: SurfaceTicket,
    page: PageTicket,
    revision: u64,
    offsets: HashMap<String, f32>,
    timing: FrameTiming,
    vsync: Instant,
    pacing: Pacing,
    flight: u64,
}

// An internal signal, never surfaced; the frame is simply skipped.
use crate::session::FRAME_DECLINED as DECLINED;

/// Declined frames retried at the next vsync with nothing else pending.
const DECLINED_RETRIES: u32 = 4;

/// Refused presents retried at once; after them a page on screen tries again every
/// [`REFUSED_PAUSE`], and sooner when the platform reports a change.
pub(super) const REFUSED_PRESENTS: u32 = 4;

const REFUSED_PAUSE: Duration = Duration::from_secs(1);

/// How long a shown page may owe a frame before a running test hears of it.
/// Windows GPU presents can stall for over a second during a stepped burst or
/// video player swap; other platforms keep the strict gate.
#[cfg(target_os = "windows")]
pub const FRAME_GAP: Duration = Duration::from_secs(3);
#[cfg(not(target_os = "windows"))]
pub const FRAME_GAP: Duration = Duration::from_secs(1);

/// On a software GPU rasterizer (e.g. Windows WARP in headless CI VMs), a single normal frame can
/// take 1–4 s on CPU; keep the health gate active for real hangs without failing normal frames.
pub const SOFTWARE_FRAME_GAP: Duration = Duration::from_secs(10);

/// On a macOS guest opening a page takes about a second, and a frame owed meanwhile up to two.
const VIRTUAL_FRAME_GAP: Duration = Duration::from_secs(3);

/// The wait past `threshold` for a frame asked for at `demand` and presented at `now`, timed
/// from no earlier than the page was shown. None when the window stopped, started, or became
/// covered or uncovered while the frame was owed: the platform may stall its present then.
fn frame_gap_past(
    demand: Duration,
    shown_at: Duration,
    window_changed_at: Option<Duration>,
    now: Duration,
    threshold: Duration,
) -> Option<Duration> {
    let owed_from = demand.max(shown_at);
    if window_changed_at.is_some_and(|at| at >= owed_from) {
        return None;
    }
    let owed = now.saturating_sub(owed_from);
    (owed > threshold).then_some(owed)
}

/// Where a frame owed since `owed_from` for `owed` spent it. What no stage accounts for, the
/// built frame waited for the main thread to take it. A frame begun before it was owed (the page
/// was hidden then) has stages that say nothing of the wait.
fn gap_account(
    owed_from: Duration,
    owed: Duration,
    requested: Duration,
    timing: &FrameTiming,
) -> String {
    let whole = owed.as_millis();
    if requested < owed_from {
        return format!(
            "frame gap {whole} ms: stages unknown, the frame was begun before the page was shown"
        );
    }
    let ms = |us: u64| us / 1000;
    let behind = requested - owed_from;
    let stages = timing.queue_us + timing.worker_us + timing.wait_us + timing.main_us;
    let untaken = micros(owed.saturating_sub(behind)).saturating_sub(stages);
    let [scene, encode, submit, present] = timing.gpu_us.map(ms);
    format!(
        "frame gap {whole} ms: behind the frame before {}, to the worker {}, building {}, to the main thread {}, to vsync {}, to the screen {} (main thread at work {}; gpu: scene {scene}, encode {encode}, submit {submit}, present {present})",
        behind.as_millis(),
        ms(timing.queue_us),
        ms(timing.worker_us),
        ms(untaken),
        ms(timing.wait_us),
        ms(timing.main_us),
        ms(timing.main_work_us),
    )
}

/// The gap logic at a fixed 1 s threshold; each platform's `FRAME_GAP` differs.
#[cfg(test)]
fn frame_gap(
    demand: Duration,
    shown_at: Duration,
    window_changed_at: Option<Duration>,
    now: Duration,
) -> Option<Duration> {
    frame_gap_past(
        demand,
        shown_at,
        window_changed_at,
        now,
        Duration::from_secs(1),
    )
}

fn micros(duration: Duration) -> u64 {
    u64::try_from(duration.as_micros()).unwrap_or(u64::MAX)
}

/// Where a frame that shows input spent the time from that input to its refresh.
fn input_probes(pacing: &Pacing, timing: &FrameTiming, input: Duration, present: Duration) {
    use crate::session::probe::{Probe, sample};
    if !cfg!(debug_assertions) {
        return;
    }
    let span = |from: Duration, to: Duration| micros(to.saturating_sub(from));
    sample(Probe::InputSlot, true, span(input, pacing.requested));
    sample(Probe::InputQueue, true, timing.queue_us);
    sample(Probe::InputBuild, true, timing.worker_us);
    sample(Probe::InputHold, true, timing.wait_us);
    sample(Probe::InputPresent, true, span(pacing.vsync, pacing.done));
    sample(Probe::InputScanout, true, span(pacing.done, present));
    sample(Probe::InputToPresent, true, span(input, present));
    if timing.gpu_us != [0; 4] {
        let [scene, encode, submit, presented] = timing.gpu_us;
        sample(Probe::DrawScene, true, scene);
        sample(Probe::DrawEncode, true, encode);
        sample(Probe::DrawSubmit, true, submit);
        sample(Probe::DrawPresent, true, presented);
    }
}

struct Request {
    environment: FrameEnvironment,
    surface: SurfaceTicket,
    page: PageTicket,
    rebuild: bool,
    revision: u64,
    offsets: HashMap<String, f32>,
    pinned_rows: HashMap<String, Vec<usize>>,
    /// Regions the reader or a reveal moved that no presented frame shows yet, each with
    /// whether it is at its bottom.
    scroll_moves: HashMap<String, bool>,
    /// Regions a glide is moving.
    gliding: std::collections::HashSet<String>,
    /// How far measuring had moved each list's rows under `offsets`.
    bases: HashMap<String, (u64, f64)>,
    caret: bool,
    /// A hidden page's catch-up frame keeps animation time parked.
    visible: bool,
    /// When the frame is expected on screen.
    sample: Duration,
    /// Built on the frame still waiting for its vsync.
    ahead: bool,
    /// Reported in frame metrics once frames ahead were given up.
    single_target: bool,
    dropped_activations: u64,
    activations: u64,
    pacing: Pacing,
    hud: Option<crate::scene::hud::Hud>,
    problems: Option<String>,
    /// The banner confirms a copy instead of offering one.
    problems_copied: bool,
}

impl<A: PlatformAdapter> Inner<A> {
    /// Prepare a frame when the page can present: at once when the worker is free, else
    /// as soon as the frame it prepares is handed over.
    pub(super) fn schedule(self: &Arc<Self>) {
        self.start(true);
    }

    /// Start the frame that runs the queued input first, when one can start now. It draws only
    /// if that input changed something or a frame is wanted anyway.
    pub(super) fn start_for_input(self: &Arc<Self>) {
        self.start(false);
    }

    fn start(self: &Arc<Self>, wanted: bool) {
        let asked = self.adapter.now();
        if wanted {
            self.main().demand_at.get_or_insert(asked);
        }
        let environment = self.adapter.environment().map(|mut environment| {
            self.main().host_environment.complete(&mut environment);
            environment
        });
        // Chrome takes the palette this page renders with, before the frame that shows it.
        // The environment it was derived from derives it again: no palette decode per frame.
        if let Some(environment) = &environment
            && self.main().chrome_from.as_ref() != Some(environment)
        {
            let chrome = crate::platform::HostChrome::from_environment(
                &environment.value,
                environment.floats,
            );
            let changed = {
                let mut main = self.main();
                main.chrome_from = Some(environment.clone());
                !main.disposed && main.chrome.replace(chrome) != Some(chrome)
            };
            if changed {
                self.adapter.host_chrome(&chrome);
            }
        }
        let (request, background, flight, wanted) = {
            let mut main = self.main();
            main.animation_timer += u64::from(wanted);
            main.pending |= wanted;
            if main.disposed {
                return;
            }
            let Some(environment) = environment else {
                return;
            };
            // A target with no size yet would only take a frame thrown away once it has one.
            if environment.width == 0 || environment.height == 0 {
                return;
            }
            match main.stalled_at {
                Some(stall) if stall == super::stall_key(&environment) => {
                    main.pending = false;
                    return;
                }
                Some(_) => {
                    main.stalled_at = None;
                    main.failure_repeats = 0;
                    main.panics = 0;
                }
                None => {}
            }
            let fine = environment.value.pointer == crate::protocol::env::Pointer::Fine;
            main.interaction.set_fine_pointer(fine);
            main.interaction
                .set_touch_target(crate::platform::touch_target(&environment.value));
            main.text_menu.set_fine_pointer(fine);
            main.interaction
                .set_obscured(crate::platform::obscured(&environment.value));
            if main.environment.as_ref().is_some_and(|held| {
                !super::environment::same_appearance(&held.value, &environment.value)
            }) {
                main.appearance_asked = Some(asked);
                log::debug!(
                    target: "lingxia_view",
                    "appearance {}: frame asked",
                    super::environment::appearance_label(&environment.value)
                );
            }
            let exact_same = main.environment.as_ref() == Some(&environment);
            let same = exact_same
                || main.environment.as_ref().is_some_and(|held| {
                    if main.visible {
                        main.host_environment.same(held, &environment)
                    } else {
                        main.host_environment.same_at_rest(held, &environment)
                    }
                });
            let without_view = !same
                && main
                    .environment
                    .as_ref()
                    .is_some_and(|held| main.host_environment.without_view(held, &environment));
            if same {
                if !exact_same {
                    // Host context only this page's View ignores: keep it for the next run, rebuild nothing.
                    main.environment = Some(environment.clone());
                }
            } else {
                main.environment = Some(environment.clone());
                main.pending = true;
                // A frame already being built is judged at its vsync by what its View read. An
                // appearance or viewport change its View never read repaints or relays out
                // the committed records instead.
                main.dirty |= !without_view;
                // A kept hidden frame no longer matches; catch up so a return can show at once.
                // A parked page left: it renders nothing until the next connection.
                if !main.visible
                    && main.presented_environment.is_some()
                    && !main.interaction.parked()
                {
                    main.catch_up = true;
                }
            }
            // One frame on the worker at a time, and at most one waiting behind the next vsync.
            // A deferred frame on its way to the screen counts as the one waiting.
            let waiting = main.prepared.is_some() || main.deferred.is_some();
            if main.landing.0 {
                main.landing.1 = true;
                return;
            }
            if main.in_flight.is_some()
                || main.next_prepared.is_some()
                || (main.deferred.is_some() && main.prepared.is_some())
                || (waiting && !main.ahead_allowed())
                || main.finger_holds_ahead()
            {
                return;
            }
            let ahead = waiting;
            // A page waiting to replace the shown one builds its first frame as shown work.
            let revealing = main.reveal.waiting();
            let background = !main.visible && !revealing;
            // A parked page renders nothing, even while still on screen: its worker may not have
            // reset yet, and a frame of the old document would un-park it.
            let surface = if main.interaction.parked() {
                None
            } else if main.visible {
                self.lifecycle.frame()
            } else if main.catch_up || revealing {
                self.lifecycle.frame_hidden()
            } else {
                None
            };
            let Some(surface) = surface else {
                return;
            };
            let request = Request {
                environment,
                surface,
                page: self.lifecycle.page(),
                rebuild: main.dirty || main.snapshot.is_none(),
                revision: main.interaction.scroll().revision(),
                offsets: main.interaction.offsets(),
                pinned_rows: main.interaction.pinned_rows(),
                scroll_moves: main.interaction.scroll().moves(),
                gliding: main.interaction.scroll().gliding(),
                bases: main.interaction.scroll().bases(),
                caret: !main.caret.hidden,
                visible: main.visible,
                sample: Duration::ZERO,
                ahead,
                single_target: main.single_target,
                dropped_activations: main.dropped_activations,
                activations: main.activations,
                pacing: Pacing {
                    demand: main.demand_at.take().unwrap_or(asked),
                    input: main.telemetry.stats.take_input(asked),
                    requested: asked,
                    point: main.telemetry.stats.take_point(),
                    ..Pacing::default()
                },
                hud: main.hud.then(|| main.telemetry.stats.hud(asked)),
                problems: match (&main.swap_failure, &main.problems) {
                    (Some(failure), Some(problems)) => Some(format!("{failure}\n\n{problems}")),
                    (failure, problems) => failure.clone().or_else(|| problems.clone()),
                },
                problems_copied: main
                    .problems_copied_at
                    .is_some_and(|at| asked.saturating_sub(at) < super::problems::COPIED_FOR),
            };
            let wanted =
                main.pending || request.rebuild || main.animating || main.retarget || !main.visible;
            main.dirty = false;
            main.pending = false;
            main.next_flight += 1;
            let flight = Flight {
                id: main.next_flight,
                ahead,
                input: main.input_seq,
                background,
            };
            main.in_flight = Some(flight);
            (request, background, flight, wanted)
        };
        let now = self.motion_now();
        let frozen = self.motion_frozen();
        let mut request = request;
        if request.visible && !frozen {
            request.sample = self.main().expected_vsync(now, u32::from(flight.ahead));
        } else {
            request.sample = now;
        }
        let surface = request.surface;
        let page = request.page;
        let revision = request.revision;
        let offsets = request.offsets.clone();
        let environment = request.environment.clone();
        let pacing = request.pacing;
        let mut timing = FrameTiming {
            caret_visible: request.caret,
            ..Default::default()
        };
        let queued = Instant::now();
        self.work_at(
            background,
            Guard::Page(page),
            move |inner, session| {
                let started = Instant::now();
                // Input the user made on the presented frame runs before this frame renders.
                let input = inner.run_input(session);
                request.rebuild |= input.changed.is_some();
                let rebuild = request.rebuild;
                if !(wanted || rebuild || input.canvas) {
                    return Ok((input, false, None, (true, true)));
                }
                #[cfg(test)]
                {
                    let mut main = inner.main();
                    if main.prepare_panics > 0 {
                        main.prepare_panics -= 1;
                        drop(main);
                        panic!("test fault while preparing");
                    }
                }
                // A background frame waits behind shown pages' work, which may have parked this
                // page's timeline at a later time meanwhile: it samples when it runs.
                let now = if background {
                    let now = inner.motion_now().max(now);
                    request.sample = request.sample.max(now);
                    now
                } else {
                    now
                };
                let prepared = inner.prepare(session, request, now);
                let reads = session.reads_host_context();
                let reads_capsule = session.reads_capsule();
                {
                    let mut main = inner.main();
                    main.host_environment.set_reads_host_context(reads);
                    main.host_environment
                        .set_reads_appearance(session.reads_appearance());
                    main.host_environment
                        .set_reads_viewport(session.reads_viewport());
                    main.host_environment.set_reads_capsule(reads_capsule);
                }
                // Only a View step can ask for a measurement, and every one rebuilds.
                if rebuild
                    && let Ok(measures) = session.take_frame_measures()
                    && !measures.is_empty()
                {
                    inner.main().frame_measures.extend(measures);
                }
                if session.frame_events_due() {
                    inner.main().boxes_due = true;
                }
                if session.visibility_unsettled() {
                    inner.main().visible_unsettled = true;
                }
                inner.main().clock.step = session.clock_step();
                // `useKeyCommand`s change only at a commit.
                if rebuild && let Ok(Some(commands)) = session.take_key_commands() {
                    inner.main().interaction.set_key_commands(&commands);
                }
                if rebuild && let Ok(Some(pulse)) = session.take_haptic() {
                    inner.main().haptic_due = Some(pulse);
                }
                // A handler's `reveal(id)` waits for this frame: it may be the one that mounts the element.
                if rebuild
                    && let Ok(ids) = session.take_reveals()
                    && !ids.is_empty()
                {
                    let mut main = inner.main();
                    main.reveals.extend(
                        ids.into_iter()
                            .map(|(id, block_start)| (flight.id, id, block_start)),
                    );
                }
                let prepared = prepared.map(|prepared| {
                    (
                        prepared,
                        micros(started - queued),
                        micros(started.elapsed()),
                    )
                });
                Ok((input, rebuild, Some(prepared), (reads, reads_capsule)))
            },
            move |inner, result| {
                let _landed = Landed(inner.clone());
                let measures = std::mem::take(&mut inner.main().frame_measures);
                for (token, ms) in measures {
                    inner.frame_measure(token, ms);
                }
                if let Some(pulse) = inner.main().haptic_due.take() {
                    inner
                        .adapter
                        .apply(&[crate::interaction::view::Effect::Haptic { pulse }]);
                }
                // After this frame: the page renders again only if a callback changed state.
                if std::mem::take(&mut inner.main().boxes_due) {
                    inner.hear(page, Box::new(|session| session.report_frame_events()));
                }
                if std::mem::take(&mut inner.main().visible_unsettled) {
                    inner.settle_visible_later(page);
                }
                inner.sync_clock();
                let (current, missed) = {
                    let mut main = inner.main();
                    let current = main.in_flight.is_some_and(|f| f.id == flight.id);
                    if current {
                        main.in_flight = None;
                        main.landing = (true, false);
                    }
                    // Input came after it started while another frame still waits: drawing
                    // that input now beats queueing this one behind it.
                    let missed = main.prepared.is_some() && flight.input < main.input_seq;
                    (current, missed)
                };
                let (input, rebuild, prepared, (reads_host_context, reads_capsule)) = match result {
                    Some(Ok((input, _, None, _))) => {
                        inner.input_ran(input, false);
                        return inner.not_drawn();
                    }
                    Some(Ok((input, rebuild, prepared, reads))) => {
                        (Some(input), rebuild, prepared, reads)
                    }
                    Some(Err(error)) => (None, false, Some(Err(error)), (true, true)),
                    None => (None, false, None, (true, true)),
                };
                // A frame that failed rendering the input reports that failure itself.
                let rendered =
                    current && matches!(&prepared, Some(Ok(((Some(_), _), ..))) | Some(Err(_)));
                if let Some(mut input) = input {
                    // That frame's own update says what is left to draw after it.
                    if current
                        && matches!(&prepared, Some(Ok(((Some(_), _), ..))))
                        && let Ok(Some((_, update))) = &mut input.update
                    {
                        update.local_changed = false;
                        update.canvas = false;
                    }
                    inner.input_ran(input, rendered);
                }
                match prepared {
                    Some(Ok(((Some((frame, snapshot)), update), queue_us, worker_us))) => {
                        timing.rebuild = rebuild;
                        timing.queue_us = queue_us;
                        timing.worker_us = worker_us;
                        inner.main().built(Duration::from_micros(worker_us));
                        if let Some((connection, update)) = update {
                            inner.publish(connection, update);
                        }
                        if current {
                            let overruns =
                                u32::from(snapshot.overrun.is_some()) + snapshot.canvas_overruns;
                            let at = inner.adapter.now();
                            let mut main = inner.main();
                            for _ in 0..overruns {
                                main.telemetry.budget_overrun(at);
                            }
                        }
                        if let Some(overrun) = &snapshot.overrun
                            && current
                        {
                            inner.adapter.warn(overrun);
                        }
                        {
                            let mut main = inner.main();
                            main.retarget = false;
                            // Its own acknowledgement sets the next wakeup.
                            main.animation_timer += 1;
                        }
                        let stale_surface = !inner.lifecycle.is_current_surface(surface);
                        if !current || missed || stale_surface {
                            // Built on a frame that will not present, for a surface ticket
                            // already invalidated by resize, or missing newer input: a fresh
                            // frame replaces it immediately without waiting for vsync.
                            let mut main = inner.main();
                            main.release_input(pacing.input);
                            if missed && current {
                                main.drop_prepared();
                            }
                            let keep_native = !rebuild
                                && !missed
                                && main.environment.as_ref().is_some_and(|now| {
                                    main.host_environment.without_view(&environment, now)
                                });
                            main.dirty |= !keep_native;
                            drop(main);
                            return inner.schedule_more();
                        }
                        // The frame showing these writes is built and queued for the display:
                        // Logic may write the next one while this one draws and presents.
                        inner.release_acks(snapshot.data_revision);
                        let prepared = Prepared {
                            frame,
                            environment,
                            snapshot,
                            surface,
                            page,
                            revision,
                            offsets,
                            timing,
                            prepared_at: Instant::now(),
                            reads_host_context,
                            reads_capsule,
                            pacing,
                            flight: flight.id,
                        };
                        {
                            let mut main = inner.main();
                            if main.prepared.is_some() {
                                main.next_prepared = Some(prepared);
                            } else {
                                main.prepared = Some(prepared);
                            }
                        }
                        inner.request_frame();
                        inner.schedule_more();
                        if rebuild {
                            inner.collect_between_frames(page);
                        }
                    }
                    Some(Ok(((None, update), ..))) => {
                        if let Some((connection, update)) = update {
                            inner.publish(connection, update);
                        }
                        if !current {
                            return inner.schedule_more();
                        }
                        let (retry, pending) = {
                            let mut main = inner.main();
                            main.dirty = true;
                            // Presenting a held frame frees a target; the next vsync retries.
                            main.declined |= main.prepared.is_some() || main.deferred.is_some();
                            let retry = (main.animating || flight.ahead)
                                && !main.declined
                                && !main.disposed;
                            let owed = std::mem::take(&mut main.retarget);
                            let pending = (main.pending || owed) && !main.disposed;
                            // A declined frame may carry the only change (a reveal after the
                            // keyboard): when nothing else asks for another, a few come on their own.
                            main.declined_retries += 1;
                            let alone = !retry
                                && !pending
                                && !main.declined
                                && !main.disposed
                                && main.declined_retries <= DECLINED_RETRIES;
                            (retry || alone, pending)
                        };
                        if retry {
                            inner.after(Duration::from_millis(16), move |host| host.schedule());
                        } else if pending {
                            inner.schedule();
                        }
                    }
                    Some(Err(error)) if current && error == crate::session::AHEAD_REFUSED => {
                        // The session holds frames this host dropped: a fresh frame replaces them.
                        {
                            let mut main = inner.main();
                            #[cfg(test)]
                            {
                                main.ahead_refusals += 1;
                            }
                            main.release_input(pacing.input);
                            main.drop_prepared();
                            if let Some(next) = main.next_prepared.take() {
                                main.release_input(next.input());
                            }
                            main.dirty = true;
                        }
                        inner.schedule_more();
                    }
                    Some(Err(error)) if current => inner.unprepared(Some(error), surface, page),
                    Some(Err(_)) => inner.schedule_more(),
                    None if current => inner.unprepared(None, surface, page),
                    None => inner.schedule_more(),
                }
            },
        );
    }

    /// A frame started for input that changed nothing: whatever counted on it is asked for.
    fn not_drawn(self: &Arc<Self>) {
        let wanted = {
            let mut main = self.main();
            let missed = std::mem::take(&mut main.wake_missed);
            missed || std::mem::take(&mut main.retarget)
        };
        if wanted {
            self.schedule();
        } else {
            self.schedule_more();
        }
    }

    /// With a frame queued for the display and nothing else for the worker, run between-frame
    /// maintenance (lowered-style persistence, deferred JIT compilation, and proactive GC) now
    /// rather than inside a later frame's View step. Left until pointer contact ends so drags
    /// never stall on JIT compilation or collection.
    pub(super) fn collect_between_frames(self: &Arc<Self>, page: PageTicket) {
        self.maintain(page, None);
    }

    fn maintain(self: &Arc<Self>, page: PageTicket, after: Option<CommitTicket>) {
        let idle = |inner: &Arc<Self>| {
            let main = inner.main();
            main.in_flight.is_none() && !main.pending && !main.disposed && !main.pointer_down
        };
        if !idle(self) {
            return;
        }
        self.work_at(
            true,
            Guard::Page(page),
            move |inner, session| Ok(session.maintain_for_host(idle(inner), after)),
            move |inner, result| {
                let Some(Ok(Some(commit))) = result else {
                    return;
                };
                {
                    let mut main = inner.main();
                    if !inner.lifecycle.is_current_page(page) || main.collection_wake == Some(page)
                    {
                        return;
                    }
                    main.collection_wake = Some(page);
                }
                inner.after(Duration::from_millis(64), move |host| {
                    {
                        let mut main = host.main();
                        if main.collection_wake != Some(page)
                            || !host.lifecycle.is_current_page(page)
                        {
                            return;
                        }
                        main.collection_wake = None;
                    }
                    host.maintain(page, Some(commit));
                });
            },
        );
    }

    /// Draws another frame of the same View, from any thread.
    fn redrawer(self: &Arc<Self>) -> Arc<dyn Fn() + Send + Sync> {
        let inner = Arc::downgrade(self);
        Arc::new(move || {
            let Some(strong) = inner.upgrade() else {
                return;
            };
            let inner = inner.clone();
            strong.adapter.post(Box::new(move || {
                if let Some(inner) = inner.upgrade() {
                    inner.schedule();
                }
            }));
        })
    }

    pub(super) fn schedule_more(self: &Arc<Self>) {
        let wanted = {
            let main = self.main();
            (main.pending || main.animating || main.dirty) && !main.disposed && !main.gave_up()
        };
        if wanted {
            self.schedule();
        }
    }

    /// Answer the View's `measureFrames` window `token` once `ms` passed.
    fn frame_measure(self: &Arc<Self>, token: u64, ms: u64) {
        let page = self.lifecycle.page();
        let window = Duration::from_millis(ms);
        self.after(window, move |inner| {
            if !inner.lifecycle.is_current_page(page) || inner.main().disposed {
                return;
            }
            let now = inner.adapter.now();
            let stats = inner.main().telemetry.stats.summary(now, window);
            inner.work(
                Guard::Page(page),
                move |inner, session| {
                    session.frame_measured(token, &stats)?;
                    inner.drained(session)
                },
                |inner, result| {
                    if let Some(Ok(Some((connection, update)))) = result {
                        inner.publish(connection, update);
                    }
                    if !inner.main().disposed {
                        inner.main().dirty = true;
                        inner.schedule();
                    }
                },
            );
        });
    }

    #[allow(clippy::type_complexity)]
    fn prepare(
        self: &Arc<Self>,
        session: &mut crate::ViewSession,
        request: Request,
        now: Duration,
    ) -> Result<
        (
            Option<(A::Frame, Arc<FrameSnapshot>)>,
            Option<(
                crate::session::lifecycle::ConnectionTicket,
                super::BridgeUpdate,
            )>,
        ),
        String,
    > {
        let page = request.page;
        let FrameEnvironment {
            width,
            height,
            scale,
            value,
            tab_bar,
            floats,
        } = request.environment;
        let mut loaded_images = 0;
        let mut image_buckets = Default::default();
        if !session.renderer.videos.has_resolver()
            && let Some(resolver) = self.adapter.video_resolver()
        {
            session.renderer.videos.set_resolver(resolver);
        }
        if !session.has_picture_writer()
            && let Some(writer) = self.adapter.picture_writer()
        {
            session.set_picture_writer(writer);
        }
        if !session.has_image_cache()
            && let Some(scope) = self.worker.key()
        {
            let scope: Box<str> = scope.into();
            session.set_image_cache(std::sync::Arc::new(move |source, bucket| {
                super::decode::cached(&scope, source, bucket)
            }));
        }
        session.set_floats(floats);
        session.set_typed_environment(&value)?;
        session.set_animation_target(Some(request.surface), request.visible, now)?;
        session.set_canvas_still(self.main().host_environment.still());
        let (sample, ahead, single_target, dropped_activations, activations) = (
            request.sample,
            request.ahead,
            request.single_target,
            request.dropped_activations,
            request.activations,
        );
        let generation = CommitTicket::new(session.generation().get() + 1);
        let caret = request.caret;
        let mut caret_paints = false;
        let surface = request.surface;
        // A tab bar floating over the page takes the page theme's material, under an open dialog
        // and the HUD.
        let surface_color = session.renderer.palette.role(lingxia_theme::Role::Surface);
        let (glass_lock, held_glass) = {
            let main = self.main();
            let host = &main.host_environment;
            (host.glass_lock(), host.held_glass())
        };
        // The first look can wait for the GPU to open: never with the UI thread's lock held.
        let on_cpu = self.adapter.on_cpu();
        let flatten_glass = on_cpu || !crate::scene::composite::fits_frames(width, height, 2);
        let cap = match held_glass {
            _ if on_cpu => crate::scene::glass::GlassTier::Solid,
            Some((tier, _)) => tier,
            None => crate::renderer::glass_gate::look(),
        };
        // Retained transitions can still carry a lens from before a preference change.
        let reduced = crate::scene::glass::reduce_transparency()
            || value.high_contrast == Some(true)
            || session.renderer.palette.high_contrast();
        let solid = crate::scene::glass::GlassTier::Solid;
        let cap = if reduced || session.renderer.palette.solid_glass() {
            solid
        } else {
            cap
        };
        let mut solid_by = (cap == solid).then(|| {
            if on_cpu {
                "cpu"
            } else if reduced {
                "accessibility"
            } else if session.renderer.palette.solid_glass() {
                "theme"
            } else {
                held_glass.map_or("device", |(_, by)| by)
            }
        });
        session.set_shows_glass(cap != solid);
        let static_glass = value.reduced_motion == Some(true) || value.motion_scale == Some(0.0);
        // Only drawn as a lens on Liquid: elsewhere a slide must not cost a frame past its own.
        let cell_lens = {
            let at = tab_bar
                .filter(|_| !static_glass && cap == crate::scene::glass::GlassTier::Liquid)
                .and_then(|bar| Some((bar.rect, bar.lens?)));
            self.main().glass_cell.follow(at, now)
        };
        let mut material = {
            let env = &session.environment;
            let logical = |px: u16| f32::from(px) / scale.max(f32::MIN_POSITIVE);
            let inset = |key: &str| env[key]["bottom"].as_f64().unwrap_or(0.0) as f32;
            let dark = env["appearance"].as_str() == Some("dark");
            let pill_glass =
                crate::scene::chrome_material::bar_glass(dark, reduced, &session.renderer.palette);
            crate::scene::chrome_material::paints_with_glass(
                crate::scene::chrome_material::BarInk {
                    surface: surface_color,
                    text: session.renderer.palette.role(lingxia_theme::Role::Text),
                    hairline: 1.0 / scale.max(f32::MIN_POSITIVE),
                },
                dark,
                [logical(width), logical(height)],
                tab_bar,
                inset("insets"),
                inset("safeArea"),
                pill_glass.map(|glass| (glass, cell_lens)),
            )
        };
        let hud = request.hud.as_ref().map(|hud| {
            let top = session.environment["safeArea"]["top"]
                .as_f64()
                .or_else(|| session.environment["insets"]["top"].as_f64())
                .unwrap_or(0.0) as f32;
            let logical = f32::from(width) / scale.max(f32::MIN_POSITIVE);
            crate::scene::hud::paints(&mut session.renderer, hud, logical, top, scale)
        });
        // Under any host chrome at the top, so the banner never hides behind a navigation bar.
        let (problems, banner) = match request.problems.as_deref() {
            Some(report) => {
                let top = session.environment["insets"]["top"].as_f64().unwrap_or(0.0) as f32;
                let logical = f32::from(width) / scale.max(f32::MIN_POSITIVE);
                let (paints, bounds) = crate::scene::hud::problems(
                    &mut session.renderer,
                    report,
                    logical,
                    top,
                    request.problems_copied,
                );
                let banner = crate::interaction::frame::ProblemsBanner {
                    report: report.to_owned(),
                    bounds,
                };
                (Some(paints), Some(banner))
            }
            None => (None, None),
        };
        // A frame the target declines is a failed candidate: the session keeps its previous
        // commit (layout, viewport, generation) and the next attempt starts from it.
        session.set_offsets_revision(request.revision);
        session.set_pinned_rows(request.pinned_rows.clone());
        session.set_scroll_moves(request.scroll_moves.clone());
        session.set_gliding(request.gliding.clone());
        session.set_scroll_bases(request.bases.clone());
        let (glass_pointer, glass_press, previous) = {
            let main = self.main();
            (
                main.glass_pointer,
                main.glass_press,
                main.solid_by_size.clone(),
            )
        };
        let mut press_glow = glass_press
            .filter(|_| !static_glass)
            .and_then(|press| press.glow(now).map(|glow| (press.at, glow)));
        let mut lights = super::glass::Lights::default();
        let mut has_glass = false;
        let mut adaptive_glass = false;
        let mut adaptive_bar_glass = false;
        let bar_present = !material.is_empty();
        let (mut page_glass, mut bar_glass) = (None, bar_present.then_some(solid));
        // An opaque fill also spares the CPU blending the page through it.
        let opaque = reduced || flatten_glass;
        let mut solid_by_size = Vec::new();
        let prepared = session.prepare_view_sampled(
            width,
            height,
            scale,
            request.rebuild,
            Some(&request.offsets),
            now,
            sample,
            ahead,
            |mut display| {
                caret_paints = display.caret_paint.is_some();
                if !caret {
                    display.hide_caret();
                }
                let band = crate::scene::chrome_material::cap_band(&mut material, cap);
                let mut host = super::glass::apply(&mut material, cap, opaque);
                if cap != solid {
                    crate::scene::chrome_material::page_edges(
                        &mut display,
                        &mut material,
                        tab_bar.filter(|bar| bar.solid).map(|bar| bar.rect),
                    );
                }
                let mut applied = super::glass::apply(&mut display.commands, cap, opaque);
                if applied.turned {
                    super::glass::flatten_turned(&mut display);
                }
                display.push_under_top_layer("lingxia:chrome-material", material);
                if cap != solid {
                    let before = (applied.tier, host.tier);
                    solid_by_size =
                        super::glass::fit(&mut display, &previous, &mut applied, &mut host, band)?;
                    if (applied.tier, host.tier) != before {
                        solid_by = Some("size");
                    }
                }
                if flatten_glass {
                    super::glass::flatten(&mut display);
                }
                page_glass = applied.tier;
                // A rectangular bar blurs the page: no glass, until the cap leaves a plain fill.
                bar_glass = if band && cap != solid && host.tier.is_none() {
                    None
                } else {
                    bar_glass.max(host.tier)
                };
                if let Some(overlay) = self.adapter.overlay() {
                    let redraw =
                        (applied.tier.is_some_and(|tier| tier != solid)).then(|| self.redrawer());
                    crate::renderer::beneath::watch(overlay, redraw);
                }
                // A tier held from outside says nothing of the device's own.
                let own = !reduced && held_glass.is_none();
                adaptive_glass = applied.eligible && own && applied.tier != Some(solid);
                adaptive_bar_glass = (host.eligible || band) && own && host.tier != Some(solid);
                has_glass = (applied.dynamic || host.dynamic) && !static_glass;
                if has_glass {
                    lights = super::glass::Lights::collect(&display.commands)?;
                    display.set_glass_light_pos(
                        lights
                            .local(glass_pointer)
                            .map(|[px, py]| [px * scale, py * scale]),
                    );
                    press_glow = press_glow.filter(|(at, _)| lights.pressed(*at));
                    display.set_glass_press_glow(press_glow.map(|([px, py], glow)| {
                        [px * scale, py * scale, glow.radius * scale, glow.intensity]
                    }));
                }
                if let Some(problems) = problems {
                    display.push_overlay("lingxia:dev-problems", problems);
                }
                if let Some(hud) = hud {
                    display.push_overlay("lingxia:hud", hud);
                }
                let nodes = Arc::clone(&display.nodes);
                loaded_images = display.loaded_image_count();
                image_buckets = display.image_buckets();
                match self.adapter.prepare(display, surface, generation)? {
                    Some(frame) => Ok((frame, nodes)),
                    None => Err(DECLINED.into()),
                }
            },
        );
        {
            let mut main = self.main();
            if prepared.is_ok() {
                main.solid_by_size = solid_by_size;
            }
            main.glass_lights = lights;
            main.has_liquid_glass = has_glass;
            if !has_glass {
                main.glass_pointer = None;
            }
            // A press that began while this frame was drawn waits for the next.
            let drawn = main.glass_press.map(|press| press.started)
                == glass_press.map(|press| press.started);
            if drawn && press_glow.is_none() {
                main.glass_press = None;
            }
        }
        let glass_moves =
            cell_lens > 0.0 || has_glass && press_glow.is_some_and(|(_, glow)| glow.moving);
        let (frame, nodes) = match prepared {
            Ok(prepared) => prepared,
            // Host requests never wait for a drawable: only the paint does.
            Err(error) if error == DECLINED => {
                let drained = self.drained(session)?.map(|(connection, mut update)| {
                    update.changed = update.local_changed;
                    (connection, update)
                });
                return Ok((None, drained));
            }
            Err(error) => return Err(error),
        };
        let update = if self.logic {
            let mut update = super::bridge::update(
                self,
                session,
                crate::session::state::StateUpdate {
                    changed: true,
                    ..Default::default()
                },
            )?;
            update.changed = update.local_changed;
            Some((self.lifecycle.connection(), update))
        } else {
            // A page title or a leave guard that this render changed, among others.
            self.drained(session)?
        };
        let images = session.image_requests();
        // A page near a limit says so once, through the app's log pipeline so `lingxia dev`
        // and `lxdev logs` show it, before a frame fails on it.
        for warning in session.take_budget_warnings() {
            log::warn!(target: "lingxia_view", "{warning}");
        }
        // The node still shows, ringed in red, without the field.
        for refused in session.take_refusals() {
            log::error!(target: "lingxia_view", "{refused}; the field was left off its node");
        }
        // Serialised only when read: most frames never are.
        let mut counters = serde_json::Map::new();
        counters.insert(
            "imageCacheBytes".into(),
            super::decode::retained_bytes().into(),
        );
        counters.insert(
            "imageBitmapBytes".into(),
            session.image_bitmap_bytes().into(),
        );
        if page_glass.or(bar_glass).is_some() || glass_lock.is_some() {
            counters.insert(
                "glass".into(),
                serde_json::json!({
                    "page": page_glass.map(crate::scene::glass::GlassTier::name),
                    "bar": bar_glass.map(crate::scene::glass::GlassTier::name),
                    "solidBy": solid_by,
                }),
            );
        }
        if single_target {
            counters.insert("presenterSingleTarget".into(), true.into());
        }
        #[cfg(feature = "audio")]
        if let Some(audio) = session.audio_stats() {
            counters.insert("audio".into(), audio);
        }
        counters.insert("droppedActivations".into(), dropped_activations.into());
        counters.insert("activations".into(), activations.into());
        if let Some(serde_json::Value::Object(extra)) = self.adapter.metrics(&frame) {
            counters.extend(extra);
        }
        let generation = session.generation();
        let feedback =
            crate::interaction::chrome::FeedbackStyle::for_palette(&session.renderer.palette);
        let snapshot = Arc::new(FrameSnapshot {
            metrics: session.frame_metrics().clone(),
            data_revision: session.state.revision(),
            input_serial: session.input_serial(),
            generation,
            width,
            height,
            scale,
            loaded_images,
            frame: Arc::new(
                PresentedFrame::new(generation, scale, nodes)
                    .with_layout((page.get(), session.layout_revision()))
                    .with_problems(banner),
            ),
            images,
            image_buckets,
            feedback,
            caret_paints,
            counters,
            #[cfg(feature = "gpu")]
            gpu_scope: session.renderer.videos.scope(),
            overrun: session.take_overrun(),
            canvas_overruns: session.take_canvas_overruns(),
            adaptive_glass,
            adaptive_bar_glass,
            canvas_stepped: session.take_canvas_stepped(),
            picture_poll: session.canvas_picture_poll(),
            followup: if self.logic {
                glass_moves.then_some(false)
            } else if session.has_local_updates() {
                Some(true)
            } else {
                (session.canvas_due() || glass_moves).then_some(false)
            },
            json: Default::default(),
        });
        Ok((Some((frame, snapshot)), update))
    }

    /// A frame that will not present: the next one must rebuild.
    fn unprepared(
        self: &Arc<Self>,
        error: Option<String>,
        surface: SurfaceTicket,
        page: PageTicket,
    ) {
        // A panic over one sample of an animation is a dropped frame too; in a row it is a failure.
        let panicked = error
            .as_deref()
            .is_some_and(|error| error.starts_with(crate::session::PANIC))
            && self.lifecycle.is_current_page(page)
            && self.lifecycle.is_current_surface(surface);
        if panicked {
            let run = {
                let mut main = self.main();
                main.dirty = true;
                if main.disposed || main.snapshot.is_none() {
                    0
                } else {
                    main.panics += 1;
                    main.panics
                }
            };
            if (1..STALL_AFTER).contains(&run) {
                self.adapter.warn(&format!(
                    "{}; the frame is dropped",
                    error.unwrap_or_default()
                ));
                return self.schedule();
            }
        }
        let (pending, effects) = {
            let mut main = self.main();
            main.dirty = true;
            if error.is_some() {
                // The page recovers from this failure with the next frame that renders.
                main.failure_left = None;
            }
            let effects =
                if error.is_some() && !main.disposed && self.lifecycle.is_current_page(page) {
                    main.interaction.cancel_all()
                } else {
                    Vec::new()
                };
            (main.pending && !main.disposed, effects)
        };
        self.deliver(effects);
        if let Some(error) = error
            && self.lifecycle.is_current_page(page)
            && self.lifecycle.is_current_surface(surface)
        {
            // The third panic in a row stalls: the count already says it repeats.
            self.fail_with(error, panicked && self.main().panics >= STALL_AFTER);
        }
        if pending {
            self.schedule();
        }
    }

    /// Ask for the next display frame. A covered window has no display link, so its frames
    /// tick at the refresh interval: pacing and frame statistics keep their meaning.
    pub(super) fn request_frame(self: &Arc<Self>) {
        if !self.paced_hidden() {
            return self.adapter.request_vsync();
        }
        // Read before `main` is locked: the adapter is never called under it.
        let now = self.adapter.now();
        let (tick, interval, delay) = {
            let mut main = self.main();
            if std::mem::replace(&mut main.covered_tick, true) {
                return;
            }
            let tick = main.expected_vsync(now, 0);
            (tick, main.vsync_interval, tick.saturating_sub(now))
        };
        self.after(delay, move |host| {
            {
                // The frame stands for the refresh after its tick, as a display
                // link's does; a late timer must not stretch the next tick.
                let mut main = host.main();
                main.covered_tick = false;
                main.display = Some((tick + interval, interval));
            }
            host.vsync();
        });
    }

    pub(super) fn vsync(self: &Arc<Self>) {
        self.flush_webviews();
        // A window nothing of which shows still completes its frames, so the page's lifecycle,
        // hit-testing and readback advance, but nothing reaches a drawable that may not return.
        let hidden = self.presents_held();
        let paced = self.paced_hidden();
        let vsync = Instant::now();
        let at = self.motion_now();
        let Some(prepared) = ({
            let mut main = self.main();
            // One deferred frame at a time: the next waits until the adapter shows this one,
            // or its acknowledgement would no longer match.
            if main.deferred.is_some() {
                return;
            }
            if !paced
                && let Some(last) = main.last_vsync
                && let Some(delta) = at.checked_sub(last)
                && delta > Duration::from_millis(4)
                && delta < Duration::from_millis(50)
            {
                main.vsync_interval = (main.vsync_interval * 7 + delta) / 8;
            }
            let platform = main.display.take();
            // A covered window's ticks keep to their grid however late the timer runs.
            main.last_vsync = Some(match platform {
                Some((shows, interval)) if paced => shows.saturating_sub(interval),
                _ => at,
            });
            if let Some((_, interval)) = platform.filter(|(_, i)| !i.is_zero()) {
                main.vsync_interval = interval;
                if !paced {
                    main.reported_refresh = Some(interval);
                }
            }
            let interval = main.vsync_interval;
            let target = platform.map_or(at + interval, |(target, _)| target);
            let prepared = main.prepared.take().map(|mut prepared| {
                prepared.pacing.target = target;
                prepared.pacing.interval = interval;
                prepared.pacing.vsync = at;
                prepared
            });
            if prepared.is_some() {
                main.prepared = main.next_prepared.take();
            }
            prepared
        }) else {
            return;
        };
        if self.main().prepared.is_some() {
            self.request_frame();
        }
        // A frame presents only at the size it was laid out for, and only while what its View
        // read is unchanged.
        let current = !self.main().disposed
            && self.lifecycle.is_current_surface(prepared.surface)
            && self.main().environment.as_ref().is_none_or(|now| {
                HostEnvironment::same_as_read(
                    &prepared.environment,
                    now,
                    prepared.reads_host_context,
                    prepared.reads_capsule,
                )
            });
        if !current {
            // Built for a target that has since changed: the page still owes a frame.
            let mut main = self.main();
            main.release_input(prepared.input());
            main.drop_prepared();
            main.drop_ahead();
            // Built for another appearance or viewport only: the next frame repaints or relays
            // out natively without running the View.
            let without_view = self.lifecycle.is_current_surface(prepared.surface)
                && main.environment.as_ref().is_some_and(|now| {
                    main.host_environment
                        .without_view(&prepared.environment, now)
                });
            main.dirty |= !without_view;
            main.pending = true;
        }
        let mut retry = false;
        let mut refused = false;
        if current {
            let Prepared {
                frame,
                environment,
                snapshot,
                surface,
                page,
                revision,
                offsets,
                mut timing,
                prepared_at,
                pacing,
                flight,
                ..
            } = prepared;
            timing.wait_us = micros(vsync.saturating_duration_since(prepared_at));
            timing.main_work_us = micros(vsync.elapsed());
            let deferred = !hidden && self.adapter.deferred(&frame);
            let newer = {
                let main = self.main();
                main.prepared.is_some() || main.in_flight.is_some_and(|f| f.ahead)
            };
            timing.held = hidden;
            let shown = if hidden {
                self.adapter.hold(frame);
                // It hid without what this frame drew with.
                self.adapter.release_transient();
                Ok(true)
            } else {
                self.adapter.present(frame)
            };
            let mut pacing = pacing;
            pacing.done = self.adapter.now();
            match shown {
                Ok(true) if deferred => {
                    // Nothing else prepares until this frame is on screen.
                    self.main().deferred = Some(Deferred {
                        environment,
                        snapshot,
                        surface,
                        page,
                        revision,
                        offsets,
                        timing,
                        vsync,
                        pacing,
                        flight,
                    });
                }
                Ok(true) => {
                    // The gate in `frame_is_current` trusts only a frame the target accepted.
                    let mut main = self.main();
                    main.stale_declines = 0;
                    main.presented_environment = Some(environment);
                    main.catch_up = false;
                    drop(main);
                    self.presented(
                        snapshot, surface, page, revision, offsets, timing, vsync, pacing, flight,
                    )
                }
                Ok(false) => {
                    refused = true;
                    retry = self.refused_present();
                    self.main().release_input(pacing.input);
                    if newer {
                        self.stale_decline();
                    }
                }
                Err(error) => self.fail(error),
            }
        }
        if refused {
            // Frames built on the refused one cannot present either.
            let mut main = self.main();
            main.drop_prepared();
            main.drop_ahead();
            main.dirty = true;
        }
        if retry {
            // The target refused a frame; try again on a later display frame.
            self.after(Duration::from_millis(16), move |host| host.schedule());
        }
        let wanted = {
            let mut main = self.main();
            let declined = std::mem::take(&mut main.declined);
            !main.disposed
                && !main.gave_up()
                && (main.pending || declined || (main.animating && !refused))
        };
        if wanted {
            self.schedule();
        }
    }

    /// Count a frame the target refused to show; false once the next try waits.
    fn refused_present(self: &Arc<Self>) -> bool {
        let refused = {
            let mut main = self.main();
            main.refused_presents += 1;
            main.refused_presents
        };
        if refused <= REFUSED_PRESENTS {
            return true;
        }
        if refused == REFUSED_PRESENTS + 1 {
            log::warn!(
                target: "lingxia_view",
                "the surface refused {refused} frames in a row; one is tried every {REFUSED_PAUSE:?} now"
            );
        }
        self.try_refused_later();
        false
    }

    /// Some refusals end without a word from the platform (a late drawable, no free buffer), so
    /// a page on screen keeps trying. One taken off it stops: showing it again asks for a frame.
    fn try_refused_later(self: &Arc<Self>) {
        if std::mem::replace(&mut self.main().refused_waits, true) {
            return;
        }
        self.after(REFUSED_PAUSE, |host| {
            let hidden = host.window_hidden();
            let waiting = {
                let mut main = host.main();
                main.refused_waits = false;
                main.gave_up()
                    && !main.disposed
                    && !hidden
                    && (main.visible || main.reveal.waiting())
            };
            if !waiting {
                return;
            }
            if host.adapter.on_screen() {
                host.schedule();
            }
            // Also after a try: its frame may be dropped for a newer environment, refused by nobody.
            host.try_refused_later();
        });
    }

    /// A presenter that keeps only the newest prepared frame refuses every frame with one
    /// prepared behind it. Fall back to one frame at a time and say why, once.
    fn stale_decline(self: &Arc<Self>) {
        let warn = {
            let mut main = self.main();
            main.stale_declines += 1;
            let warn = main.stale_declines >= 3 && !main.single_target;
            if warn {
                main.single_target = true;
            }
            warn
        };
        if warn {
            self.adapter.warn(
                "VIEW_FRAME: presenterSingleTarget: the presenter refused 3 frames in a row that had a newer frame prepared behind them; Presenter::prepare must keep each prepared frame presentable until it is presented or dropped (one target per frame in flight, presented by its own revision). Frames are no longer prepared ahead on this page.",
            );
        }
    }

    pub(super) fn deferred_presented(
        self: &Arc<Self>,
        generation: CommitTicket,
        shown: bool,
        stats: super::DrawStats,
        done: Duration,
    ) {
        let Some(deferred) = ({
            let mut main = self.main();
            let matches = main
                .deferred
                .as_ref()
                .is_some_and(|d| d.snapshot.generation == generation);
            matches.then(|| main.deferred.take()).flatten()
        }) else {
            return;
        };
        // A frame drawn while hidden brought back the memory that hiding released.
        let hidden = {
            let main = self.main();
            !main.visible && !main.reveal.waiting()
        };
        if hidden {
            self.adapter.release_transient();
        }
        let current = !self.main().disposed && self.lifecycle.is_current_surface(deferred.surface);
        if shown && current {
            let Deferred {
                environment,
                snapshot,
                surface,
                page,
                revision,
                offsets,
                mut timing,
                vsync,
                mut pacing,
                flight,
            } = deferred;
            timing.gpu_us = stats.gpu_us;
            pacing.done = done;
            {
                let mut main = self.main();
                main.presented_environment = Some(environment);
                main.catch_up = false;
                if stats.presenter.is_some() {
                    main.drawn = stats.presenter;
                }
            }
            self.presented(
                snapshot, surface, page, revision, offsets, timing, vsync, pacing, flight,
            );
        } else {
            let retry = shown || self.refused_present();
            // Frames built on the dropped one cannot present either.
            let mut main = self.main();
            main.release_input(deferred.pacing.input);
            main.drop_prepared();
            main.drop_ahead();
            main.dirty = true;
            main.pending |= retry;
        }
        if self.main().prepared.is_some() {
            self.request_frame();
        }
        let pending = {
            let main = self.main();
            main.pending && !main.disposed && !main.gave_up()
        };
        if pending {
            self.schedule();
        }
    }

    #[allow(clippy::too_many_arguments)]
    /// The first frame in a newly asked appearance reached the screen.
    fn log_appearance_presented(self: &Arc<Self>, now: Duration) {
        if self.main().appearance_asked.is_none() {
            return;
        }
        let measured = self.adapter.environment();
        let mut main = self.main();
        let (Some(asked), Some(shown), Some(mut wanted)) = (
            main.appearance_asked,
            main.presented_environment.as_ref(),
            measured,
        ) else {
            return;
        };
        main.host_environment.complete(&mut wanted);
        if !super::environment::same_appearance(&shown.value, &wanted.value) {
            return;
        }
        log::debug!(
            target: "lingxia_view",
            "appearance {}: presented after {} ms",
            super::environment::appearance_label(&shown.value),
            now.saturating_sub(asked).as_millis()
        );
        main.appearance_asked = None;
    }

    fn presented(
        self: &Arc<Self>,
        snapshot: Arc<FrameSnapshot>,
        surface: SurfaceTicket,
        page: PageTicket,
        revision: u64,
        offsets: HashMap<String, f32>,
        mut timing: FrameTiming,
        vsync: Instant,
        pacing: Pacing,
        flight: u64,
    ) {
        let entered = Instant::now();
        let rebuild = timing.rebuild;
        let mut revealed = Vec::new();
        let (presented, recovered, drawn_before, rehover, recursor) = {
            let mut main = self.main();
            // A scroll or new content under a resting pointer changes what it hovers.
            // Content moving under a resting mouse or pen may change its cursor.
            let recursor = main.cursor_point.is_some() && {
                let at = (snapshot.frame.commit, offsets.clone());
                main.cursor_frame.as_ref() != Some(&at) && {
                    main.cursor_frame = Some(at);
                    true
                }
            };
            let rehover = main.hover_point.filter(|_| {
                // The frame accepting a drop can still carry the old order's offsets.
                // Re-hit the resting pointer on the first frame clear of them.
                if main.interaction.reordering()
                    || offsets.keys().any(|key| key.starts_with("reorder:"))
                {
                    main.hover_frame = None;
                    return false;
                }
                let at = (snapshot.frame.commit, offsets.clone());
                main.hover_frame.as_ref() != Some(&at) && {
                    main.hover_frame = Some(at);
                    true
                }
            });
            // A first frame is the bootstrap's to time, not a gap.
            let drawn_before = main.snapshot.is_some();
            main.snapshot = Some(snapshot.clone());
            main.presented_flight = flight;
            main.wake_missed = false;
            main.declined_retries = 0;
            main.refused_presents = 0;
            // Repainting an old frame (caret, scroll) is not recovery, nor is a frame started
            // before the failure.
            let failed = main.failure.is_some();
            let left = rebuild
                && main
                    .failure_left
                    .take_if(|first| flight >= *first)
                    .is_some();
            let recovered =
                rebuild && !left && flight > main.failure_flight && main.failure.take().is_some();
            if recovered {
                main.failure_repeats = 0;
            }
            if failed {
                log::info!(
                    target: "lingxia_view",
                    "recovery {}: a frame presented (rebuild {rebuild}, flight {flight}, data revision {}, failure after flight {})",
                    if recovered { "cleared" } else { "kept" },
                    snapshot.data_revision,
                    main.failure_flight
                );
            }
            main.panics = 0;
            main.interaction.set_presented_flight(flight);
            let presented =
                main.interaction
                    .presented(snapshot.frame.clone(), revision, &offsets, page);
            let (due, later) = std::mem::take(&mut main.reveals)
                .into_iter()
                .partition(|(wanted, _, _)| *wanted <= flight);
            main.reveals = later;
            for (_, id, block_start) in due {
                revealed.extend(main.interaction.reveal_element_aligned(&id, block_start));
            }
            if snapshot.canvas_stepped
                && let Some((_, left, _)) = &mut main.frame_steps
            {
                *left = left.saturating_sub(1);
            }
            (presented, recovered, drawn_before, rehover, recursor)
        };
        // Acknowledged before anything schedules: the next frame must know this one showed.
        self.acknowledge_animation(surface, snapshot.generation, flight);
        if snapshot.canvas_stepped {
            self.step_frames();
        }
        if let Some(dirty) = snapshot.followup {
            self.main().dirty |= dirty;
            self.schedule();
        }
        if let Some(delay) = snapshot.picture_poll
            && !std::mem::replace(&mut self.main().picture_poll, true)
        {
            self.after(delay, move |host| {
                let disposed = {
                    let mut main = host.main();
                    main.picture_poll = false;
                    main.disposed
                };
                if !disposed {
                    host.schedule();
                }
            });
        }
        self.deliver(revealed);
        if let Some(point) = rehover {
            self.hover_at(Some(point), false);
        }
        if recursor {
            self.sync_cursor();
        }
        if recovered {
            self.adapter.recovery(None);
        }
        // A running animation's next frame queues right behind the acknowledgement on the
        // worker instead of waiting for its wakeup to come back through the main thread.
        let now = self.adapter.now();
        self.log_appearance_presented(now);
        let queue = {
            let mut main = self.main();
            let queue = main.animating && now > main.animation_queued_at;
            if queue {
                main.animation_queued_at = now;
            }
            queue
        };
        if queue {
            self.schedule();
        }
        // A frame built before a focus, blur or edit the platform already has the reply to would
        // undo it (a keyboard dropped as it rose, typed text reverted): one built after follows.
        let mut connected = false;
        if snapshot.input_serial >= self.main().replied_input {
            let fillable = crate::interaction::ime::autofillable(&snapshot.frame.nodes);
            let filling = std::mem::replace(&mut self.main().autofillable, fillable);
            if filling && !fillable {
                self.adapter.autofill_ended();
            }
            // Switching editors can flush the old connection's last open batch.
            self.adapter.reconcile(&snapshot);
            self.main().reconciled = snapshot.generation.get();
            connected = true;
        } else {
            self.main().dirty = true;
            self.schedule();
        }
        self.deliver(presented.effects);
        if connected {
            self.settle_input();
        }
        self.glide_later();
        if let Some(reach) = presented.reach {
            self.reach(page, reach);
        }
        self.update_images(&snapshot.images, &snapshot.image_buckets);
        if !snapshot.images.is_empty() {
            self.flush_image_events();
        }
        timing.main_us = micros(vsync.elapsed());
        timing.main_work_us += micros(entered.elapsed());
        let now = self.adapter.now();
        let gap = {
            let main = self.main();
            let cpu_backend = snapshot
                .counters
                .get("backend")
                .and_then(serde_json::Value::as_str)
                == Some("vello-cpu");
            let threshold = if cpu_backend || crate::renderer::is_software_gpu() {
                SOFTWARE_FRAME_GAP
            } else if crate::renderer::is_virtual_gpu() {
                VIRTUAL_FRAME_GAP
            } else {
                FRAME_GAP
            };
            (drawn_before && main.visible && main.reveal.counts_frames())
                .then(|| {
                    frame_gap_past(
                        pacing.demand,
                        main.shown_at,
                        main.window_changed_at,
                        now,
                        threshold,
                    )
                })
                .flatten()
                .map(|owed| (pacing.demand.max(main.shown_at), owed))
        };
        if let Some((owed_from, owed)) = gap {
            log::info!(
                target: "lingxia_view",
                "{}",
                gap_account(owed_from, owed, pacing.requested, &timing)
            );
            self.adapter.frame_gap(owed);
        }
        {
            let mut main = self.main();
            main.telemetry.presented(now, &snapshot, &timing);
            // A covered window's frames count: they complete on the refresh tick, unpresented.
            if main.visible && main.reveal.counts_frames() {
                if !timing.held {
                    let backlog = main.drawn.as_ref().map_or(Duration::ZERO, |drawn| {
                        super::glass::gpu_backlog(drawn, pacing.interval)
                    });
                    let work = super::glass::frame_work(&timing).max(backlog);
                    if snapshot.adaptive_glass
                        && let Some(smooth) = main.glass_watch.record(now, pacing.interval, work)
                    {
                        crate::renderer::glass_gate::scrolled(smooth);
                    }
                    if snapshot.adaptive_bar_glass
                        && let Some(smooth) = self.worker.bar_glass().record(
                            self.worker.bar_now(),
                            pacing.interval,
                            work,
                        )
                    {
                        crate::renderer::glass_gate::scrolled(smooth);
                    }
                }
                let record = main.telemetry.stats.record(
                    super::frame_stats::Presented {
                        demand: pacing.demand,
                        target: pacing.target,
                        done: pacing.done,
                        interval: pacing.interval,
                        cpu_us: timing.worker_us,
                        queue_us: timing.queue_us,
                        gpu_us: None,
                        input: pacing.input,
                    },
                    pacing.point,
                );
                if let Some(input) = pacing.input {
                    input_probes(&pacing, &timing, input, record.present);
                }
            }
        }
        if self.main().visible {
            self.worker.release();
        }
        let rested = {
            let mut main = self.main();
            let rested = main.spare_due && !(main.pending || main.animating || main.dirty);
            main.spare_due &= !rested;
            rested
        };
        if rested {
            self.worker.run_background(|app| app.prewarm());
        }
        self.adapter.presented(&snapshot, &timing);
        if !timing.held {
            self.uncover_by_frame(snapshot.width, snapshot.height);
        }
        self.sync_webviews_on_present(&snapshot);
        self.videos_on_present();
        // A skeleton (`aria-busy` on the root) is not what a first visit opens on.
        let busy = snapshot
            .frame
            .nodes
            .first()
            .is_some_and(|root| root.states[3] == Some(true));
        self.revealed_by_frame(busy);
        self.update_text_menu();
        self.edits_presented();
    }

    /// Start the timeline's newly presented effects and wake for its next deadline.
    fn acknowledge_animation(
        self: &Arc<Self>,
        surface: SurfaceTicket,
        generation: CommitTicket,
        flight: u64,
    ) {
        let at = self.motion_now();
        self.work(
            Guard::Page(self.lifecycle.page()),
            move |_, session| {
                if !session.animation_presented(surface, generation, at)? {
                    return Ok((None, false));
                }
                let wakeup = match session.view_animation_wakeup(at)? {
                    crate::animation::Wakeup::None => None,
                    crate::animation::Wakeup::NextFrame => Some(Duration::ZERO),
                    crate::animation::Wakeup::After(delay) => Some(delay),
                };
                let moving = wakeup == Some(Duration::ZERO) && session.view_animation_moving(at)?;
                Ok((wakeup, moving))
            },
            move |inner, result| {
                let (result, moving) = match result {
                    Some(Ok((wakeup, moving))) => (Some(Ok(wakeup)), moving),
                    Some(Err(error)) => (Some(Err(error)), false),
                    None => (None, false),
                };
                let animating = matches!(result, Some(Ok(Some(Duration::ZERO))));
                let settled = {
                    let mut main = inner.main();
                    main.animating = animating;
                    main.moving = moving;
                    main.acked_flight = main.acked_flight.max(flight);
                    if moving {
                        Vec::new()
                    } else {
                        main.interaction.settled()
                    }
                };
                inner.deliver(settled);
                let delay = match result {
                    Some(Ok(Some(delay))) => delay,
                    Some(Err(error)) => {
                        inner.adapter.warn(&format!("VIEW_ANIMATION: {error}"));
                        return;
                    }
                    _ => return,
                };
                let timer = {
                    let mut main = inner.main();
                    if main.disposed
                        || !inner.lifecycle.is_current_surface(surface)
                        || main.snapshot.as_ref().map(|s| s.generation) != Some(generation)
                    {
                        return;
                    }
                    if main.busy() || main.pending {
                        main.wake_missed = true;
                        return;
                    }
                    main.animation_timer += 1;
                    main.animation_timer
                };
                if inner.motion_frozen() {
                    return;
                }
                let spent = inner.adapter.now().saturating_sub(at);
                inner.after(delay.saturating_sub(spent), move |host| {
                    let current = {
                        let mut main = host.main();
                        let current = main.animation_timer == timer;
                        if current {
                            main.telemetry.woke();
                        }
                        current
                    };
                    if current {
                        host.schedule();
                    }
                });
            },
        );
    }

    /// Queue the next step of a test's `advanceFrames`, or answer it once none is left.
    pub(super) fn step_frames(self: &Arc<Self>) {
        let step = {
            let mut main = self.main();
            match main.frame_steps {
                Some((call, 0, _)) => {
                    main.frame_steps = None;
                    if let Some(slot) = main.automation_calls.get_mut(&call) {
                        *slot = Some(Ok(serde_json::Value::Null));
                    }
                    None
                }
                Some((_, _, delta)) => Some(delta),
                None => None,
            }
        };
        let Some(delta) = step else {
            return;
        };
        self.work(
            Guard::Page(self.lifecycle.page()),
            move |_, session| {
                session.step_canvas_frames(delta);
                Ok(())
            },
            |inner, _| inner.schedule(),
        );
    }

    /// Pause the timeline while nothing can present.
    /// A hidden page presents no frame, so its waiting `toImage` calls reject now.
    pub(super) fn hide_pictures(self: &Arc<Self>) {
        self.work(
            Guard::Page(self.lifecycle.page()),
            |_, session| session.canvas_hidden(),
            |inner, result| match result {
                // What the rejection set shows when the page does.
                Some(Ok(true)) => inner.main().dirty = true,
                Some(Err(error)) => inner.adapter.warn(&format!("VIEW_CANVAS: {error}")),
                _ => {}
            },
        );
    }

    pub(super) fn park_animations(self: &Arc<Self>) {
        {
            let mut main = self.main();
            main.animation_timer += 1;
            main.animating = false;
            main.moving = false;
            main.drop_ahead();
        }
        let at = self.motion_now();
        self.work(
            Guard::Page(self.lifecycle.page()),
            move |_, session| session.set_animation_surface(None, at),
            |inner, result| {
                if let Some(Err(error)) = result {
                    inner.adapter.warn(&format!("VIEW_ANIMATION: {error}"));
                }
            },
        );
    }
}

#[cfg(test)]
mod frame_gap_tests {
    use super::{FrameTiming, frame_gap, gap_account};
    use std::time::Duration;

    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    #[test]
    fn a_frame_owed_past_the_gap_while_shown_is_one() {
        assert_eq!(
            frame_gap(ms(1_000), ms(0), None, ms(2_500)),
            Some(ms(1_500))
        );
        assert_eq!(frame_gap(ms(1_000), ms(0), None, ms(2_000)), None);
    }

    #[test]
    fn time_no_stage_took_was_the_main_threads() {
        let timing = FrameTiming {
            queue_us: 20_000,
            worker_us: 80_000,
            wait_us: 10_000,
            main_us: 40_000,
            ..Default::default()
        };
        let account = gap_account(ms(100), ms(1_400), ms(150), &timing);
        assert!(account.contains("behind the frame before 50,"), "{account}");
        assert!(account.contains("to the main thread 1200,"), "{account}");
    }

    #[test]
    fn time_hidden_is_no_stage_of_a_gap() {
        // Asked for at 1 s while hidden, shown at 5 s, on screen at 6.2 s.
        let account =
            |requested| gap_account(ms(5_000), ms(1_200), requested, &FrameTiming::default());
        let begun_shown = account(ms(5_000));
        assert!(
            begun_shown.contains("behind the frame before 0,"),
            "{begun_shown}"
        );
        assert!(
            begun_shown.contains("to the main thread 1200,"),
            "{begun_shown}"
        );
        let begun_hidden = account(ms(1_000));
        assert!(begun_hidden.contains("stages unknown"), "{begun_hidden}");
    }

    #[test]
    fn time_hidden_is_not_owed() {
        // Asked for while hidden, shown at 5 s, presented 200 ms later.
        assert_eq!(frame_gap(ms(1_000), ms(5_000), None, ms(5_200)), None);
        assert_eq!(
            frame_gap(ms(1_000), ms(5_000), None, ms(6_200)),
            Some(ms(1_200))
        );
    }

    #[test]
    fn a_window_change_while_owed_is_not_a_gap() {
        // Covered 100 ms after the ask: the present waited out an occluded drawable.
        assert_eq!(
            frame_gap(ms(1_000), ms(0), Some(ms(1_100)), ms(2_015)),
            None
        );
        // Uncovered while owed, or at the very ask.
        assert_eq!(
            frame_gap(ms(1_000), ms(0), Some(ms(1_000)), ms(2_500)),
            None
        );
        // A change before the ask leaves the gap the page's own.
        assert_eq!(
            frame_gap(ms(1_000), ms(0), Some(ms(900)), ms(2_500)),
            Some(ms(1_500))
        );
        // ...as does one before the page was shown.
        assert_eq!(
            frame_gap(ms(1_000), ms(3_000), Some(ms(2_000)), ms(4_200)),
            Some(ms(1_200))
        );
    }
}
