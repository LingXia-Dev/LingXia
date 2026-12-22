// Builds every system of the park and runs their per-frame animation.
import * as THREE from 'three/webgpu';
import { createTerrain } from './park/terrain.js';
import { createTrackMesh } from './track/mesh.js';
import { createSupports } from './track/supports.js';
import { createTrain } from './train/train.js';
import { createVegetation } from './park/vegetation.js';
import { createGrass } from './park/grass.js';
import { createLake } from './park/lake.js';
import { createRides } from './park/rides.js';
import { createStalls } from './park/stalls.js';
import { createCrowd } from './park/crowd.js';
import { createStation } from './park/station.js';
import { createTunnel } from './park/tunnel.js';
import { createDecor } from './park/decor.js';
import { PACE, setTunnel } from './core/gpu.js';

/** `stage(label, fn)` runs `fn` as a timed task of its own; `progress(step, fraction)` names the step by key. */
export async function createWorld({ scene, renderer, camera, sky, track, ride, progress, stage }) {
  const updates = [];
  const ctx = { scene, renderer, camera, sky, track, ride, updates };
  const step = (label, fraction, fn) => {
    progress(label, fraction);
    return stage(label, fn);
  };

  const bore = [0, 0.33, 0.66, 1].map((k) => {
    const [a, b] = track.sections.tunnel;
    const f = { pos: new THREE.Vector3(), tan: new THREE.Vector3(), up: new THREE.Vector3(), right: new THREE.Vector3() };
    track.frame(a + (b - a) * k, f);
    return f.pos.clone();
  });
  setTunnel(bore);

  progress('lawns', 0.15);
  ctx.terrain = await createTerrain({ ...ctx, stage });
  ctx.map = ctx.terrain.map;
  ctx.heightAt = ctx.terrain.heightAt;
  ctx.trackMesh = await step('weld', 0.3, () => createTrackMesh(ctx));
  ctx.supports = await step('supports', 0.4, () => createSupports(ctx));
  ctx.vegetation = await step('palms', 0.6, () => createVegetation(ctx));
  await step('grass', 0.62, () => createGrass(ctx));
  await step('lake', 0.66, () => createLake(ctx));
  progress('rides', 0.72);
  await createRides({ ...ctx, stage });
  ctx.seats = [];
  await step('stands', 0.78, () => createStalls({ ...ctx, clearOfTrack: ctx.vegetation.clearOfTrack }));
  await step('crowd', 0.84, () => createCrowd({ ...ctx, clearOfTrack: ctx.vegetation.clearOfTrack }));
  await step('station', 0.86, () => createStation(ctx));
  ctx.tunnel = await step('tunnel', 0.88, () => createTunnel(ctx));
  await step('flags', 0.89, () => createDecor({ ...ctx, clearOfTrack: ctx.vegetation.clearOfTrack }));
  // The train is several tasks of its own: it was one long one.
  progress('train', 0.9);
  ctx.train = await createTrain({ ...ctx, stage });

  return {
    ctx,
    update(dt, time) {
      PACE.frame++;
      for (const fn of updates) fn(dt, time);
    },
  };
}
