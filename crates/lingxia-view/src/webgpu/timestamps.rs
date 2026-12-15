//! Resolved timestamps in nanoseconds, as WebGPU has them: a backend whose ticks are not
//! nanoseconds (Adreno's are 52 ns) resolves into a buffer of ours, scales it there on the GPU
//! and copies the nanoseconds into the page's buffer, all in the resolving encoder.

use wgpu::util::DeviceExt;

const SHADER: &str = r#"
@group(0) @binding(0) var<storage, read_write> stamps: array<vec2u>;
// x: how many, y: nanoseconds per tick in 16.16 fixed point.
@group(0) @binding(1) var<uniform> scale: vec4u;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3u) {
    if (id.x >= scale.x) { return; }
    let t = stamps[id.x];
    var a = array<u32, 4>(t.x & 0xffffu, t.x >> 16u, t.y & 0xffffu, t.y >> 16u);
    let m = array<u32, 2>(scale.y & 0xffffu, scale.y >> 16u);
    // The 96-bit product in 16-bit limbs; every partial product fits a u32.
    var r = array<u32, 6>();
    var carry = 0u;
    for (var k = 0u; k < 6u; k++) {
        var sum = carry;
        carry = 0u;
        for (var j = 0u; j < 2u; j++) {
            if (k >= j && k - j < 4u) {
                let p = a[k - j] * m[j];
                sum += p & 0xffffu;
                carry += p >> 16u;
            }
        }
        r[k] = sum & 0xffffu;
        carry += sum >> 16u;
    }
    // Dropping the low limb undoes the fixed point; a product past 64 bits saturates.
    if (r[5] != 0u) {
        stamps[id.x] = vec2u(0xffffffffu, 0xffffffffu);
    } else {
        stamps[id.x] = vec2u(r[1] | (r[2] << 16u), r[3] | (r[4] << 16u));
    }
}
"#;

#[cfg(test)]
thread_local! {
    /// A tick period devices opened on this thread report, as an Adreno's 52 ns.
    pub(crate) static TEST_PERIOD: std::cell::Cell<Option<f32>> = const { std::cell::Cell::new(None) };
}

/// Scales resolved timestamps by a device's tick period.
pub(crate) struct Ticks {
    fixed: u32,
    pipeline: std::sync::OnceLock<wgpu::ComputePipeline>,
    /// Where ticks are resolved and scaled; grows to the largest resolve. Commands on it run in
    /// queue order, so one buffer serves every resolve.
    scratch: std::sync::Mutex<Option<wgpu::Buffer>>,
}

impl Ticks {
    /// `None` where ticks already are nanoseconds.
    pub(crate) fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Option<Self> {
        if !device.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
            return None;
        }
        #[cfg(test)]
        if let Some(period) = TEST_PERIOD.get() {
            return Self::with_period(period);
        }
        Self::with_period(queue.get_timestamp_period())
    }

    fn with_period(period: f32) -> Option<Self> {
        let fixed = (f64::from(period) * 65536.0).round();
        (fixed != 65536.0 && fixed >= 1.0 && fixed <= f64::from(u32::MAX)).then(|| Self {
            fixed: fixed as u32,
            pipeline: Default::default(),
            scratch: Default::default(),
        })
    }

    /// A page's resolve target also takes the copy of the scaled stamps; the page still sees
    /// the usage it asked for.
    pub(crate) fn usage(usage: wgpu::BufferUsages) -> wgpu::BufferUsages {
        if usage.contains(wgpu::BufferUsages::QUERY_RESOLVE) {
            usage | wgpu::BufferUsages::COPY_DST
        } else {
            usage
        }
    }

    /// Resolves `range` of `set` into `buffer` at `offset`, in nanoseconds.
    pub(crate) fn resolve(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        set: &wgpu::QuerySet,
        range: std::ops::Range<u32>,
        buffer: &wgpu::Buffer,
        offset: u64,
    ) {
        let count = range.end.saturating_sub(range.start);
        let size = u64::from(count) * 8;
        let valid = buffer.usage().contains(wgpu::BufferUsages::QUERY_RESOLVE)
            && offset.is_multiple_of(wgpu::QUERY_RESOLVE_BUFFER_ALIGNMENT)
            && offset
                .checked_add(size)
                .is_some_and(|end| end <= buffer.size());
        if size == 0 || !valid {
            // The page's own resolve raises the error WebGPU names, or does nothing.
            encoder.resolve_query_set(set, range, buffer, offset);
            return;
        }
        let scratch = {
            let mut held = self.scratch.lock().unwrap_or_else(|p| p.into_inner());
            if held.as_ref().is_none_or(|scratch| scratch.size() < size) {
                *held = Some(device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("timestamp ticks"),
                    size: size.next_power_of_two().max(256),
                    usage: wgpu::BufferUsages::QUERY_RESOLVE
                        | wgpu::BufferUsages::STORAGE
                        | wgpu::BufferUsages::COPY_SRC,
                    mapped_at_creation: false,
                }));
            }
            held.clone().expect("just made")
        };
        encoder.resolve_query_set(set, range, &scratch, 0);
        self.scale(device, encoder, &scratch, 0, count);
        encoder.copy_buffer_to_buffer(&scratch, 0, buffer, offset, size);
    }

    /// Scales `count` timestamps at `offset` in `buffer`, which a resolve just wrote.
    fn scale(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        buffer: &wgpu::Buffer,
        offset: u64,
        count: u32,
    ) {
        let Some(size) = std::num::NonZeroU64::new(u64::from(count) * 8) else {
            return;
        };
        let pipeline = self.pipeline.get_or_init(|| {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("timestamp ticks to ns"),
                source: wgpu::ShaderSource::Wgsl(SHADER.into()),
            });
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("timestamp ticks to ns"),
                layout: None,
                module: &module,
                entry_point: Some("main"),
                compilation_options: Default::default(),
                cache: None,
            })
        });
        let scale = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("timestamp scale"),
            contents: &[count, self.fixed, 0, 0]
                .iter()
                .flat_map(|word| word.to_le_bytes())
                .collect::<Vec<u8>>(),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer,
                        offset,
                        size: Some(size),
                    }),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: scale.as_entire_binding(),
                },
            ],
        });
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(count.div_ceil(64), 1, 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticks_scale_to_nanoseconds_as_wide_integers_do() {
        assert!(Ticks::with_period(1.0).is_none(), "nanosecond ticks stay");
        let Some(published) = crate::webgpu::adapter::publish_for_tests() else {
            return;
        };
        let (device, queue) =
            pollster::block_on(published.adapter.request_device(&Default::default())).unwrap();
        let period = 52.083_332_f32;
        let ticks = Ticks::with_period(period).unwrap();
        let stamps: [u64; 5] = [0, 1, 1_234_567_890_123, u64::MAX / 100_000, u64::MAX];
        let bytes: Vec<u8> = [0u64; 32]
            .iter()
            .chain(&stamps)
            .flat_map(|stamp| stamp.to_le_bytes())
            .collect();
        let usage = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC;
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: &bytes,
            usage,
        });
        let read = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 40,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        // At an offset, as a resolve's destinationOffset puts them.
        ticks.scale(&device, &mut encoder, &buffer, 256, 5);
        encoder.copy_buffer_to_buffer(&buffer, 256, &read, 0, 40);
        queue.submit([encoder.finish()]);
        read.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(std::time::Duration::from_secs(30)),
            })
            .unwrap();
        let got: Vec<u64> = read.slice(..).get_mapped_range().unwrap()[..]
            .chunks(8)
            .map(|chunk| u64::from_le_bytes(chunk.try_into().unwrap()))
            .collect();
        let want: Vec<u64> = stamps
            .iter()
            .map(|&stamp| {
                let product = (u128::from(stamp) * u128::from(ticks.fixed)) >> 16;
                u64::try_from(product).unwrap_or(u64::MAX)
            })
            .collect();
        assert_eq!(got, want);
        assert_eq!(got[2], 64_300_404_664_569, "about 52.08 ns a tick");
    }

    /// A page's resolve lands in nanoseconds at its offset, its buffer keeping the usage the page
    /// gave it; a misaligned offset is still the page's validation error.
    #[test]
    fn a_resolve_lands_scaled_and_a_bad_offset_stays_an_error() {
        let Some(published) = crate::webgpu::adapter::publish_for_tests() else {
            return;
        };
        if !published
            .adapter
            .features()
            .contains(wgpu::Features::TIMESTAMP_QUERY)
        {
            return;
        }
        let (device, queue) =
            pollster::block_on(published.adapter.request_device(&wgpu::DeviceDescriptor {
                required_features: wgpu::Features::TIMESTAMP_QUERY,
                ..Default::default()
            }))
            .unwrap();
        let ticks = Ticks::with_period(52.083_332).unwrap();
        let set = device.create_query_set(&wgpu::QuerySetDescriptor {
            label: None,
            ty: wgpu::QueryType::Timestamp,
            count: 2,
        });
        // A pass with no work samples nothing on Metal.
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(
                "@group(0) @binding(0) var<storage, read_write> o: array<u32>;\n\
                 @compute @workgroup_size(64) fn main(@builtin(global_invocation_id) i: vec3u) \
                 { o[i.x] = i.x * 3u; }"
                    .into(),
            ),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: None,
            layout: None,
            module: &module,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let sink = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 64 * 64 * 4,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: sink.as_entire_binding(),
            }],
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: None,
                timestamp_writes: Some(wgpu::ComputePassTimestampWrites {
                    query_set: &set,
                    beginning_of_pass_write_index: Some(0),
                    end_of_pass_write_index: Some(1),
                }),
            });
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(64, 1, 1);
        }
        queue.submit([encoder.finish()]);
        // Resolved after the stamps landed: Metal can resolve zeros sooner.
        device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(std::time::Duration::from_secs(30)),
            })
            .unwrap();
        let buffer = |usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 512,
                usage,
                mapped_at_creation: false,
            })
        };
        let page = wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC;
        let (raw, scaled) = (buffer(page), buffer(Ticks::usage(page)));
        let read = buffer(wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.resolve_query_set(&set, 0..2, &raw, 0);
        ticks.resolve(&device, &mut encoder, &set, 0..2, &scaled, 256);
        encoder.copy_buffer_to_buffer(&raw, 0, &read, 0, 16);
        encoder.copy_buffer_to_buffer(&scaled, 256, &read, 16, 16);
        queue.submit([encoder.finish()]);
        read.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(std::time::Duration::from_secs(30)),
            })
            .unwrap();
        let got: Vec<u64> = read.slice(..32).get_mapped_range().unwrap()[..]
            .chunks(8)
            .map(|chunk| u64::from_le_bytes(chunk.try_into().unwrap()))
            .collect();
        let want: Vec<u64> = got[..2]
            .iter()
            .map(|&tick| ((u128::from(tick) * u128::from(ticks.fixed)) >> 16) as u64)
            .collect();
        assert!(got[0] != 0 && got[1] >= got[0], "stamps {got:?}");
        assert_eq!(got[2..], want[..]);

        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let mut encoder = device.create_command_encoder(&Default::default());
        ticks.resolve(&device, &mut encoder, &set, 0..2, &scaled, 8);
        drop(encoder.finish());
        let error = pollster::block_on(scope.pop());
        assert!(
            error.is_some(),
            "a misaligned destinationOffset is an error"
        );
    }
}
