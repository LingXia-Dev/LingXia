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
    for i in 0..2000 {
        while page.take_yield() {
            page.run_yields().unwrap();
        }
        // Callbacks (maps, work done) land through polls, as the page's 4 ms timer makes them.
        page.eval("__lingxiaWebGPUTest.raw.poll()").unwrap();
        if js(page, "String(out.at(-1)==='done')") == "true" {
            break;
        }
        if i < 50 {
            std::thread::yield_now();
        } else {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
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

/// One task's submits and writes reach the GPU in the order the page made them, though they
/// cross together at its end.
#[test]
fn queue_operations_of_one_task_run_in_order() {
    let Some(mut page) = page() else { return };
    let seen = run(
        &mut page,
        "const d=await (await gpu.requestAdapter()).requestDevice();\
         const src=d.createBuffer({size:16,usage:0xc}),first=d.createBuffer({size:16,usage:9}),second=d.createBuffer({size:16,usage:9});\
         const copy=to=>{const e=d.createCommandEncoder();e.copyBufferToBuffer(src,0,to,0,16);return e.finish()};\
         d.queue.writeBuffer(src,0,new Uint32Array([1,1,1,1]));d.queue.submit([copy(first)]);\
         d.queue.writeBuffer(src,0,new Uint32Array([2,2,2,2]));d.queue.submit([copy(second)]);\
         await Promise.all([first.mapAsync(1),second.mapAsync(1)]);\
         out.push(new Uint32Array(first.getMappedRange())[3],new Uint32Array(second.getMappedRange())[3]);",
    );
    assert_eq!(seen, "1, 2");
}

/// `clears(d,texture,store,value)`: a command buffer whose one pass clears `texture` to `value`
/// and ends in `store`, or loads what it holds where `value` is left out.
const CLEARS: &str = "const clears=(d,texture,store,value)=>{\
     const view=texture.createView(),loadOp=value===undefined?'load':'clear',e=d.createCommandEncoder();\
     e.beginRenderPass(texture.format==='rgba8unorm'?{colorAttachments:[{view,loadOp,storeOp:store,clearValue:value}]}:\
       {colorAttachments:[],depthStencilAttachment:texture.format==='stencil8'?\
         {view,stencilLoadOp:loadOp,stencilStoreOp:store,stencilClearValue:value}:\
         {view,depthLoadOp:loadOp,depthStoreOp:store,depthClearValue:value}}).end();\
     return e.finish()};";

/// A clear and store after a discard in the same task is what a later task loads.
#[test]
fn what_a_pass_stores_after_a_discard_is_there_in_a_later_task() {
    let Some(mut page) = page() else { return };
    let seen = run(
        &mut page,
        &format!(
            "{CLEARS}const d=await (await gpu.requestAdapter()).requestDevice();\
             for(const [format,old,next] of [['rgba8unorm',[0,0,1,1],[1,0,0,1]],['depth32float',0.25,0.5],['stencil8',3,7]]){{\
               const texture=d.createTexture({{size:[4,4],format,usage:16|1}}),read=d.createBuffer({{size:256*4,usage:1|8}});\
               d.queue.submit([clears(d,texture,'store',old)]);await d.queue.onSubmittedWorkDone();\
               d.queue.submit([clears(d,texture,'discard',old)]);d.queue.submit([clears(d,texture,'store',next)]);\
               await d.queue.onSubmittedWorkDone();\
               d.queue.submit([clears(d,texture,'store')]);await d.queue.onSubmittedWorkDone();\
               const e=d.createCommandEncoder();e.copyTextureToBuffer({{texture}},{{buffer:read,bytesPerRow:256}},[4,4]);\
               d.queue.submit([e.finish()]);await read.mapAsync(1);const got=read.getMappedRange(0,4);\
               out.push(format==='depth32float'?new Float32Array(got)[0]:[...new Uint8Array(got)].join('/'));}}"
        ),
    );
    assert_eq!(seen, "255/0/0/255, 0.5, 7/7/7/7");
}

/// A discarded color target reads as zeros, in its command buffer and in later tasks: a plain
/// texture, a layer and a depth slice. What lies beside it stays.
#[test]
fn a_discarded_color_target_reads_as_zeros() {
    let Some(mut page) = page() else { return };
    let seen = run(
        &mut page,
        "const d=await (await gpu.requestAdapter()).requestDevice();d.pushErrorScope('validation');\
         for(const dimension of ['2d','3d'])for(const later of [false,true]){\
           const texture=d.createTexture({size:[4,4,2],dimension,format:'rgba8unorm',usage:16|1}),read=d.createBuffer({size:256*8,usage:1|8});\
           const pass=(e,at,loadOp,storeOp)=>e.beginRenderPass({colorAttachments:[{\
             view:texture.createView(dimension==='3d'?{}:{dimension:'2d',baseArrayLayer:at,arrayLayerCount:1}),\
             ...(dimension==='3d'?{depthSlice:at}:{}),loadOp,storeOp,clearValue:[1,0,0,1]}]}).end();\
           let e=d.createCommandEncoder();pass(e,0,'clear','store');pass(e,1,'clear','store');pass(e,1,'load','discard');\
           if(later){d.queue.submit([e.finish()]);await d.queue.onSubmittedWorkDone();e=d.createCommandEncoder();}\
           pass(e,1,'load','store');\
           e.copyTextureToBuffer({texture},{buffer:read,bytesPerRow:256,rowsPerImage:4},[4,4,2]);\
           d.queue.submit([e.finish()]);await read.mapAsync(1);const got=new Uint8Array(read.getMappedRange());\
           out.push([...got.slice(0,4)].join('/')+' '+[...got.slice(1024,1028)].join('/'));}\
         const error=await d.popErrorScope();out.push(error?error.message:'no error');",
    );
    let each = "255/0/0/255 0/0/0/0";
    assert_eq!(seen, format!("{each}, {each}, {each}, {each}, no error"));
}

/// Each submit costs the driver one, so a task makes one, and another only before the command
/// buffer that follows a discard. So a color discard does reach wgpu, unless the texture had to
/// be made outside it.
#[test]
fn the_submits_of_a_task_go_to_the_gpu_as_one() {
    let Some(published) = crate::webgpu::adapter::publish_for_tests() else {
        return;
    };
    let info = published.adapter.get_info();
    let foreign = info.backend == wgpu::Backend::Dx12 && info.vendor == 0x8086;
    submits_of_a_task("depth32float", "0.5", 2);
    submits_of_a_task("rgba8unorm", "[1,0,0,1]", if foreign { 1 } else { 2 });
}

fn submits_of_a_task(format: &str, value: &str, around_a_discard: u64) {
    let Some(mut page) = page() else { return };
    run(
        &mut page,
        &format!(
            "{CLEARS}globalThis.clears=clears;globalThis.d=await (await gpu.requestAdapter()).requestDevice();\
             globalThis.texture=d.createTexture({{size:[4,4],format:'{format}',usage:16}});"
        ),
    );
    let queue = page.webgpu_queue();
    // An empty submit is counted too, and tells the count so far. A `writeBuffer` would be
    // counted as well: its staging buffer is mapped again.
    let count = || {
        let index = format!("{:?}", queue.submit([]));
        let digits: String = index.chars().filter(char::is_ascii_digit).collect();
        digits.parse::<u64>().unwrap()
    };
    let mut submits = |stores: [&str; 3]| {
        let before = count();
        run(
            &mut page,
            &format!(
                "for(const store of {stores:?}){{d.queue.submit([clears(d,texture,store,{value})]);}}"
            ),
        );
        count() - before - 1
    };
    assert_eq!(submits(["store", "store", "store"]), 1);
    assert_eq!(submits(["store", "store", "discard"]), 1);
    assert_eq!(submits(["store", "discard", "store"]), around_a_discard);
}

/// A canvas frame whose last pass discards the canvas, drawn red before; `after` is what the task
/// does then. Answers what the page saw and the pixel the compositor shows.
fn discarded_canvas(alpha: &str, after: &str) -> Option<(String, Option<[u8; 4]>)> {
    let mut page = page()?;
    let seen = run(
        &mut page,
        &format!(
            "{CLEARS}const d=await (await gpu.requestAdapter()).requestDevice();\
             d.lost.then(info=>out.push('lost '+info.reason));\
             const context=new OffscreenCanvas(4,4).getContext('webgpu');\
             context.configure({{device:d,format:'rgba8unorm',alphaMode:'{alpha}',usage:16|1}});\
             const texture=context.getCurrentTexture();\
             d.queue.submit([clears(d,texture,'store',[1,0,0,1])]);d.queue.submit([clears(d,texture,'discard')]);\
             {after}await d.queue.onSubmittedWorkDone();"
        ),
    );
    let key = crate::webgpu::ring::key(page.renderer.videos.scope(), -1);
    let ring = crate::webgpu::ring::existing(&key).expect("the canvas's ring");
    for _ in 0..500 {
        if ring.has_new(0) {
            break;
        }
        page.eval("__lingxiaWebGPUTest.raw.poll()").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let published = crate::webgpu::adapter::publish_for_tests().unwrap();
    let (ui, ui_queue) =
        pollster::block_on(published.adapter.request_device(&Default::default())).unwrap();
    let shown = ring.take(&ui, 0).unwrap();
    let pixel = shown.map(|(shown, _)| first_pixel(&ui, &ui_queue, &shown));
    Some((seen, pixel))
}

#[test]
fn a_canvas_discarded_and_presented_shows_clear() {
    for (alpha, pixel) in [("premultiplied", [0; 4]), ("opaque", [0, 0, 0, 255])] {
        let Some(got) = discarded_canvas(alpha, "") else {
            return;
        };
        assert_eq!(got, (String::new(), Some(pixel)), "{alpha}");
    }
}

#[test]
fn a_canvas_discarded_and_used_again_reads_as_zeros() {
    let read = "d.queue.submit([clears(d,texture,'store')]);\
         const read=d.createBuffer({size:256*4,usage:1|8}),e=d.createCommandEncoder();\
         e.copyTextureToBuffer({texture},{buffer:read,bytesPerRow:256},[4,4]);d.queue.submit([e.finish()]);\
         await read.mapAsync(1);out.push([...new Uint8Array(read.getMappedRange(0,4))].join('/'));";
    let Some(got) = discarded_canvas("premultiplied", read) else {
        return;
    };
    assert_eq!(got, ("0/0/0/0".to_owned(), Some([0; 4])));
}

/// Writes share one staging upload yet land in the page's order, also around a write too large
/// to stage; a map sees the writes before it, a destroy after a write is no error, and a write
/// wgpu refuses errs in its own scope.
#[test]
fn staged_writes_keep_the_pages_order_and_errors() {
    let Some(mut page) = page() else { return };
    let seen = run(
        &mut page,
        "const d=await (await gpu.requestAdapter()).requestDevice();\
         const dst=d.createBuffer({size:80000,usage:0xc}),read=d.createBuffer({size:16,usage:9});\
         d.queue.writeBuffer(dst,0,new Uint32Array([1,1,1,1]));\
         d.queue.writeBuffer(dst,0,new Uint32Array(20000).fill(2));\
         d.queue.writeBuffer(dst,4,new Uint32Array([3]));\
         const e=d.createCommandEncoder();e.copyBufferToBuffer(dst,0,read,0,16);d.queue.submit([e.finish()]);\
         await read.mapAsync(1);out.push(new Uint32Array(read.getMappedRange()).join(''));read.unmap();\
         const mapped=d.createBuffer({size:16,usage:9});d.queue.writeBuffer(mapped,0,new Uint32Array([5,6,7,8]));\
         await mapped.mapAsync(1);out.push(new Uint32Array(mapped.getMappedRange()).join(''));\
         d.pushErrorScope('validation');const gone=d.createBuffer({size:16,usage:8});\
         d.queue.writeBuffer(gone,0,new Uint32Array(4));gone.destroy();out.push(String(await d.popErrorScope()));\
         d.pushErrorScope('validation');d.queue.writeBuffer(d.createBuffer({size:16,usage:4}),0,new Uint32Array(4));\
         out.push((await d.popErrorScope())?.constructor.name);\
         for(const v of [7,8,9]){d.queue.writeBuffer(dst,0,new Uint32Array([v,v,v,v]));\
           const e=d.createCommandEncoder();e.copyBufferToBuffer(dst,0,read,0,16);d.queue.submit([e.finish()]);\
           await d.queue.onSubmittedWorkDone();await read.mapAsync(1);out.push(new Uint32Array(read.getMappedRange())[2]);read.unmap();}",
    );
    // The last three reuse staging buffers the GPU finished with.
    assert_eq!(seen, "2322, 5678, null, GPUValidationError, 7, 8, 9");
}

#[test]
fn refused_requests_reject_as_the_spec_says_and_the_cap_is_four() {
    let Some(mut page) = page() else { return };
    let seen = run(
        &mut page,
        "const name=p=>p.then(()=>'ok',e=>e.name);\
         const a=await gpu.requestAdapter();\
         out.push(await name(a.requestDevice({requiredFeatures:['no-such-feature']})));\
         const lacked=['texture-compression-bc','texture-compression-etc2','texture-compression-astc',\
           'timestamp-query','shader-f16','subgroups','clip-distances'].find(f=>!a.features.has(f));\
         out.push(lacked?await name(a.requestDevice({requiredFeatures:[lacked]})):'TypeError');\
         out.push(await name(a.requestDevice({requiredLimits:{maxBindGroups:1e6}})));\
         out.push(await name(a.requestDevice({requiredLimits:{noSuchLimit:1}})));\
         out.push(await name(a.requestDevice({requiredLimits:{maxBindGroups:-1}})));\
         globalThis.keep=[];\
         out.push(await a.requestDevice().then(d=>(keep.push(d),'ok'),e=>e.name));\
         out.push(await name(a.requestDevice()));\
         for(let i=0;i<3;i++)keep.push(await (await gpu.requestAdapter()).requestDevice());\
         out.push(await name((await gpu.requestAdapter()).requestDevice()));",
    );
    assert_eq!(
        seen,
        "TypeError, TypeError, OperationError, OperationError, TypeError, ok, OperationError, OperationError"
    );
    assert_eq!(page.webgpu_devices(), 4);
}

/// A device asked for every limit the adapter reports gets each, and one pipeline uses them
/// together: the counts, the last group, the highest binding, dynamic offsets at their
/// alignment, workgroup size and storage, vertex and inter-stage counts, color attachments and
/// each texture dimension's far end.
#[test]
fn every_reported_limit_is_granted_and_used_at_its_value() {
    let Some(mut page) = page() else { return };
    let seen = run(&mut page, include_str!("webgpu_limits.js"));
    assert_eq!(
        seen,
        "same, bindings, 77, storage textures, workgroups, render, 9, 9, 9, 9, no error"
    );
}

/// Occlusion queries count only samples that pass, a render bundle replays in two passes, and
/// direct, indirect and indexed-indirect work reads its arguments at their offsets.
#[test]
fn occlusion_bundles_compute_and_indirect_work_leave_their_results() {
    let Some(mut page) = page() else { return };
    let seen = run(&mut page, include_str!("webgpu_passes.js"));
    assert_eq!(
        seen,
        "occlusion true true, bundle 0/255/0/255 0/255/0/255, compute 20 94, \
         indirect 255/0/0/255 0/0/255/255, no error"
    );
}

/// Refused WebGPU has no adapter, or an adapter whose devices fail; lifting the refusal
/// restores both.
#[test]
fn refused_webgpu_has_no_adapter_or_devices_that_fail() {
    use crate::webgpu::Refusal;
    let Some(mut page) = page() else { return };
    page.refuse_webgpu(Some(Refusal::Adapter));
    let none = run(&mut page, "out.push(String(await gpu.requestAdapter()));");
    page.refuse_webgpu(Some(Refusal::Device));
    let failed = run(
        &mut page,
        "const a=await gpu.requestAdapter();out.push(a!==null);\
         try{await a.requestDevice();out.push('opened')}catch(e){out.push(e.name,e.message)}",
    );
    page.refuse_webgpu(None);
    let opened = run(
        &mut page,
        "const d=await (await gpu.requestAdapter()).requestDevice();out.push(d.limits.maxBindGroups>=4);d.destroy();",
    );
    assert_eq!(none, "null");
    assert_eq!(
        failed,
        "true, OperationError, the test run refuses WebGPU (refuseWebGPU)"
    );
    assert_eq!(opened, "true");
}

/// Pass timestamps resolve in nanoseconds, in order, at any 256-byte offset, and agree with
/// the wall time of the work they bracket.
#[test]
fn pass_timestamps_resolve_to_nanoseconds_around_the_work() {
    let Some(mut page) = page() else { return };
    let seen = run(&mut page, include_str!("webgpu_timestamps.js"));
    let expected = if on_metal() {
        "no timestamp-query"
    } else {
        "ordered true, compute within wall true, no error"
    };
    assert_eq!(seen, expected);
}

/// Metal lists no `timestamp-query`: its resolves can race the passes' writes.
fn on_metal() -> bool {
    crate::webgpu::adapter::published()
        .ok()
        .flatten()
        .is_some_and(|p| p.adapter.get_info().backend == wgpu::Backend::Metal)
}

/// Where ticks are not nanoseconds, resolve targets hold a COPY_DST of ours; the page's writes
/// still answer to the usage it declared.
#[test]
fn a_resolve_target_takes_only_the_writes_its_declared_usage_allows() {
    let Some(mut page) = page() else { return };
    // Some GPUs (Intel and AMD Macs) have no pass timestamps at all.
    if !crate::webgpu::adapter::published()
        .ok()
        .flatten()
        .is_some_and(|p| {
            p.adapter
                .features()
                .contains(wgpu::Features::TIMESTAMP_QUERY)
        })
    {
        return;
    }
    crate::webgpu::timestamps::TEST_PERIOD.set(Some(52.083_332));
    crate::webgpu::names::TEST_METAL_TIMESTAMPS.set(true);
    let seen = run(
        &mut page,
        "const a=await gpu.requestAdapter();\
         if(a.features.has('timestamp-query')){\
         const d=await a.requestDevice({requiredFeatures:['timestamp-query']});const U=GPUBufferUsage;\
         const src=d.createBuffer({size:16,usage:U.COPY_SRC});\
         const only=d.createBuffer({size:16,usage:U.QUERY_RESOLVE});\
         const both=d.createBuffer({size:16,usage:U.QUERY_RESOLVE|U.COPY_DST});\
         out.push(only.usage===U.QUERY_RESOLVE);\
         const copy=async b=>{d.pushErrorScope('validation');const e=d.createCommandEncoder();\
           e.copyBufferToBuffer(src,0,b,0,16);d.queue.submit([e.finish()]);\
           const r=await d.popErrorScope();return r?r.message:'none'};\
         out.push(await copy(only));\
         d.pushErrorScope('validation');d.queue.writeBuffer(only,0,new Uint8Array(16));\
         out.push((await d.popErrorScope())!==null);\
         d.pushErrorScope('validation');const e=d.createCommandEncoder();e.clearBuffer(only);\
         d.queue.submit([e.finish()]);out.push((await d.popErrorScope())!==null);\
         out.push(await copy(both));d.destroy()}else out.push('no timestamp-query');",
    );
    crate::webgpu::timestamps::TEST_PERIOD.set(None);
    crate::webgpu::names::TEST_METAL_TIMESTAMPS.set(false);
    assert_eq!(
        seen,
        "true, copyBufferToBuffer: the destination buffer's usage lacks COPY_DST, true, true, none"
    );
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
        "globalThis.d=await (await gpu.requestAdapter()).requestDevice();\
         globalThis.lost=d.lost.then(info=>info.reason+': '+info.message);",
    );
    assert_eq!(page.webgpu_devices(), 1);
    let answer = page.lose_gpu_canvases(None).unwrap();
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
fn a_frame_crosses_at_its_task_end_and_decodes_natively() {
    let Some(mut page) = page() else { return };
    let seen = run(
        &mut page,
        &format!(
            "{SCENE}const e=d.createCommandEncoder();const p=e.beginRenderPass({{colorAttachments:[{{view:target,loadOp:'clear',storeOp:'store'}}]}});\
             p.setPipeline(pipeline);p.setVertexBuffer(0,buffer);p.setIndexBuffer(buffer,'uint16');p.drawIndexed(3);p.end();\
             d.queue.writeBuffer(buffer,0,new Float32Array(4));d.queue.submit([e.finish()]);\
             await 0;out.push(raw.stream(d).length>0);globalThis.dev=d;"
        ),
    );
    assert_eq!(
        seen, "true",
        "a submit waits for the task's end, awaits included"
    );
    // The task that filled the stream sent it as it ended, and native decoded it.
    assert_eq!(
        js(
            &page,
            "String(__lingxiaWebGPUTest.raw.stream(dev).length+' '+(__lingxiaGpuDecodeNanos()>0))"
        ),
        "0 true"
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

/// A garbage pipeline cache file is a miss: the device still opens and draws, and the file goes.
#[test]
fn a_garbage_pipeline_cache_file_still_opens_and_draws() {
    let Some(mut page) = page() else { return };
    let dir = std::env::temp_dir().join(format!(
        "lingxia-view-pipelines-page-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    crate::webgpu::pipeline_cache::set_pipeline_cache_dir(dir.clone());
    page.set_package_base(Some("lx://garbage-app/".into()))
        .unwrap();
    let info = crate::webgpu::adapter::publish_for_tests()
        .unwrap()
        .adapter
        .get_info();
    let planted = wgpu::util::pipeline_cache_key(&info).map(|key| {
        let file = crate::webgpu::pipeline_cache::file_name(&key, Some("lx://garbage-app/"));
        std::fs::write(dir.join(&file), b"not a pipeline cache").unwrap();
        dir.join(file)
    });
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
         await read.mapAsync(1);out.push([...new Uint8Array(read.getMappedRange(0,4))].join('/'));",
    );
    assert_eq!(seen, "255/128/0/255");
    if let Some(planted) = planted {
        let left = std::fs::read(&planted).unwrap_or_default();
        assert_ne!(
            left, b"not a pipeline cache",
            "the garbage file was dropped or replaced"
        );
    }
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

/// A configuration the device refuses replaces the last one: the next texture is invalid rather
/// than drawn with the old configuration, and a valid configuration draws again.
#[test]
fn a_refused_configuration_leaves_no_old_one_to_draw_with() {
    let Some(mut page) = page() else { return };
    let seen = run(
        &mut page,
        "const d=await (await gpu.requestAdapter()).requestDevice();\
         const context=new OffscreenCanvas(4,4).getContext('webgpu');\
         const draw=async()=>{d.pushErrorScope('validation');const e=d.createCommandEncoder();\
           e.beginRenderPass({colorAttachments:[{view:context.getCurrentTexture().createView(),loadOp:'clear',storeOp:'store'}]}).end();\
           d.queue.submit([e.finish()]);const r=await d.popErrorScope();return r?r.constructor.name:'drawn'};\
         context.configure({device:d,format:'rgba8unorm'});out.push(await draw());\
         d.pushErrorScope('validation');context.configure({device:d,format:'bgra8unorm',viewFormats:['rgba8unorm']});\
         out.push((await d.popErrorScope())?.constructor.name,context.getConfiguration().format,await draw());\
         context.configure({device:d,format:'rgba8unorm'});out.push(await draw());",
    );
    assert_eq!(
        seen,
        "drawn, GPUValidationError, bgra8unorm, GPUValidationError, drawn"
    );
}

#[test]
fn a_presented_canvas_rejects_old_views_and_late_submissions() {
    let Some(mut page) = page() else { return };
    let seen = run(
        &mut page,
        r#"
        const d = await (await gpu.requestAdapter()).requestDevice();
        const ctx = new OffscreenCanvas(4,4).getContext('webgpu');
        ctx.configure({device:d, format:'rgba8unorm'});
        const record = view => {
            const e = d.createCommandEncoder();
            e.beginRenderPass({colorAttachments:[{view,loadOp:'clear',storeOp:'store'}]}).end();
            return e.finish();
        };
        const view = ctx.getCurrentTexture().createView();
        const late = record(view);
        d.queue.submit([record(view)]);
        await d.queue.onSubmittedWorkDone();
        for (const make of [()=>late, ()=>record(view), ()=>record(ctx.getCurrentTexture().createView())]) {
            d.pushErrorScope('validation');
            d.queue.submit([make()]);
            out.push((await d.popErrorScope())?.constructor.name ?? 'drawn');
        }
    "#,
    );
    assert_eq!(seen, "GPUValidationError, GPUValidationError, drawn");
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
        let answer = page.lose_gpu_canvases(None).unwrap();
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

/// A scope hands back its first error, whether the executor or wgpu found it.
#[test]
fn a_scope_pops_its_first_error() {
    let Some(mut page) = page() else { return };
    let seen = run(
        &mut page,
        "const d=await (await gpu.requestAdapter()).requestDevice();const o=await (await gpu.requestAdapter()).requestDevice();\
         const other=o.createBuffer({size:16,usage:8});const bad=()=>d.createBuffer({size:16,usage:1|128});\
         const foreign=()=>d.queue.writeBuffer(other,0,new Uint32Array(4));\
         const first=e=>/another device/.test(e?.message??'')?'executor':e?'wgpu':'none';\
         d.pushErrorScope('validation');foreign();bad();out.push(first(await d.popErrorScope()));\
         d.pushErrorScope('validation');bad();foreign();out.push(first(await d.popErrorScope()));\
         d.pushErrorScope('validation');d.pushErrorScope('out-of-memory');bad();foreign();\
         out.push(first(await d.popErrorScope()),first(await d.popErrorScope()));\
         o.destroy();d.destroy();",
    );
    assert_eq!(seen, "executor, wgpu, none, wgpu");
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

/// Async pipelines build off the page thread; each lands before its promise settles and draws.
#[test]
fn async_pipelines_land_before_they_settle_and_draw() {
    let Some(mut page) = page() else { return };
    let seen = run(
        &mut page,
        "const d=await (await gpu.requestAdapter()).requestDevice();\
         const module=d.createShaderModule({code:'@vertex fn v(@builtin(vertex_index) i:u32)->@builtin(position) vec4f{var p=array(vec2f(-1,-1),vec2f(3,-1),vec2f(-1,3));return vec4f(p[i],0,1);}\\n@fragment fn f()->@location(0) vec4f{return vec4f(1,0.5,0,1);}\\n@compute @workgroup_size(1) fn c(){}'});\
         d.pushErrorScope('validation');\
         const [pipeline,compute]=await Promise.all([\
           d.createRenderPipelineAsync({layout:'auto',vertex:{module},fragment:{module,targets:[{format:'rgba8unorm'}]}}),\
           d.createComputePipelineAsync({layout:'auto',compute:{module}})]);\
         out.push(pipeline.constructor.name,compute.constructor.name);\
         const target=d.createTexture({size:[4,4],format:'rgba8unorm',usage:16|1});\
         const read=d.createBuffer({size:256*4,usage:1|8});\
         const e=d.createCommandEncoder();const p=e.beginRenderPass({colorAttachments:[{view:target.createView(),loadOp:'clear',storeOp:'store',clearValue:[0,0,1,1]}]});\
         p.setPipeline(pipeline);p.draw(3);p.end();\
         const c=e.beginComputePass();c.setPipeline(compute);c.dispatchWorkgroups(1);c.end();\
         e.copyTextureToBuffer({texture:target},{buffer:read,bytesPerRow:256},[4,4]);d.queue.submit([e.finish()]);\
         out.push(String(await d.popErrorScope()));\
         await read.mapAsync(1);out.push([...new Uint8Array(read.getMappedRange(0,4))].join('/'));",
    );
    assert_eq!(
        seen,
        "GPURenderPipeline, GPUComputePipeline, null, 255/128/0/255"
    );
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

/// The crossing benchmark of plan §2.6 on this machine's engine, the bench page's scenes run as
/// page tasks and decoded natively with no GPU work: 500 draws of 8 calls, and two depth passes
/// of a few calls with a submit each (the three-triangle trace's shape). Encode is JS alone; the
/// crossings submits make inside a frame count as crossing.
/// `cargo test -p lingxia-view --features gpu,audio --release --lib -- --ignored webgpu_crossing_bench --nocapture`
#[test]
#[ignore = "a benchmark: run it alone, in release"]
fn webgpu_crossing_bench() {
    crossing_bench(&["synthetic-500", "two-pass"], true);
}

/// The crossing benchmark's 500 draws run on the GPU: `decodeMedianMs` is then native decode and
/// execution together, what a page's flush costs on the page thread.
/// `cargo test -p lingxia-view --features gpu,audio --release --lib -- --ignored webgpu_execute_bench --nocapture`
#[test]
#[ignore = "a benchmark: run it alone, in release"]
fn webgpu_execute_bench() {
    crossing_bench(&["synthetic-500"], false);
}

fn crossing_bench(scenes: &[&str], decode_only: bool) {
    let Some(mut page) = page() else { return };
    let shader = "struct U{m:vec4f}@group(0)@binding(0)var<uniform>a:U;@group(1)@binding(0)var<uniform>b:U;\
        @vertex fn vs(@location(0)p:vec3f,@location(1)n:vec3f)->@builtin(position)vec4f{return vec4f(p+n*0.0,1.0)+(a.m+b.m)*0.0;}\
        @fragment fn fs()->@location(0)vec4f{return vec4f(1.0);}";
    run(
        &mut page,
        &("const d=await (await gpu.requestAdapter()).requestDevice();const raw=__lingxiaWebGPUTest.raw;raw.decodeOnly(d,DECODE_ONLY);\
         const buffer=(size,usage)=>raw.create(d,'createBuffer',{size,usage});\
         const uniforms=buffer(500*256,0x48),vertices=buffer(4096,0x28),normals=buffer(4096,0x28),indices=buffer(1024,0x18);\
         const layout=raw.create(d,'createBindGroupLayout',{entries:[{binding:0,visibility:3,buffer:{}}]});\
         const groups=[0,1].map(()=>raw.create(d,'createBindGroup',{layout,entries:[{binding:0,resource:{buffer:uniforms,size:256}}]}));\
         const module=raw.create(d,'createShaderModule',{code:SHADER});\
         const pipeline=raw.create(d,'createRenderPipeline',0,{layout:raw.create(d,'createPipelineLayout',{bindGroupLayouts:[layout,layout]}),vertex:{module,buffers:[{arrayStride:12,attributes:[{format:'float32x3',offset:0,shaderLocation:0}]},{arrayStride:12,attributes:[{format:'float32x3',offset:0,shaderLocation:1}]}]},fragment:{module,targets:[{format:'bgra8unorm'}]}});\
         const view=raw.create(d,'createView',raw.create(d,'createTexture',{size:[64,64],format:'bgra8unorm',usage:0x10}),{});\
         const depth=raw.create(d,'createView',raw.create(d,'createTexture',{size:[64,64],format:'depth24plus',usage:0x10}),{});\
         raw.flush(d);\
         const pass={colorAttachments:[{view,loadOp:'clear',storeOp:'store',clearValue:{r:0,g:0,b:0,a:1}}]};\
         const deep=(load)=>({label:'',colorAttachments:[{view,clearValue:{r:0,g:0,b:0,a:1},loadOp:load,storeOp:'store'}],depthStencilAttachment:{view:depth,depthLoadOp:load,depthStoreOp:'store',depthClearValue:1,depthReadOnly:false,stencilClearValue:0,stencilReadOnly:false},maxDrawCount:50000000});\
         const passes=[deep('clear'),deep('load')],a=new Uint8Array(128),b=new Uint8Array(80);\
         const data=new Float32Array(16),list=[null],N=600;\
         const scenes={'synthetic-500'(){const e=d.createCommandEncoder();const p=e.beginRenderPass(pass);\
           for(let i=0;i<500;i++){p.setPipeline(pipeline);p.setBindGroup(0,groups[0]);p.setBindGroup(1,groups[1]);p.setVertexBuffer(0,vertices);p.setVertexBuffer(1,normals);p.setIndexBuffer(indices,'uint16');p.drawIndexed(36);data[0]=i;d.queue.writeBuffer(uniforms,i*256,data);}\
           p.end();list[0]=e.finish();d.queue.submit(list);},\
          'two-pass'(){for(const desc of passes){const e=d.createCommandEncoder();const p=e.beginRenderPass(desc);d.queue.writeBuffer(uniforms,0,a);d.queue.writeBuffer(uniforms,256,b);\
           p.setPipeline(pipeline);p.setBindGroup(0,groups[0]);p.setBindGroup(1,groups[1]);p.setVertexBuffer(0,vertices);p.setVertexBuffer(1,normals);p.draw(3);p.end();list[0]=e.finish();d.queue.submit(list);}}};\
         const q=(a,f)=>{const s=Float64Array.from(a).sort();return s[Math.min(s.length-1,Math.floor(f*s.length))]};const r=x=>Math.round(x*1000)/1000;\
         globalThis.bench={start(name){this.name=name;this.encode=new Float64Array(N);this.cross=new Float64Array(N);this.decode=new Float64Array(N);this.total=new Float64Array(N);this.calls=new Float64Array(N);this.flushes=new Float64Array(N);raw.count(d,true);},\
          frame(n){const at=n-60;if(at===0)this.heap0=raw.heap();raw.counters(d);\
           const t0=performance.now();scenes[this.name]();const t1=performance.now();const c=raw.counters(d);raw.flush(d);const t2=performance.now();const l=raw.counters(d);\
           if(at>=0){this.encode[at]=t1-t0-c.flushMs;this.cross[at]=c.crossMs+l.crossMs;this.total[at]=t2-t0;this.decode[at]=c.decodeMs+l.decodeMs;this.calls[at]=c.commands+l.commands;this.flushes[at]=c.flushes+l.flushes;}},\
          result(){const h=raw.heap();const enc=q(this.encode,.5),cr=q(this.cross,.5),tot=q(this.total,.5),per=q(this.calls,.5);\
           return JSON.stringify({scene:this.name,engine:h.engine,callsPerFrame:per,flushesPerFrame:q(this.flushes,.5),encodeMedianMs:r(enc),crossMedianMs:r(cr),decodeMedianMs:r(q(this.decode,.5)),frameJsMedianMs:r(tot),frameJsP95Ms:r(q(this.total,.95)),bindingMedianMs:r(enc+cr),usPerCall:r(enc*1000/per),heapSource:h.source,heapGrowthBytes:h.bytes-this.heap0.bytes});}};\
         d.pushErrorScope('validation');scenes['synthetic-500']();raw.flush(d);raw.poll();const error=await d.popErrorScope();if(error)throw new Error(error.message);")
            .replace("DECODE_ONLY", &decode_only.to_string())
            .replace("SHADER", &format!("{shader:?}")),
    );
    for scene in scenes {
        page.eval(&format!("bench.start('{scene}')")).unwrap();
        for n in 0..660 {
            page.eval(&format!("bench.frame({n})")).unwrap();
            if !decode_only {
                page.eval("__lingxiaWebGPUTest.raw.poll()").unwrap();
            }
        }
        println!("VIEW_WEBGPU_BENCH {}", js(&page, "bench.result()"));
    }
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

/// Reads `texture` (rgba8unorm or bgra8unorm, `w` × 1) back as bytes after the copies above it.
const READ_ROW: &str = "const readRow=async(d,texture,w)=>{const b=d.createBuffer({size:256,usage:1|8});\
     const e=d.createCommandEncoder();e.copyTextureToBuffer({texture},{buffer:b,bytesPerRow:256},[w,1]);d.queue.submit([e.finish()]);\
     await b.mapAsync(1);const bytes=[...new Uint8Array(b.getMappedRange(0,w*4))].join('/');b.unmap();return bytes;};";

/// An `ImageData`'s straight pixels upload losslessly, and premultiply and swizzle only when the
/// copy asks; closing the bitmap right after the copy keeps what it copied.
#[test]
fn an_image_bitmap_copies_into_a_texture_straight_or_premultiplied() {
    let Some(mut page) = page() else { return };
    let seen = run(
        &mut page,
        &format!(
            "{READ_ROW}const d=await (await gpu.requestAdapter()).requestDevice();\
             const bitmap=await createImageBitmap(new ImageData(new Uint8ClampedArray([255,0,0,128,0,0,255,255]),2,1));\
             const straight=d.createTexture({{size:[2,1],format:'rgba8unorm',usage:1|2|16}});\
             d.queue.copyExternalImageToTexture({{source:bitmap}},{{texture:straight}},[2,1]);\
             const swizzled=d.createTexture({{size:[2,1],format:'bgra8unorm',usage:1|2|16}});\
             d.queue.copyExternalImageToTexture({{source:bitmap}},{{texture:swizzled,premultipliedAlpha:true}},[2,1]);\
             bitmap.close();\
             out.push(await readRow(d,straight,2),await readRow(d,swizzled,2));"
        ),
    );
    assert_eq!(seen, "255/0/0/128/0/0/255/255, 0/0/128/128/255/0/0/255");
}

/// The loaders' path for an embedded image: a Blob made an object URL, fetched back, decoded off
/// the page's thread and resolved as a task of the page, then flipped on upload.
#[test]
fn a_blob_from_an_object_url_decodes_and_uploads_flipped() {
    let Some(mut page) = page() else { return };
    // Two rows: red over blue.
    let mut png = Vec::new();
    image::RgbaImage::from_raw(1, 2, vec![255, 0, 0, 255, 0, 0, 255, 255])
        .unwrap()
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let bytes = png.iter().map(u8::to_string).collect::<Vec<_>>().join(",");
    page.eval(&format!(
        "globalThis.out=[];(async()=>{{const gpu=__lingxiaWebGPUTest.gpu;{READ_ROW}\
         const url=URL.createObjectURL(new Blob([new Uint8Array([{bytes}])],{{type:'image/png'}}));\
         const bitmap=await createImageBitmap(await (await fetch(url)).blob(),{{imageOrientation:'flipY'}});\
         out.push(bitmap.width+'x'+bitmap.height);\
         const d=await (await gpu.requestAdapter()).requestDevice();\
         const t=d.createTexture({{size:[1,1],format:'rgba8unorm',usage:1|2|16}});\
         d.queue.copyExternalImageToTexture({{source:bitmap,origin:[0,1]}},{{texture:t}},[1,1]);\
         out.push(await readRow(d,t,1));}})().catch(e=>out.push('threw '+e.name+': '+e.message)).finally(()=>out.push('done'))"
    ))
    .unwrap();
    for _ in 0..2000 {
        while page.take_yield() {
            page.run_yields().unwrap();
        }
        // The host's part: each decode runs and comes back as a task of the page.
        for decode in page.take_bitmap_decodes() {
            let job = decode.job;
            let decoded = decode.run();
            page.bitmap_decoded(job, decoded).unwrap();
        }
        page.eval("__lingxiaWebGPUTest.raw.poll()").unwrap();
        if js(&page, "String(out.at(-1)==='done')") == "true" {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    // Flipped, the bitmap's second row is the image's first: red.
    assert_eq!(js(&page, "out.slice(0,-1).join(', ')"), "1x2, 255/0/0/255");
    assert_eq!(page.image_bitmap_bytes(), 8);
}

/// On a hidden page, with no timer and no poll from the page: the device's poller thread waits
/// on its work and wakes the page, which settles `mapAsync` and `onSubmittedWorkDone`.
#[test]
fn a_hidden_page_settles_map_async_on_its_devices_poller() {
    let Some(mut page) = page() else { return };
    page.set_timers_hidden(true);
    page.eval(
        "globalThis.out=[];(async()=>{const gpu=__lingxiaWebGPUTest.gpu;\
         const d=await (await gpu.requestAdapter()).requestDevice();out.push('device');\
         const src=d.createBuffer({size:16,usage:0xc}),read=d.createBuffer({size:16,usage:9});\
         d.queue.writeBuffer(src,0,new Uint32Array([7,7,7,7]));\
         const e=d.createCommandEncoder();e.copyBufferToBuffer(src,0,read,0,16);d.queue.submit([e.finish()]);\
         await d.queue.onSubmittedWorkDone();out.push('worked');await read.mapAsync(1);\
         out.push(new Uint32Array(read.getMappedRange())[0]);})().catch(e=>out.push(e.message)).finally(()=>out.push('done'))",
    )
    .unwrap();
    let mut wakes = 0;
    for _ in 0..500 {
        while page.take_yield() {
            page.run_yields().unwrap();
        }
        page.run_standard_timers().unwrap();
        // As the host's poller thread: wait on the device's work, wake the page, again while it waits.
        for poller in page.take_gpu_pollers() {
            for _ in 0..100 {
                assert!(poller.wait(), "the device lives");
                wakes += 1;
                let (waits, _) = page.webgpu_wake(poller.id).unwrap();
                if !waits {
                    break;
                }
            }
        }
        if js(&page, "String(out.at(-1)==='done')") == "true" {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert_eq!(js(&page, "out.join()"), "device,worked,7,done");
    assert!(wakes >= 1, "settled through the poller");
}

#[test]
fn unconfigure_releases_offscreen_slots_and_frame_history() {
    let Some(mut page) = page() else { return };
    let scope = page.renderer.videos.scope();
    let seen = run(
        &mut page,
        r#"
        const device = await (await gpu.requestAdapter()).requestDevice();
        const context = new OffscreenCanvas(8,8).getContext('webgpu');
        for (let i = 0; i < 4; i++) {
            context.configure({device,format:'rgba8unorm'});
            context.getCurrentTexture();
            __lingxiaGpuTaskEnd();
            context.unconfigure();
        }
        await device.queue.onSubmittedWorkDone();
        out.push('done');
        "#,
    );
    assert_eq!(seen, "done");
    let stats =
        crate::session::webgpu::webgpu_stats(scope, std::time::Duration::from_secs(5)).unwrap();
    assert!(stats["canvases"].as_array().unwrap().is_empty());
    assert!(crate::webgpu::ring::existing(&crate::webgpu::ring::key(scope, -1)).is_none());
}

/// `page frame`'s WebGPU entry: absent until a device opens, then its devices, the bytes their
/// buffers and textures hold, losses heard, and each canvas's presents.
#[test]
fn webgpu_stats_count_devices_bytes_losses_and_presents() {
    let Some(mut page) = page() else { return };
    let scope = page.renderer.videos.scope();
    let window = std::time::Duration::from_secs(5);
    assert_eq!(crate::session::webgpu::webgpu_stats(scope, window), None);
    let seen = run(
        &mut page,
        "globalThis.d=await (await gpu.requestAdapter()).requestDevice();\
         globalThis.kept=[d.createBuffer({size:256,usage:0x08}),d.createTexture({size:[4,4],format:'rgba8unorm',usage:0x10,mipLevelCount:2})];\
         const context=new OffscreenCanvas(8,8).getContext('webgpu');context.configure({device:d,format:'bgra8unorm'});\
         for(let i=0;i<2;i++){const e=d.createCommandEncoder();e.beginRenderPass({colorAttachments:[{view:context.getCurrentTexture().createView(),loadOp:'clear',storeOp:'store'}]}).end();d.queue.submit([e.finish()]);__lingxiaGpuTaskEnd();}\
         await d.queue.onSubmittedWorkDone();out.push(1)",
    );
    assert_eq!(seen, "1");
    let stats = crate::session::webgpu::webgpu_stats(scope, window).unwrap();
    assert_eq!(stats["devices"], 1);
    assert_eq!(stats["lostTotal"], 0);
    // 256 + 4x4 and 2x2 RGBA8 mips; the canvas slots are the ring's, not the page's.
    assert_eq!(stats["allocatedBytes"], 256 + 64 + 16);
    assert_eq!(stats["canvases"].as_array().unwrap().len(), 1);
    assert_eq!(stats["canvases"][0]["frames"], 2);
    assert_eq!(page.lose_gpu_canvases(None).unwrap()["devices"], 1);
    let stats = crate::session::webgpu::webgpu_stats(scope, window).unwrap();
    assert_eq!(
        (stats["devices"].clone(), stats["lostTotal"].clone()),
        (0.into(), 1.into())
    );
    assert_eq!(stats["allocatedBytes"], 0);
    run(
        &mut page,
        "(await (await gpu.requestAdapter()).requestDevice()).destroy();out.push(1)",
    );
    let stats = crate::session::webgpu::webgpu_stats(scope, window).unwrap();
    assert_eq!(stats["lostTotal"], 1, "a destroy() is not a loss");
    drop(page);
    assert_eq!(
        crate::session::webgpu::webgpu_stats(scope, window),
        None,
        "gone with the page"
    );
}
