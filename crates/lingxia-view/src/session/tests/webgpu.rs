//! WebGPU devices on this machine's GPU, driven through the dev-build hook.
use crate::ViewSession;
use rong::Source;

/// A page on the published test adapter; `None` on a machine without a Metal or Vulkan GPU.
fn page() -> Option<ViewSession> {
    crate::webgpu::adapter::publish_for_tests()?;
    Some(ViewSession::new(&super::source("function render(){return h('view',{})}")).unwrap())
}

fn js(page: &ViewSession, source: &str) -> String {
    page.execute(|| {
        page.context
            .eval::<String>(Source::from_bytes(source))
            .map_err(|e| crate::engine::js_error(&page.context, e))
    })
    .unwrap()
}

/// Runs `body` (an async function body with `gpu` in scope) and the page tasks it waits on;
/// answers what it pushed to `out`, joined.
fn run(page: &mut ViewSession, body: &str) -> String {
    page.eval(&format!(
        "globalThis.out=[];(async()=>{{const gpu=__lingxiaWebGPUTest.gpu;{body}}})().catch(e=>out.push('threw '+e.name+': '+e.message)).finally(()=>out.push('done'))"
    ))
    .unwrap();
    for _ in 0..2000 {
        while page.take_yield() {
            page.run_yields().unwrap();
        }
        // Callbacks (maps, work done) land through polls, as the page's 4 ms timer makes them.
        page.eval("__lingxiaWebGPUTest.raw.poll()").unwrap();
        if js(page, "String(out.at(-1)==='done')") == "true" {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    js(page, "out.slice(0,-1).join(', ')")
}

#[test]
fn a_page_device_opens_on_the_renderers_adapter_and_destroy_ends_it() {
    let Some(mut page) = page() else { return };
    let seen = run(
        &mut page,
        "const a=await gpu.requestAdapter();\
         out.push(a.features.has('core-features-and-limits'),a.limits.maxTextureDimension2D>=8192,a.info.vendor!==undefined,[...a.features].length===a.features.size);\
         const d=await a.requestDevice({requiredFeatures:[],label:'game'});\
         out.push(d.label,d.features.has('core-features-and-limits'),d.limits.maxBindGroups,__lingxiaWebGPUTest.liveDevices());\
         d.destroy();d.destroy();const info=await d.lost;out.push(info.reason,__lingxiaWebGPUTest.liveDevices());",
    );
    assert_eq!(
        seen,
        "true, true, true, true, game, true, 4, 1, destroyed, 0"
    );
    assert_eq!(page.webgpu_devices(), 0);
}

#[test]
fn refused_requests_reject_as_the_spec_says_and_the_cap_is_four() {
    let Some(mut page) = page() else { return };
    let seen = run(
        &mut page,
        "const name=p=>p.then(()=>'ok',e=>e.name);\
         const a=await gpu.requestAdapter();\
         out.push(await name(a.requestDevice({requiredFeatures:['no-such-feature']})));\
         out.push(await name(a.requestDevice({requiredFeatures:['timestamp-query']})));\
         out.push(await name(a.requestDevice({requiredLimits:{maxBindGroups:1e6}})));\
         out.push(await name(a.requestDevice({requiredLimits:{noSuchLimit:1}})));\
         out.push(await name(a.requestDevice({requiredLimits:{maxBindGroups:-1}})));\
         out.push(await name(a.requestDevice()));\
         out.push(await name(a.requestDevice()));\
         for(let i=0;i<3;i++)await (await gpu.requestAdapter()).requestDevice();\
         out.push(await name((await gpu.requestAdapter()).requestDevice()));",
    );
    assert_eq!(
        seen,
        "TypeError, TypeError, OperationError, OperationError, TypeError, ok, OperationError, OperationError"
    );
    assert_eq!(page.webgpu_devices(), 4);
}

#[test]
fn a_device_needs_a_current_page() {
    let Some(mut page) = page() else { return };
    let seen = run(
        &mut page,
        "const a=await gpu.requestAdapter();__lingxiaPageTasks(false);\
         const p=a.requestDevice();__lingxiaPageTasks(true);\
         out.push(await p.then(()=>'ok',e=>e.name+' '+(e instanceof DOMException)));",
    );
    assert_eq!(seen, "InvalidStateError true");
    assert_eq!(page.webgpu_devices(), 0);
}

#[test]
fn lose_device_loses_every_live_device_as_unknown() {
    let Some(mut page) = page() else { return };
    run(
        &mut page,
        "const d=await (await gpu.requestAdapter()).requestDevice();\
         globalThis.lost=d.lost.then(info=>info.reason+': '+info.message);",
    );
    assert_eq!(page.webgpu_devices(), 1);
    let answer = page.lose_gpu_canvases().unwrap();
    assert_eq!(answer["devices"], 1, "{answer}");
    assert_eq!(page.webgpu_devices(), 0);
    let seen = run(&mut page, "out.push(await lost)");
    assert_eq!(seen, "unknown: lxdev page lose-device");
}

const SCENE: &str = "const d=await (await gpu.requestAdapter()).requestDevice();const raw=__lingxiaWebGPUTest.raw;\
     const buffer=raw.create(d,'createBuffer',{size:256,usage:0x28});\
     const module=raw.create(d,'createShaderModule',{code:'@vertex fn v()->@builtin(position) vec4f{return vec4f();}'});\
     const pipeline=raw.create(d,'createRenderPipeline',0,{layout:'auto',vertex:{module},fragment:{module,targets:[{format:'bgra8unorm'}]}});\
     const target=raw.create(d,'createTexture',{size:[4,4],format:'bgra8unorm',usage:0x10});";

#[test]
fn a_frame_crosses_at_submit_and_decodes_natively() {
    let Some(mut page) = page() else { return };
    let seen = run(
        &mut page,
        &format!(
            "{SCENE}const e=d.createCommandEncoder();const p=e.beginRenderPass({{colorAttachments:[{{view:target,loadOp:'clear',storeOp:'store'}}]}});\
             p.setPipeline(pipeline);p.setVertexBuffer(0,buffer);p.setIndexBuffer(buffer,'uint16');p.drawIndexed(3);p.end();\
             d.queue.writeBuffer(buffer,0,new Float32Array(4));d.queue.submit([e.finish()]);\
             out.push(raw.stream(d).length,__lingxiaGpuDecodeNanos()>0);\
             d.createCommandEncoder();out.push(raw.stream(d).length>0);await 0;globalThis.dev=d;"
        ),
    );
    assert_eq!(seen, "0, true, true");
    // The task that left a command in the stream sent it as it ended.
    assert_eq!(
        js(&page, "String(__lingxiaWebGPUTest.raw.stream(dev).length)"),
        "0"
    );
    assert_eq!(page.webgpu_devices(), 1, "nothing was lost");
}

#[test]
fn a_stream_that_does_not_decode_loses_its_device() {
    let Some(mut page) = page() else { return };
    let seen = run(
        &mut page,
        "const d=await (await gpu.requestAdapter()).requestDevice();\
         const answer=__lingxiaGpuFlush(__lingxiaWebGPUTest.raw.id(d),new Uint8Array([1,4,0,0,9,9,9,9]),8,new Uint8Array(0),0);\
         out.push(answer);__lingxiaWebGPUTest.raw.flush(d);d.createCommandEncoder();__lingxiaWebGPUTest.raw.flush(d);\
         const info=await d.lost;out.push(info.reason,/did not decode/.test(info.message));",
    );
    assert_eq!(seen, "1, unknown, true");
    assert_eq!(page.webgpu_devices(), 0);
}

/// A triangle drawn through the whole API, copied to a buffer and read back after mapAsync.
#[test]
fn a_triangle_draws_and_reads_back_through_map_async() {
    let Some(mut page) = page() else { return };
    let seen = run(
        &mut page,
        "const d=await (await gpu.requestAdapter()).requestDevice();\
         const module=d.createShaderModule({code:'@vertex fn v(@builtin(vertex_index) i:u32)->@builtin(position) vec4f{var p=array(vec2f(-1,-1),vec2f(3,-1),vec2f(-1,3));return vec4f(p[i],0,1);}\\n@fragment fn f()->@location(0) vec4f{return vec4f(1,0.5,0,1);}'});\
         const pipeline=d.createRenderPipeline({layout:'auto',vertex:{module},fragment:{module,targets:[{format:'rgba8unorm'}]}});\
         const target=d.createTexture({size:[4,4],format:'rgba8unorm',usage:16|1});\
         const read=d.createBuffer({size:256*4,usage:1|8});\
         const e=d.createCommandEncoder();const p=e.beginRenderPass({colorAttachments:[{view:target.createView(),loadOp:'clear',storeOp:'store',clearValue:[0,0,1,1]}]});\
         p.setPipeline(pipeline);p.draw(3);p.end();\
         e.copyTextureToBuffer({texture:target},{buffer:read,bytesPerRow:256},[4,4]);d.queue.submit([e.finish()]);\
         await d.queue.onSubmittedWorkDone();await read.mapAsync(1);\
         out.push(read.mapState,[...new Uint8Array(read.getMappedRange(0,4))].join('/'));read.unmap();out.push(read.mapState);",
    );
    assert_eq!(seen, "mapped, 255/128/0/255, unmapped");
}

/// A task that encodes more than the stream's first memory holds grows it, shared or not, and
/// every command crosses.
#[test]
fn a_stream_grows_past_its_first_memory_within_a_task() {
    let Some(mut page) = page() else { return };
    let seen = run(
        &mut page,
        "const d=await (await gpu.requestAdapter()).requestDevice();\
         const b=d.createBuffer({size:4096*4,usage:8|1});const data=new Uint32Array(64);\
         for(let i=0;i<4096;i++){data[0]=i;d.queue.writeBuffer(b,(i%64)*256,data,0,1);}\
         const e=d.createCommandEncoder();for(let i=0;i<6000;i++)e.insertDebugMarker('m');d.queue.submit([e.finish()]);\
         await b.mapAsync(1,63*256,4);out.push(new Uint32Array(b.getMappedRange(63*256,4))[0]);",
    );
    assert_eq!(seen, "4095");
}

/// The first pixel of `texture` on `device`, as BGRA or RGBA bytes.
fn first_pixel(device: &wgpu::Device, queue: &wgpu::Queue, texture: &wgpu::Texture) -> [u8; 4] {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 256,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(256),
                rows_per_image: None,
            },
        },
        wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([encoder.finish()]);
    buffer.map_async(wgpu::MapMode::Read, .., |_| {});
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let bytes = buffer.get_mapped_range(..4).unwrap().to_vec();
    [bytes[0], bytes[1], bytes[2], bytes[3]]
}

/// A canvas frame crosses to the compositor with no copy: the page draws into a ring slot, the
/// task's end presents it, and the UI device reads the same memory at the canvas's size.
#[test]
fn a_canvas_frame_drawn_in_a_task_reaches_the_compositor() {
    let Some(mut page) = page() else { return };
    let seen = run(
        &mut page,
        "const d=await (await gpu.requestAdapter()).requestDevice();\
         const canvas=new OffscreenCanvas(5,3);const context=canvas.getContext('webgpu');\
         context.configure({device:d,format:gpu.getPreferredCanvasFormat(),alphaMode:'premultiplied',viewFormats:['bgra8unorm-srgb']});\
         const texture=context.getCurrentTexture();out.push(texture.width+'x'+texture.height,texture===context.getCurrentTexture());\
         const e=d.createCommandEncoder();\
         e.beginRenderPass({colorAttachments:[{view:texture.createView({format:'bgra8unorm-srgb'}),loadOp:'clear',storeOp:'store',clearValue:[1,0,0,1]}]}).end();\
         d.queue.submit([e.finish()]);\
         d.pushErrorScope('validation');\
         await d.queue.onSubmittedWorkDone();\
         const after=d.createCommandEncoder();\
         after.beginRenderPass({colorAttachments:[{view:texture.createView(),loadOp:'clear',storeOp:'store'}]}).end();\
         d.queue.submit([after.finish()]);\
         const expired=await d.popErrorScope();out.push(expired?.constructor.name);\
         d.pushErrorScope('validation');context.configure({device:d,format:'bgra8unorm',usage:8|16});\
         out.push((await d.popErrorScope())?.constructor.name);",
    );
    assert_eq!(
        seen, "5x3, true, GPUValidationError, GPUValidationError",
        "a texture used after its task is expired; STORAGE_BINDING is a validation error"
    );
    let key = crate::webgpu::ring::key(page.renderer.videos.scope(), -1);
    let ring = crate::webgpu::ring::existing(&key).expect("the canvas's ring");
    for _ in 0..200 {
        if ring.has_new(0) {
            break;
        }
        page.eval("__lingxiaWebGPUTest.raw.poll()").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let published = crate::webgpu::adapter::publish_for_tests().unwrap();
    let (ui, ui_queue) =
        pollster::block_on(published.adapter.request_device(&Default::default())).unwrap();
    let (texture, _) = ring.take(&ui, 0).unwrap().expect("a finished frame");
    assert_eq!([texture.width(), texture.height()], [5, 3]);
    // Red through the sRGB view, read as BGRA.
    assert_eq!(first_pixel(&ui, &ui_queue, &texture), [0, 0, 255, 255]);
    assert_eq!(ring.scale(), 1.0);
    drop(page);
    assert!(
        crate::webgpu::ring::existing(&key).is_none(),
        "the page's rings close with it"
    );
}

/// Five `lxdev page lose-device` cycles, each rebuilding the triangle on a new device: one device
/// and one ring after each, and the lost device's ring goes with it.
#[test]
fn five_lose_device_cycles_each_rebuild_with_one_device_and_one_ring() {
    let Some(mut page) = page() else { return };
    let key = crate::webgpu::ring::key(page.renderer.videos.scope(), -1);
    page.eval("globalThis.canvas=new OffscreenCanvas(8,8)")
        .unwrap();
    let mut last = 0;
    for cycle in 0..5 {
        let seen = run(
            &mut page,
            "const d=await (await gpu.requestAdapter()).requestDevice();\
             const context=canvas.getContext('webgpu');context.configure({device:d,format:'bgra8unorm'});\
             const module=d.createShaderModule({code:'@vertex fn v(@builtin(vertex_index) i:u32)->@builtin(position) vec4f{var p=array(vec2f(0,1),vec2f(-1,-1),vec2f(1,-1));return vec4f(p[i],0,1);}\\n@fragment fn f()->@location(0) vec4f{return vec4f(1,0,0,1);}'});\
             const pipeline=d.createRenderPipeline({layout:'auto',vertex:{module},fragment:{module,targets:[{format:'bgra8unorm'}]}});\
             const e=d.createCommandEncoder();const p=e.beginRenderPass({colorAttachments:[{view:context.getCurrentTexture().createView(),loadOp:'clear',storeOp:'store'}]});\
             p.setPipeline(pipeline);p.draw(3);p.end();d.queue.submit([e.finish()]);\
             await d.queue.onSubmittedWorkDone();globalThis.lost=d.lost.then(info=>info.reason);out.push(__lingxiaWebGPUTest.liveDevices());",
        );
        assert_eq!(seen, "1", "cycle {cycle}");
        assert_eq!(page.webgpu_devices(), 1, "cycle {cycle}");
        let ring = crate::webgpu::ring::existing(&key).expect("the canvas's ring");
        // The frame is done once the page device polls past it, as the compositor would see it.
        for _ in 0..500 {
            if ring.has_new(last) {
                break;
            }
            page.eval("__lingxiaWebGPUTest.raw.poll()").unwrap();
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let answer = page.lose_gpu_canvases().unwrap();
        assert_eq!(answer["devices"], 1, "cycle {cycle}: {answer}");
        assert_eq!(page.webgpu_devices(), 0, "cycle {cycle}");
        // D9: the frame on show outlives its device until the replacement's first frame.
        let ring = crate::webgpu::ring::existing(&key).expect("the ring stays");
        let published = crate::webgpu::adapter::publish_for_tests().unwrap();
        let (ui, ui_queue) =
            pollster::block_on(published.adapter.request_device(&Default::default())).unwrap();
        let (shown, seq) = ring
            .take(&ui, 0)
            .unwrap()
            .expect("the last frame is still composited");
        last = seq;
        assert_eq!(first_pixel(&ui, &ui_queue, &shown)[3], 255, "cycle {cycle}");
        assert_eq!(run(&mut page, "out.push(await lost)"), "unknown");
    }
}

#[test]
fn errors_reach_their_scope_or_uncapturederror() {
    let Some(mut page) = page() else { return };
    let seen = run(
        &mut page,
        "const d=await (await gpu.requestAdapter()).requestDevice();\
         d.pushErrorScope('validation');d.pushErrorScope('out-of-memory');\
         d.createBuffer({size:16,usage:1|128});\
         out.push(String(await d.popErrorScope()));\
         const e=await d.popErrorScope();out.push(e?.constructor.name,e instanceof __lingxiaWebGPUTest.interfaces.GPUError);\
         const heard=new Promise(r=>d.addEventListener('uncapturederror',event=>r(event.error.constructor.name)));\
         d.createBuffer({size:16,usage:2|128});d.createCommandEncoder();__lingxiaWebGPUTest.raw.flush(d);\
         out.push(await heard);",
    );
    assert_eq!(seen, "null, GPUValidationError, true, GPUValidationError");
}

#[test]
fn shader_errors_reject_async_pipelines_and_reach_compilation_info() {
    let Some(mut page) = page() else { return };
    let seen = run(
        &mut page,
        "const d=await (await gpu.requestAdapter()).requestDevice();\
         const module=d.createShaderModule({code:'@vertex fn v() -> @builtin(position) vec4f {\\n  return nope;\\n}'});\
         const info=await module.getCompilationInfo();\
         out.push(info.messages.length>0,info.messages[0]?.type,info.messages[0]?.lineNum);\
         const failed=await d.createRenderPipelineAsync({layout:'auto',vertex:{module}}).catch(e=>e);\
         out.push(failed.name,failed.reason);\
         d.pushErrorScope('validation');const kept=await d.popErrorScope();out.push(String(kept));",
    );
    assert_eq!(seen, "true, error, 2, GPUPipelineError, validation, null");
}

/// Q8: collected wrappers reach their `FinalizationRegistry` on this engine, so ids come back.
#[test]
fn finalization_registry_callbacks_run_on_this_engine() {
    let Some(page) = page() else { return };
    page.eval(
        "globalThis.freed=0;globalThis.reg=new FinalizationRegistry(()=>freed++);\
         (()=>{for(let i=0;i<10000;i++)reg.register({i},i)})();",
    )
    .unwrap();
    let started = std::time::Instant::now();
    while started.elapsed() < std::time::Duration::from_secs(20) {
        // Churn the heap so the engine collects, then let it run what it deferred.
        page.eval("(()=>{let a=[];for(let i=0;i<20000;i++)a.push({i,s:'x'+i});return a.length})()")
            .unwrap();
        page._runtime.run_gc();
        page._runtime.run_engine_timers();
        if js(&page, "String(freed)") != "0" {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let freed: u32 = js(&page, "String(freed)").parse().unwrap();
    assert!(freed > 0, "no FinalizationRegistry callback ran in 20 s");
}

/// The crossing benchmark of plan §2.6 on this machine's engine, the bench page's frame run as
/// page tasks: 500 draws of 8 calls, flushed at submit, decoded natively with no GPU work.
/// `cargo test -p lingxia-view --features gpu,audio --release --lib -- --ignored webgpu_crossing_bench --nocapture`
#[test]
#[ignore = "a benchmark: run it alone, in release"]
fn webgpu_crossing_bench() {
    let Some(mut page) = page() else { return };
    run(
        &mut page,
        "const d=await (await gpu.requestAdapter()).requestDevice();const raw=__lingxiaWebGPUTest.raw;raw.decodeOnly(d,true);\
         const buffer=(size,usage)=>raw.create(d,'createBuffer',{size,usage});\
         const uniforms=buffer(500*256,0x48),vertices=buffer(4096,0x28),normals=buffer(4096,0x28),indices=buffer(1024,0x18);\
         const layout=raw.create(d,'createBindGroupLayout',{entries:[{binding:0,visibility:3,buffer:{}}]});\
         const groups=[0,1].map(()=>raw.create(d,'createBindGroup',{layout,entries:[{binding:0,resource:{buffer:uniforms,size:256}}]}));\
         const module=raw.create(d,'createShaderModule',{code:''});\
         const pipeline=raw.create(d,'createRenderPipeline',0,{layout:'auto',vertex:{module,buffers:[{arrayStride:12,attributes:[{format:'float32x3',offset:0,shaderLocation:0}]},{arrayStride:12,attributes:[{format:'float32x3',offset:0,shaderLocation:1}]}]},fragment:{module,targets:[{format:'bgra8unorm'}]}});\
         const view=raw.create(d,'createView',raw.create(d,'createTexture',{size:[64,64],format:'bgra8unorm',usage:0x10}),{});\
         raw.flush(d);\
         const pass={colorAttachments:[{view,loadOp:'clear',storeOp:'store',clearValue:{r:0,g:0,b:0,a:1}}]};\
         const data=new Float32Array(16),list=[null],N=600;\
         const total=new Float64Array(N),encode=new Float64Array(N),cross=new Float64Array(N),decode=new Float64Array(N),calls=new Float64Array(N);let heap0;\
         globalThis.bench={frame(n){const at=n-60;if(at===0){heap0=raw.heap();raw.count(d,true);}\
           const t0=performance.now();const e=d.createCommandEncoder();const p=e.beginRenderPass(pass);\
           for(let i=0;i<500;i++){p.setPipeline(pipeline);p.setBindGroup(0,groups[0]);p.setBindGroup(1,groups[1]);p.setVertexBuffer(0,vertices);p.setVertexBuffer(1,normals);p.setIndexBuffer(indices,'uint16');p.drawIndexed(36);data[0]=i;d.queue.writeBuffer(uniforms,i*256,data);}\
           p.end();list[0]=e.finish();d.queue.submit(list);const t1=performance.now();raw.flush(d);const t2=performance.now();\
           if(at>=0){const c=raw.counters(d);encode[at]=t1-t0;cross[at]=t2-t1;total[at]=t2-t0;decode[at]=c.decodeMs;calls[at]=c.commands;}},\
          result(){const q=(a,f)=>{const s=Float64Array.from(a).sort();return s[Math.min(s.length-1,Math.floor(f*s.length))]};const r=x=>Math.round(x*1000)/1000;const h=raw.heap();\
           const enc=q(encode,.5),dec=q(decode,.5),tot=q(total,.5),per=q(calls,.5);\
           return JSON.stringify({scene:'synthetic-500',engine:h.engine,callsPerFrame:per,encodeMedianMs:r(enc),crossMedianMs:r(q(cross,.5)),decodeMedianMs:r(dec),frameJsMedianMs:r(tot),frameJsP95Ms:r(q(total,.95)),bindingMedianMs:r(enc+dec),usPerCall:r(enc*1000/per),heapSource:h.source,heapGrowthBytes:h.bytes-heap0.bytes});}};",
    );
    for n in 0..660 {
        page.eval(&format!("bench.frame({n})")).unwrap();
    }
    println!("VIEW_WEBGPU_BENCH {}", js(&page, "bench.result()"));
}

/// A hot swap keeps the canvas showing: the new isolate draws into the ring the old one showed,
/// keyed by the page's scope, and the old frame stays on show until the new one lands.
#[cfg(feature = "hot-swap")]
#[test]
fn a_hot_swap_keeps_the_canvas_showing() {
    let Some(mut page) = page() else { return };
    let scope = page.renderer.videos.scope();
    let key = crate::webgpu::ring::key(scope, -1);
    let draw = |page: &mut ViewSession, color: &str| {
        run(
            page,
            &format!(
                "const d=await (await gpu.requestAdapter()).requestDevice();globalThis.keep=d;\
                 const context=new OffscreenCanvas(4,4).getContext('webgpu');context.configure({{device:d,format:'bgra8unorm'}});\
                 const e=d.createCommandEncoder();e.beginRenderPass({{colorAttachments:[{{view:context.getCurrentTexture().createView(),loadOp:'clear',storeOp:'store',clearValue:{color}}}]}}).end();\
                 d.queue.submit([e.finish()]);await d.queue.onSubmittedWorkDone();"
            ),
        )
    };
    let settle = |page: &mut ViewSession, ring: &crate::webgpu::ring::Ring, seen: u64| {
        for _ in 0..500 {
            if ring.has_new(seen) {
                return;
            }
            page.eval("__lingxiaWebGPUTest.raw.poll()").unwrap();
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    };
    assert_eq!(draw(&mut page, "[1,0,0,1]"), "");
    let ring = crate::webgpu::ring::existing(&key).expect("the canvas's ring");
    settle(&mut page, &ring, 0);
    let published = crate::webgpu::adapter::publish_for_tests().unwrap();
    let (ui, ui_queue) =
        pollster::block_on(published.adapter.request_device(&Default::default())).unwrap();
    let (_, seen) = ring.take(&ui, 0).unwrap().unwrap();
    page.swap_module(&super::source("function render(){return h('view',{})}"))
        .unwrap();
    assert_eq!(
        page.renderer.videos.scope(),
        scope,
        "the page keeps its scope"
    );
    // The old isolate's device went with it; its frame is still the one on show.
    let ring = crate::webgpu::ring::existing(&key).expect("the ring stays");
    let (shown, _) = ring.take(&ui, 0).unwrap().expect("still composited");
    assert_eq!(first_pixel(&ui, &ui_queue, &shown), [0, 0, 255, 255]);
    // The new isolate's canvas draws under the page's scope, into the same ring.
    assert_eq!(draw(&mut page, "[0,1,0,1]"), "");
    settle(&mut page, &ring, seen);
    let (shown, _) = ring
        .take(&ui, seen)
        .unwrap()
        .expect("the new isolate's frame");
    assert_eq!(first_pixel(&ui, &ui_queue, &shown), [0, 255, 0, 255]);
}
