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
        "const d=await (await gpu.requestAdapter()).requestDevice();const raw=__lingxiaWebGPUTest.raw;raw.decodeOnly?.(d,true);\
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
         const total=new Float64Array(N),encode=new Float64Array(N),cross=new Float64Array(N),decode=new Float64Array(N);let heap0;\
         globalThis.bench={frame(n){const at=n-60;if(at===0)heap0=raw.heap();\
           const t0=performance.now();const e=d.createCommandEncoder();const p=e.beginRenderPass(pass);\
           for(let i=0;i<500;i++){p.setPipeline(pipeline);p.setBindGroup(0,groups[0]);p.setBindGroup(1,groups[1]);p.setVertexBuffer(0,vertices);p.setVertexBuffer(1,normals);p.setIndexBuffer(indices,'uint16');p.drawIndexed(36);data[0]=i;d.queue.writeBuffer(uniforms,i*256,data);}\
           p.end();list[0]=e.finish();const t1=performance.now();d.queue.submit(list);const t2=performance.now();\
           if(at>=0){encode[at]=t1-t0;cross[at]=t2-t1;total[at]=t2-t0;decode[at]=raw.decodeNanos()/1e6;}},\
          result(){const q=(a,f)=>{const s=Float64Array.from(a).sort();return Math.round(s[Math.min(s.length-1,Math.floor(f*s.length))]*1000)/1000};const h=raw.heap();\
           return JSON.stringify({engine:h.engine,medianMs:q(total,.5),p95Ms:q(total,.95),encodeMedianMs:q(encode,.5),crossMedianMs:q(cross,.5),decodeMedianMs:q(decode,.5),heapSource:h.source,heapGrowthBytes:h.bytes-heap0.bytes});}};",
    );
    for n in 0..660 {
        page.eval(&format!("bench.frame({n})")).unwrap();
    }
    println!("VIEW_WEBGPU_BENCH {}", js(&page, "bench.result()"));
}
