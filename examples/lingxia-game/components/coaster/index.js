// Boot and the frame loop, from the original main.js, on a View <canvas context="webgpu">: one view per
// WebGPU context, drawing the page's Coaster, which outlives contexts (mode, time of day, sound, the train).
import * as THREE from 'three/webgpu';
import { createRenderer } from './render/renderer.js';
import { createSky } from './render/sky.js';
import { createLighting } from './render/lighting.js';
import { createPost } from './render/post.js';
import { timeOfDay } from './render/tod.js';
import { buildTrack } from './track/curve.js';
import { createRide } from './ride/physics.js';
import { createWorld } from './world.js';
import { createPOV } from './camera/pov.js';
import { createViews } from './camera/views.js';
import { createDirector } from './camera/director.js';
import { createSound } from './audio/live.js';
import { G, MOVING, MOVING_SMALL, PACE, QUALITY } from './core/gpu.js';
import { buildCloudNoise, buildNoiseTexture } from './core/textures.js';
import { batchStatic, bundleStatic } from './core/batch.js';
import { clamp, damp, deg } from './core/math.js';

// A frame's JS that leaves room for the rest of a 60 Hz frame, and how many ride frames are timed against it.
const JS_BUDGET = 11, PROBE_FRAMES = 60;

/** The game: survives contexts. */
export class Coaster {
  /** title | ride | cinema */
  mode = 'title';
  /** Time of day: 0 early afternoon, 1 golden hour. */
  h = 0;
  muted = false;
  /** Made by the first onContext, before any await, so the AudioContext is the page's. */
  sound = null;
  /** The ride's state when the last view closed, to resume there. */
  rideState = null;
  look = null;
  /** The last build's tasks: `{ label, ms }`. */
  timings = [];

  /** First statement of onContext: `make` runs there, synchronously, once per page. */
  wake(make) {
    this.sound ??= createSound(make());
  }
}

/**
 * Runs `fn` as a task of its own, after a `scheduler.yield()`, and records how long it took: View
 * caps one task (20 s while `onContext` is pending), and a page task over 1 s warns.
 */
async function stage(timings, label, fn) {
  await scheduler.yield();
  const t = performance.now();
  const out = await fn();
  const ms = performance.now() - t;
  timings.push({ label, ms: Math.round(ms) });
  console.log(`[stage] ${label} ${ms.toFixed(0)} ms`);
  return out;
}

/**
 * Builds a view on `event.canvas`. `hooks`: `progress(step, fraction)` with a step key,
 * `hud({ speed, height, lap })`, `say(key)`, `lap()` once per finished lap. Resolves once the first
 * frames are drawn.
 */
export async function openCoaster({ canvas, width, height, scale, signal }, game, hooks) {
  const t0 = performance.now();
  const timings = game.timings = [];
  hooks.progress('gates', 0.03);
  const renderer = await createRenderer({ canvas });
  // A lost device ends this build: the replacement starts over.
  const step = (label, fn) => {
    if (signal.aborted) throw signal.reason;
    return stage(timings, label, fn);
  };
  const scene = new THREE.Scene();
  const camera = new THREE.PerspectiveCamera(76, 16 / 9, 0.12, 12000);
  for (const layer of [1, 2, MOVING, MOVING_SMALL]) camera.layers.enable(layer);
  scene.add(camera);

  await buildCloudNoise(step, renderer.backend.device);
  await buildNoiseTexture(step, renderer.backend.device);
  const sky = await step('sky', () => createSky({ renderer, scene }));
  const lighting = await step('lighting', () => createLighting({ scene, camera, renderer }));
  // a replacement context keeps the pace this device was found to need
  if (PACE.lean) lighting.lean();
  const tod = timeOfDay(clamp(game.h, 0, 1));
  let bundles = null;
  const applyTime = (h) => {
    timeOfDay(h, tod);
    G.sunDir.value.copy(tod.sunDir);
    G.sunColor.value.copy(tod.sunColor);
    G.lamps.value = tod.lamps;
    sky.apply(tod);
    lighting.apply(tod);
    bundles?.refresh();
  };
  await step('first light', () => applyTime(tod.h));

  const track = await step('track', () => buildTrack());
  const ride = createRide(track);
  ride.on((type) => { if (type === 'arrive' && game.mode !== 'title') hooks.lap(); });
  const world = await createWorld({ scene, renderer, camera, sky, track, ride, progress: hooks.progress, stage: step });
  lighting.bakeHooks = world.ctx.vegetation.forBake;
  const batched = batchStatic(scene);
  bundles = bundleStatic(scene);
  console.log(`[boot] batched ${batched.parts} still parts into ${batched.merged} meshes; ${bundles.parts} still meshes in ${bundles.squares} bundles`);
  const train = world.ctx.train;
  const pov = createPOV({ ride, train });
  const director = createDirector({ ride, train, camera, pov });
  const views = createViews({ ride, pov, camera, train, director });
  const post = createPost({ renderer, scene, camera });

  const ears = { ride, camera, tunnel: world.ctx.tunnel, isPOV: () => views.pov };
  game.sound?.bind(ears);

  let size = { width, height };
  let lastFov = 0;
  function resize({ width: w, height: h, scale: s }) {
    size = { width: w, height: h };
    // setSize writes canvas.style, which this canvas lacks; maxScale on the <canvas> caps `s`.
    renderer.setDrawingBufferSize(w, h, s);
    camera.aspect = w / h;
    camera.updateProjectionMatrix();
    lastFov = 0;
  }
  resize({ width, height, scale });

  /** Vertical field of view: wide like an action camera, wider still in portrait. */
  function setFov(landscapeFov) {
    const aspect = camera.aspect;
    let fov = landscapeFov;
    if (aspect < 1.5) {
      const h = 2 * Math.atan(Math.tan(THREE.MathUtils.degToRad(landscapeFov) / 2) * Math.max(aspect, 0.8) * 1.12);
      fov = Math.min(104, THREE.MathUtils.radToDeg(2 * Math.atan(Math.tan(h / 2) / aspect)));
      fov = Math.max(fov, landscapeFov);
    }
    if (Math.abs(fov - lastFov) < 0.05) return;
    lastFov = fov;
    camera.fov = fov;
    camera.updateProjectionMatrix();
    lighting.cameraChanged();
  }

  let time = 0, eye = 0, hudAt = 0;
  const shutter = post.uniforms.shutter.value;
  const wasAt = new THREE.Vector3(), wasLooking = new THREE.Vector3(), looking = new THREE.Vector3();
  const frameOut = { pos: new THREE.Vector3(), tan: new THREE.Vector3(), up: new THREE.Vector3(), right: new THREE.Vector3() };
  const stats = { frames: 0, cpu: 0, worst: 0, since: performance.now() };
  function frame(dt) {
    time += dt;
    G.time.value = time;
    views.update(dt, time, setFov);
    world.update(dt, time);
    sky.update(time, camera);
    camera.updateMatrixWorld();
    lighting.beforeRender();
    views.beforeRender(post);
    camera.getWorldDirection(looking);
    const spliced = wasAt.distanceToSquared(camera.position) > 9 || wasLooking.dot(looking) < 0.94;
    post.uniforms.shutter.value = spliced ? 0 : shutter;
    wasAt.copy(camera.position);
    wasLooking.copy(looking);
    const dark = world.ctx.tunnel.depth();
    eye = damp(eye, dark, dark > eye ? 2.2 : 1.7, dt);
    post.uniforms.exposure.value = tod.exposure * (1 + eye * 1.25);
    post.uniforms.flash.value = Math.max(0, eye - dark - 0.35) * 0.3;
    post.render();
    game.sound?.update();
    if (game.mode !== 'title' && time - hudAt >= 0.1) {
      hudAt = time;
      const s = ride.state;
      track.frame(s.s, frameOut);
      hooks.hud({ speed: Math.round(s.v * 3.6), height: Math.max(0, Math.round(frameOut.pos.y)), lap: s.s / track.length, metres: s.s });
    }
  }

  hooks.progress('polish', 0.92);
  views.set(game.mode === 'title' ? 'title' : game.mode);
  if (game.rideState) Object.assign(ride.state, game.rideState);
  if (game.look) Object.assign(pov.look, game.look);
  // Compile everything behind the loading screen, hidden and culled things too, so no pipeline
  // compiles in the middle of the ride: three's compileAsync yields between objects.
  const culled = [], hidden = [], empty = [];
  scene.traverse((o) => {
    if (o.isMesh && o.frustumCulled) { culled.push(o); o.frustumCulled = false; }
    if (!o.visible) { hidden.push(o); o.visible = true; }
    if (o.geometry?.isInstancedBufferGeometry && o.geometry.instanceCount === 0) { empty.push(o); o.geometry.instanceCount = 1; }
  });
  views.update(0, 0, setFov);
  camera.updateMatrixWorld();
  lighting.beforeRender();
  const compileFrom = performance.now();
  await post.scenePass.compileAsync(renderer);
  timings.push({ label: 'compile (async)', ms: Math.round(performance.now() - compileFrom) });
  // The shadow passes and the composite compile at the first render.
  await step('first frame', () => post.render());
  for (const o of hidden) o.visible = false;
  for (const o of empty) o.geometry.instanceCount = 0;
  for (const o of culled) o.frustumCulled = true;
  await step('second frame', () => frame(1 / 60));
  const info = renderer.info.render;
  console.log(`[boot] ready in ${(performance.now() - t0).toFixed(0)} ms; ${info.drawCalls} calls, ` +
    `${(info.triangles / 1e6).toFixed(2)}M tris; tier ${QUALITY.name}; buffer ${canvas.width}x${canvas.height}`);
  hooks.progress('ready', 1);

  // The first ride frames, after a few to settle, decide the pace: over the budget the park runs lean.
  const probe = { settle: 15, frames: 0, cpu: 0 };
  function measure(cpu) {
    if (PACE.lean || probe.frames === PROBE_FRAMES || game.mode === 'title' || probe.settle-- > 0) return;
    probe.cpu += cpu;
    if (++probe.frames < PROBE_FRAMES) return;
    const average = probe.cpu / probe.frames;
    PACE.lean = average > JS_BUDGET;
    if (PACE.lean) {
      lighting.lean();
      bundles.refresh();
    }
    console.log(`[pace] ${PACE.lean ? 'lean' : 'full'}: ${PROBE_FRAMES} ride frames averaged ${average.toFixed(1)} ms of JS`);
  }

  let last = performance.now();
  let disposed = false;
  renderer.setAnimationLoop(() => {
    if (disposed) return;
    const now = performance.now();
    const dt = Math.min(0.05, (now - last) / 1000);
    last = now;
    const c0 = performance.now();
    frame(dt);
    const cpu = performance.now() - c0;
    measure(cpu);
    stats.frames++;
    stats.cpu += cpu;
    stats.worst = Math.max(stats.worst, cpu);
    if (now - stats.since > 5000) {
      const seconds = (now - stats.since) / 1000;
      console.log(`[perf] ${(stats.frames / seconds).toFixed(1)} fps, js+submit ${(stats.cpu / stats.frames).toFixed(1)} ms ` +
        `(worst ${stats.worst.toFixed(0)}), ${renderer.info.render.drawCalls} calls, ${game.mode}, sound drops ${game.sound?.dropped ?? 0}`);
      Object.assign(stats, { frames: 0, cpu: 0, worst: 0, since: now });
    }
  });

  const setMode = (next) => {
    game.mode = next;
    views.set(next);
    hooks.say(next === 'cinema' ? 'cinema' : 'seat');
  };

  return {
    resize,
    /** Starts the ride from the title: `ride` (front seat) or `cinema`. */
    begin(next) {
      if (game.mode !== 'title') return;
      game.sound?.start();
      ride.reset(1.2);
      setMode(next);
    },
    startPhotos() {
      game.sound?.start();
      ride.holdAtTop(2);
      setMode('ride');
    },
    toggleCamera() {
      if (game.mode === 'title') return this.begin('cinema');
      setMode(game.mode === 'ride' ? 'cinema' : 'ride');
    },
    toggleSound() {
      game.sound?.start();
      game.muted = !game.muted;
      game.sound?.setMuted(game.muted);
      hooks.say(game.muted ? 'soundOff' : 'soundOn');
    },
    setTime(h) {
      game.h = h;
      applyTime(h);
    },
    /** A drag of `dx`, `dy` px. */
    look(dx, dy) {
      if (game.mode === 'title') return;
      const k = deg(150) / Math.max(size.width, size.height);
      pov.addLook(-dx * k, -dy * k);
    },
    recentre() { pov.recentre(); },
    dispose() {
      disposed = true;
      game.rideState = { ...ride.state };
      game.look = { ...pov.look };
      game.sound?.unbind(ears);
      renderer.setAnimationLoop(null);
      renderer.dispose();
    },
  };
}
