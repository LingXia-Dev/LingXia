//! GPU time of sampled redraws, from timestamp queries around each pass they submit. Only
//! the GPU's busy spans count: the gaps while the CPU encodes the next pass do not.
use std::cell::RefCell;
use std::sync::Mutex;

/// Timestamp pairs one sampled redraw may take.
const PAIRS: u32 = 16;

/// A span longer than this is a misread, not a redraw.
const ABSURD_NS: f64 = 1e9;

struct Sample {
    set: wgpu::QuerySet,
    used: u32,
    /// Bit `n`: pair `n` had its end written. Only these are read back.
    closed: u32,
    /// Without encoder timestamps (Apple GPUs) each stamp is a pass on this 1×1 target:
    /// Metal drops an empty pass, and its timestamps with it.
    probe: Option<wgpu::TextureView>,
    /// The queue's `timestampValidBits`: bits above them are not the counter's.
    valid_bits: u32,
}

// Pages draw on several threads at once; only the redraw that started a sample may stamp
// into it, or another page's spans straddle its readback.
thread_local! {
    static ACTIVE: RefCell<Option<Sample>> = const { RefCell::new(None) };
}
/// Sampled redraws: count, total and max µs, and samples whose readback was rejected.
static GPU_US: Mutex<[u64; 4]> = Mutex::new([0; 4]);

/// Starts measuring a redraw on this thread; false when the device has no timestamps.
pub(crate) fn start(device: &wgpu::Device) -> bool {
    if !device.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
        return false;
    }
    let valid_bits = valid_bits(device);
    if valid_bits == 0 {
        return false;
    }
    let set = device.create_query_set(&wgpu::QuerySetDescriptor {
        label: Some("LingXia redraw timing"),
        ty: wgpu::QueryType::Timestamp,
        count: PAIRS * 2,
    });
    // Vulkan writes a pass's beginning timestamp inside the pass; a tiler may skip an empty
    // pass with it, leaving the slot unwritten while the end, written after the pass, lands.
    let probe = (!device
        .features()
        .contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS))
    .then(|| {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::R8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
            .create_view(&Default::default())
    });
    ACTIVE.with_borrow_mut(|active| {
        *active = Some(Sample {
            set,
            used: 0,
            closed: 0,
            probe,
            valid_bits,
        })
    });
    true
}

/// The queue family's `timestampValidBits` on Vulkan; 64 elsewhere.
#[cfg(any(target_os = "android", target_env = "ohos"))]
fn valid_bits(device: &wgpu::Device) -> u32 {
    // SAFETY: only reads the physical device's queue family properties.
    unsafe {
        let Some(hal) = device.as_hal::<wgpu::hal::api::Vulkan>() else {
            return 64;
        };
        hal.shared_instance()
            .raw_instance()
            .get_physical_device_queue_family_properties(hal.raw_physical_device())
            .get(hal.queue_family_index() as usize)
            .map_or(64, |family| family.timestamp_valid_bits)
    }
}

#[cfg(not(any(target_os = "android", target_env = "ohos")))]
fn valid_bits(_: &wgpu::Device) -> u32 {
    64
}

/// Drops a measurement [`finish`] did not end, so its query set never reaches a later
/// redraw, which may be on another device.
pub(crate) struct Abandon;

impl Drop for Abandon {
    fn drop(&mut self) {
        ACTIVE.with_borrow_mut(Option::take);
    }
}

/// Opens a timed span in `encoder` while this thread measures a redraw; pass it to [`end`].
pub(crate) fn begin(encoder: &mut wgpu::CommandEncoder) -> Option<u32> {
    ACTIVE.with_borrow_mut(|active| {
        let sample = active.as_mut().filter(|sample| sample.used < PAIRS)?;
        let pair = sample.used;
        sample.used += 1;
        stamp(encoder, sample, Some(pair * 2), None);
        Some(pair)
    })
}

/// Closes `span` in the encoder [`begin`] opened it in; that encoder must be submitted
/// before the redraw's [`finish`].
pub(crate) fn end(encoder: &mut wgpu::CommandEncoder, span: Option<u32>) {
    let Some(pair) = span else {
        return;
    };
    ACTIVE.with_borrow_mut(|active| {
        let Some(sample) = active.as_mut().filter(|sample| pair < sample.used) else {
            return;
        };
        stamp(encoder, sample, None, Some(pair * 2 + 1));
        sample.closed |= 1 << pair;
    });
}

fn stamp(
    encoder: &mut wgpu::CommandEncoder,
    sample: &Sample,
    beginning: Option<u32>,
    end: Option<u32>,
) {
    let Some(probe) = &sample.probe else {
        for index in beginning.into_iter().chain(end) {
            encoder.write_timestamp(&sample.set, index);
        }
        return;
    };
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: None,
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: probe,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                store: wgpu::StoreOp::Discard,
            },
            depth_slice: None,
        })],
        depth_stencil_attachment: None,
        timestamp_writes: Some(wgpu::RenderPassTimestampWrites {
            query_set: &sample.set,
            beginning_of_pass_write_index: beginning,
            end_of_pass_write_index: end,
        }),
        occlusion_query_set: None,
        multiview_mask: None,
    });
}

/// How long a readback waits for the GPU before the sample is dropped.
const READBACK_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

/// Ends the measured redraw: its spans are read back off the render thread.
pub(crate) fn finish(device: &wgpu::Device, queue: &wgpu::Queue) {
    let Some(sample) = ACTIVE.with_borrow_mut(Option::take) else {
        return;
    };
    if sample.closed == 0 {
        return;
    }
    // One readback at a time: a sample finished while one waits is not taken.
    static READING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if READING.swap(true, std::sync::atomic::Ordering::AcqRel) {
        return;
    }
    // Queue order does not hold a resolve until an earlier buffer's work is done (Metal starts
    // it while the present's fragment work still runs, and reads its end stamp as 0), so the
    // resolve is submitted only once every pass of the redraw has completed.
    let submitted = queue.submit([]);
    let (device, queue) = (device.clone(), queue.clone());
    let spawned = std::thread::Builder::new()
        .name("lingxia-gpu-timing".into())
        .spawn(move || {
            let done = device.poll(wgpu::PollType::Wait {
                submission_index: submitted,
                timeout: Some(READBACK_WAIT),
            });
            if done.is_ok() {
                read_back(&device, &queue, sample);
            }
            READING.store(false, std::sync::atomic::Ordering::Release);
        });
    if spawned.is_err() {
        READING.store(false, std::sync::atomic::Ordering::Release);
    }
}

fn read_back(device: &wgpu::Device, queue: &wgpu::Queue, sample: Sample) {
    let bytes = u64::from(sample.used) * 2 * 8;
    let resolve = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: bytes,
        usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let read = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: bytes,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.resolve_query_set(&sample.set, 0..sample.used * 2, &resolve, 0);
    encoder.copy_buffer_to_buffer(&resolve, 0, &read, 0, bytes);
    let resolved = queue.submit([encoder.finish()]);
    let (mapped_tx, mapped) = std::sync::mpsc::channel();
    read.slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            let _ = mapped_tx.send(result.is_ok());
        });
    let done = device.poll(wgpu::PollType::Wait {
        submission_index: resolved,
        timeout: Some(READBACK_WAIT),
    });
    if done.is_err() || mapped.try_recv() != Ok(true) {
        return;
    }
    let Ok(range) = read.slice(..).get_mapped_range() else {
        return;
    };
    let ticks: Vec<u64> = range
        .as_chunks::<8>()
        .0
        .iter()
        .map(|chunk| u64::from_le_bytes(*chunk))
        .collect();
    drop(range);
    read.unmap();
    let period = f64::from(queue.get_timestamp_period());
    record(redraw_us(&ticks, sample.closed, period, sample.valid_bits));
}

fn record(us: Option<u64>) {
    let mut gpu = GPU_US.lock().unwrap_or_else(|p| p.into_inner());
    *gpu = match us {
        Some(us) => [gpu[0] + 1, gpu[1] + us, gpu[2].max(us), gpu[3]],
        None => [gpu[0], gpu[1], gpu[2], gpu[3] + 1],
    };
}

/// One pair's nanoseconds: both stamps masked to the counter's `valid_bits` and subtracted
/// modulo its width, so a rollover between them still reads right. `None` for a stamp wgpu
/// zeroed as never written, a period the queue does not report, or a span that is not
/// positive or not plausible.
fn span_ns(begin: u64, end: u64, period: f64, valid_bits: u32) -> Option<f64> {
    let mask = match valid_bits {
        64.. => u64::MAX,
        bits => (1u64 << bits) - 1,
    };
    let (begin, end) = (begin & mask, end & mask);
    if begin == 0 || end == 0 || !(period.is_finite() && period > 0.0) {
        return None;
    }
    let ns = (end.wrapping_sub(begin) & mask) as f64 * period;
    (ns > 0.0 && ns <= ABSURD_NS).then_some(ns)
}

/// A redraw's µs over the `closed` pairs of `ticks`; `None` when any of them is a misread,
/// so one bad stamp never passes for the redraw's time.
fn redraw_us(ticks: &[u64], closed: u32, period: f64, valid_bits: u32) -> Option<u64> {
    let mut ns = 0.0;
    for (pair, stamps) in ticks
        .as_chunks::<2>()
        .0
        .iter()
        .enumerate()
        .take(PAIRS as usize)
    {
        if closed & (1 << pair) != 0 {
            ns += span_ns(stamps[0], stamps[1], period, valid_bits)?;
        }
    }
    (ns > 0.0).then_some((ns / 1000.0) as u64)
}

/// GPU µs per sampled redraw: `{samples, avg, max, rejected}`; a rejected sample read back
/// a stamp that cannot be a redraw's and counts nowhere else.
pub(crate) fn stats() -> serde_json::Value {
    let [count, total, max, rejected] = *GPU_US.lock().unwrap_or_else(|p| p.into_inner());
    serde_json::json!({"samples": count, "avg": total.checked_div(count), "max": max, "rejected": rejected})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_span_is_its_ticks_times_the_period() {
        assert_eq!(span_ns(1_000, 1_250, 1.0, 64), Some(250.0));
        // A 19.2 MHz counter, as on many mobile GPUs: 52.083 ns a tick.
        let ns = span_ns(5_000_000, 5_000_192, 52.083_332, 64).unwrap();
        assert!((ns - 10_000.0).abs() < 0.01, "{ns}");
    }

    #[test]
    fn stamps_are_masked_to_the_valid_bits_and_subtracted_across_a_wrap() {
        let top = 1u64 << 36;
        // Bits above the valid 36 are not the counter's and change nothing.
        assert_eq!(
            span_ns(
                0xABC0_0000_0000_0010 | 5,
                0x1230_0000_0000_0010 | 9,
                1.0,
                36
            ),
            Some(4.0)
        );
        // The counter rolled over between the stamps.
        assert_eq!(span_ns(top - 10, 6, 1.0, 36), Some(16.0));
        assert_eq!(span_ns(u64::MAX - 9, 6, 1.0, 64), Some(16.0));
    }

    #[test]
    fn misreads_are_rejected_not_reported() {
        // A begin wgpu never saw written reads 0: the end alone is the GPU clock, hours.
        assert_eq!(span_ns(0, 13_600_000_000_000, 1.0, 64), None);
        assert_eq!(span_ns(1_000, 0, 1.0, 64), None);
        assert_eq!(span_ns(1_000, 1_000, 1.0, 64), None, "not positive");
        // End before begin without a rollover wraps to most of the counter's range.
        assert_eq!(span_ns(2_000, 1_000, 1.0, 64), None);
        assert_eq!(span_ns(2_000, 1_000, 1.0, 36), None);
        assert_eq!(
            span_ns(1_000, 1_000 + 2_000_000_000, 1.0, 64),
            None,
            "two seconds"
        );
        assert_eq!(span_ns(1_000, 2_000, 0.0, 64), None, "no period");
        assert_eq!(span_ns(1_000, 2_000, f64::NAN, 64), None);
    }

    #[test]
    fn a_redraw_sums_its_closed_pairs_and_one_misread_rejects_it() {
        let ticks = [100, 400, 0, 0, 1_000, 1_700];
        // Pair 1 was opened but never closed: its unwritten zeros are skipped.
        assert_eq!(
            redraw_us(&ticks.map(|t| t * 1_000), 0b101, 1.0, 64),
            Some(1_000)
        );
        assert_eq!(redraw_us(&ticks, 0b111, 1.0, 64), None);
        assert_eq!(redraw_us(&[0, 13_600_000_000_000], 0b1, 1.0, 64), None);
        assert_eq!(redraw_us(&ticks, 0, 1.0, 64), None, "nothing closed");
    }

    /// A real device, where the host has one with timestamps: the sample is this thread's,
    /// and its readback is a plausible time, not an absolute clock.
    #[test]
    fn a_sample_is_this_threads_and_reads_back_a_plausible_time() {
        let instance = wgpu::Instance::default();
        let Ok(adapter) =
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
        else {
            return;
        };
        let features = adapter.features()
            & (wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS);
        if !features.contains(wgpu::Features::TIMESTAMP_QUERY) {
            return;
        }
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_features: features,
            ..Default::default()
        }))
        .unwrap();
        let target = device
            .create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: 256,
                    height: 256,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
            .create_view(&Default::default());
        let before = *GPU_US.lock().unwrap();
        assert!(start(&device));
        let mut encoder = device.create_command_encoder(&Default::default());
        let span = begin(&mut encoder);
        assert_eq!(span, Some(0));
        let elsewhere = std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    let mut encoder = device.create_command_encoder(&Default::default());
                    begin(&mut encoder)
                })
                .join()
                .unwrap()
        });
        assert_eq!(
            elsewhere, None,
            "another thread's draw stays out of the sample"
        );
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                    store: wgpu::StoreOp::Store,
                },
                depth_slice: None,
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        end(&mut encoder, span);
        queue.submit([encoder.finish()]);
        finish(&device, &queue);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let [count, total, _, rejected] = loop {
            let stats = *GPU_US.lock().unwrap();
            if stats[0] + stats[3] > before[0] + before[3] || std::time::Instant::now() > deadline {
                break stats;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        assert_eq!(
            rejected, before[3],
            "the readback waited for the redraw's stamps"
        );
        assert_eq!(count, before[0] + 1, "the sample was read back");
        let us = total - before[1];
        assert!(us < 1_000_000, "{us} µs");
    }
}
