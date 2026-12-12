// Shared uniforms and quality settings. Uniforms read by many materials live in the render group, otherwise
// static meshes can keep a stale copy.
import * as THREE from 'three/webgpu';
import { uniform, renderGroup, Fn, positionWorld, vec3, float, dot, length, min, smoothstep } from 'three/tsl';

export const shared = (value) => uniform(value).setGroup(renderGroup);

export const G = {
  time: shared(0),
  sunDir: shared(new THREE.Vector3(-0.6, 0.67, 0.43).normalize()),
  sunColor: shared(new THREE.Color(1, 0.95, 0.85)),
  wind: shared(1),
  lamps: shared(0),          // 0 in daylight, rises toward golden hour
};

// LingXia port: a View page has no address or media queries. It runs on phones, so the low tier is the default.
export const PHONE = true;

const TIERS = {
  high: {
    name: 'high', msaa: 4, shadowSize: 2048, bakeSize: 2048, splits: [4, 24, 100, 400], mirror: true, motionSamples: 9,
    bloom: true, people: 1500, trees: 1, flowers: 1, maxDpr: 2, pixels: 2560 * 1440, cloud: [4096, 1024, 80],
  },
  low: {
    name: 'low', msaa: 4, shadowSize: 1024, bakeSize: 2048, splits: [14, 70, 300], mirror: false, motionSamples: 0,
    bloom: false, people: 480, trees: 0.55, flowers: 0.4, maxDpr: 1.5, pixels: 1600 * 900, cloud: [2048, 512, 40],
  },
};
export const QUALITY = PHONE ? TIERS.low : TIERS.high;

// ---------------------------------------------------------------- what moves
// Scenery's sun shadow is baked once per time of day; the cascades redraw only what moves. Layer 2 is small
// things, which shadow up close only.
export const MOVING = 3, MOVING_SMALL = 4;

/** Puts `object` and its subtree on the moving layers, and keeps them out of static batching; call after any `layers.set(2)`. */
export function moving(object) {
  object.traverse((o) => {
    o.layers.set(o.layers.isEnabled(2) ? MOVING_SMALL : MOVING);
    o.userData.moving = true;
  });
  return object;
}

// ---------------------------------------------------------------- pace
// The park runs lean when the first ride frames show this device over its JS budget: distant animation and
// the far shadows refresh less often. `frame` counts world updates.
export const PACE = { lean: false, frame: 0 };

/**
 * `fn(dt, time)` for something around `at`: when lean and more than `far` m from the eye, it runs every `every`th
 * frame with the time that passed since its last run.
 */
export function paced(fn, at, camera, { far = 90, every = 3 } = {}) {
  let owed = 0;
  return (dt, time) => {
    owed += dt;
    if (PACE.lean && PACE.frame % every !== 0 && camera.position.distanceTo(at) > far) return;
    fn(owed, time);
    owed = 0;
  };
}

// ---------------------------------------------------------------- the tunnel's shade
// Indirect light is cut inside the tunnel (direct sun is already blocked by the rock's shadow). Four points
// along the track describe the bore; set them once the track exists.
const TUNNEL = [0, 1, 2, 3].map(() => shared(new THREE.Vector3(0, -999, 0)));

export function setTunnel(points) {
  points.forEach((p, i) => TUNNEL[i].value.copy(p));
}

export const tunnelAO = Fn(() => {
  const p = positionWorld.sub(vec3(0, 1.1, 0)).toVar();
  const seg = (a, b) => {
    const pa = p.sub(a), ba = b.sub(a);
    const h = dot(pa, ba).div(dot(ba, ba).max(1e-3)).clamp(0, 1);
    return length(pa.sub(ba.mul(h)));
  };
  const d = min(seg(TUNNEL[0], TUNNEL[1]), min(seg(TUNNEL[1], TUNNEL[2]), seg(TUNNEL[2], TUNNEL[3])));
  const inside = smoothstep(4.4, 3.3, d);
  const mouth = min(length(p.sub(TUNNEL[0])), length(p.sub(TUNNEL[3])));
  return float(1).sub(inside.mul(smoothstep(1.0, 13.0, mouth)).mul(0.9));
})();
