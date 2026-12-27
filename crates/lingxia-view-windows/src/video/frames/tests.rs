use super::super::{Video, join_mta};
use lingxia_view::renderer::gpu::video::Player;
use lingxia_view::renderer::gpu::wgpu;
use std::future::Future;
use std::path::Path;
use std::task::{Context, Poll, Waker};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    loop {
        if let Poll::Ready(out) = future
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        {
            return out;
        }
        std::thread::yield_now();
    }
}

/// A Direct3D 12 device, on any adapter the machine has (software included).
fn renderer() -> Option<(wgpu::Device, wgpu::Queue)> {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::DX12;
    let instance = wgpu::Instance::new(descriptor);
    let adapter = block_on(instance.request_adapter(&Default::default())).ok()?;
    eprintln!("adapter: {}", adapter.get_info().name);
    block_on(adapter.request_device(&Default::default())).ok()
}

fn clip_url(path: &Path) -> String {
    let path = path.canonicalize().unwrap().display().to_string();
    format!(
        "file:///{}",
        path.trim_start_matches(r"\\?\").replace('\\', "/")
    )
}

fn open(path: &Path, copy_only: bool) -> Video {
    join_mta();
    let video = Video::open(&clip_url(path)).unwrap();
    video.events.frames.state().copy_only = copy_only;
    video
}

/// Draws `texture` over a target of `size`, as the renderer samples it.
struct Painter {
    pipeline: wgpu::RenderPipeline,
    target: wgpu::Texture,
    size: [u32; 2],
}

impl Painter {
    fn new(device: &wgpu::Device, size: [u32; 2]) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(
                "@group(0) @binding(0) var frame: texture_2d<f32>;
                 @vertex fn v(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
                     return vec4f(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.0, 1.0);
                 }
                 @fragment fn f(@builtin(position) at: vec4f) -> @location(0) vec4f {
                     return textureLoad(frame, vec2u(at.xy), 0);
                 }"
                .into(),
            ),
        });
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: None,
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: None,
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let target = device.create_texture(&wgpu::TextureDescriptor {
            format,
            ..super::frame_descriptor(
                size,
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            )
        });
        Self {
            pipeline,
            target,
            size,
        }
    }

    fn paint(&self, device: &wgpu::Device, queue: &wgpu::Queue, frame: &wgpu::Texture) {
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(
                    &frame.create_view(&Default::default()),
                ),
            }],
        });
        let view = self.target.create_view(&Default::default());
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Default::default(),
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &bind, &[]);
            pass.draw(0..3, 0..1);
        }
        queue.submit([encoder.finish()]);
    }

    fn pixels(&self, device: &wgpu::Device, queue: &wgpu::Queue) -> Vec<u8> {
        let [width, height] = self.size;
        let pitch = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(pitch * height),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            self.target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(pitch),
                    rows_per_image: None,
                },
            },
            super::extent(self.size),
        );
        queue.submit([encoder.finish()]);
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, |done| done.unwrap());
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let mapped = buffer.slice(..).get_mapped_range().unwrap();
        mapped
            .chunks(pitch as usize)
            .flat_map(|row| row[..width as usize * 4].to_vec())
            .collect()
    }
}

/// The next frame `video` gives within ten seconds.
fn wait_frame(
    video: &mut Video,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
) -> (wgpu::Texture, [u16; 2]) {
    let started = Instant::now();
    loop {
        if let Some(frame) = video.next_frame(device, queue).unwrap() {
            return frame;
        }
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "no frame came: {:?}",
            video.status().error
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Paused at the same places, a player whose frames are shared shows what one whose frames are
/// copied does, through more frames than there are shared textures.
#[test]
fn shared_frames_show_what_copied_ones_do() {
    let Some((device, queue)) = renderer() else {
        return;
    };
    let clip = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/lingxia-showcase/lxapp/public/video/pattern.mp4");
    let mut shared = open(&clip, false);
    let mut copied = open(&clip, true);
    let mut last = Vec::new();
    for step in 0..6 {
        let mut shown = [&mut shared, &mut copied].map(|video| {
            if step > 0 {
                let _ = video.seek(f64::from(step) * 0.4);
            }
            // A seek's frame is the last one that comes; one before it may still arrive first.
            let mut frame = wait_frame(video, &device, &queue);
            let settle = Instant::now();
            while settle.elapsed() < Duration::from_millis(400) {
                if let Some(newer) = video.next_frame(&device, &queue).unwrap() {
                    frame = newer;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            let (texture, size) = frame;
            let painter = Painter::new(&device, size.map(u32::from));
            painter.paint(&device, &queue, &texture);
            painter.pixels(&device, &queue)
        });
        let [ours, theirs] = &mut shown;
        assert_eq!(ours.len(), theirs.len());
        let off = ours
            .iter()
            .zip(theirs.iter())
            .filter(|(a, b)| a.abs_diff(**b) > 3)
            .count();
        assert!(
            off * 1000 < ours.len(),
            "step {step}: {off} of {} differ",
            ours.len()
        );
        assert!(ours.iter().any(|b| *b > 40), "step {step} is black");
        assert_ne!(*ours, last, "step {step} shows the frame before");
        last = std::mem::take(ours);
    }
    assert!(!shared.events.frames.state().copy_only, "not shared");
}

/// A playing clip's frames are drawn on the player's thread and come in order: each shows the
/// clip further on than the one before.
#[test]
fn a_playing_clips_frames_are_ready_before_they_are_taken() {
    let Some((device, queue)) = renderer() else {
        return;
    };
    let clip = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/lingxia-showcase/lxapp/public/video/pattern.mp4");
    let mut video = open(&clip, false);
    let (_, size) = wait_frame(&mut video, &device, &queue);
    let painter = Painter::new(&device, size.map(u32::from));
    video.play();
    let (mut shown, mut ahead, mut changed) = (0, 0, 0);
    let mut last = Vec::new();
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(2) {
        let ready = {
            let state = video.events.frames.state();
            state.shared.as_ref().is_some_and(|s| s.ready.is_some())
        };
        if let Some((texture, _)) = video.next_frame(&device, &queue).unwrap() {
            shown += 1;
            ahead += usize::from(ready);
            painter.paint(&device, &queue, &texture);
            let pixels = painter.pixels(&device, &queue);
            changed += usize::from(pixels != last);
            last = pixels;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(shown > 20, "{shown} frames in two seconds");
    assert!(changed * 10 >= shown * 8, "{changed} of {shown} were new");
    if !video.events.frames.state().on_demand {
        assert!(ahead * 10 >= shown * 9, "{ahead} of {shown} were ready");
    }
}

fn cpu_time() -> Duration {
    let mut times = [FILETIME::default(); 4];
    let [created, exited, kernel, user] = &mut times;
    // SAFETY: a query of this process into four out-pointers.
    unsafe { GetProcessTimes(GetCurrentProcess(), created, exited, kernel, user) }.unwrap();
    let ticks = |t: &FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    Duration::from_nanos((ticks(kernel) + ticks(user)) * 100)
}

/// What a playing clip's frames cost, copied and shared. `LX_VIDEO_CLIP` names the clip.
#[test]
#[ignore = "a measurement"]
fn frame_cost() {
    let (device, queue) = renderer().unwrap();
    let clip = std::env::var("LX_VIDEO_CLIP").unwrap();
    // Alternated, so drift of the machine falls on both alike.
    for copy_only in [true, false, true, false] {
        let name = if copy_only { "copied" } else { "shared" };
        let mut video = open(Path::new(&clip), copy_only);
        while !video.has_new() {
            std::thread::sleep(Duration::from_millis(2));
        }
        let at = Instant::now();
        let (_, size) = wait_frame(&mut video, &device, &queue);
        eprintln!(
            "{name}: first take {:.1} ms",
            at.elapsed().as_secs_f64() * 1e3
        );
        let painter = Painter::new(&device, size.map(u32::from));
        video.play();
        std::thread::sleep(Duration::from_secs(1));
        let (started, cpu) = (Instant::now(), cpu_time());
        let mut costs = Vec::new();
        while started.elapsed() < Duration::from_secs(8) {
            let at = Instant::now();
            if let Some((texture, _)) = video.next_frame(&device, &queue).unwrap() {
                costs.push(at.elapsed());
                painter.paint(&device, &queue, &texture);
            }
            device.poll(wgpu::PollType::Poll).unwrap();
            std::thread::sleep(Duration::from_millis(1));
        }
        let wall = started.elapsed().as_secs_f64();
        let cpu = (cpu_time() - cpu).as_secs_f64();
        assert_eq!(video.events.frames.state().copy_only, copy_only);
        costs.sort();
        let ms = |at: usize| costs[at].as_secs_f64() * 1e3;
        eprintln!(
            "{name} {size:?}: {:.1} fps, take median {:.2} ms, p95 {:.2} ms, max {:.2} ms, cpu {:.0}% of a core",
            costs.len() as f64 / wall,
            ms(costs.len() / 2),
            ms(costs.len() * 95 / 100),
            ms(costs.len() - 1),
            cpu / wall * 100.0,
        );
    }
}
