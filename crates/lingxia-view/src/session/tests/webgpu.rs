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
    for _ in 0..100 {
        while page.take_yield() {
            page.run_yields().unwrap();
        }
        if js(page, "String(out.at(-1)==='done')") == "true" {
            break;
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
