// The crowd. Each person is a jointed model drawn by instancing: the vertex shader walks, shifts weight, bends
// elbows and knees, films with a phone, waves or sits; the fragment shader dresses them. The CPU only moves walkers.
import * as THREE from 'three/webgpu';
import {
  Fn, vec2, vec3, float, attribute, positionGeometry, normalGeometry, positionPrevious, sin, cos, mix, step, fract,
  transformNormalToView, varying, abs, max, length, smoothstep, mx_noise_float,
} from 'three/tsl';
import { personGeometry, PART, JOINT } from '../people/body.js';
import { PATHS, PLAZAS, STALLS, RIDES, lakeSDF } from './map.js';
import { Rng, PI, TAU } from '../core/math.js';
import { G, QUALITY, moving, paced, tunnelAO } from '../core/gpu.js';
import { debug } from '../core/debug.js';

// four body types: what changes the silhouette. Everything else varies per instance.
const TYPES = [
  { share: 0.34, hair: 'short' },
  { share: 0.2, hair: 'short', hat: true, bag: true },
  { share: 0.22, female: true, hair: 'long', skirt: true },
  { share: 0.24, female: true, hair: 'tail' },
];

const lin = (hex) => { const c = new THREE.Color(hex); return vec3(c.r, c.g, c.b); };

function crowdMaterial() {
  const material = new THREE.MeshStandardNodeMaterial();
  const partData = attribute('part', 'vec2');
  const part = partData.x, side = partData.y;
  const place = attribute('place', 'vec4');     // x, y, z, heading
  const anim = attribute('anim', 'vec4');       // phase, mode, scale, gait
  const style = attribute('style', 'vec4');     // sleeve end, trouser hem, pattern, seed
  const shirt = attribute('shirt', 'vec3'), pants = attribute('pants', 'vec3'), skin = attribute('skin', 'vec3'), hair = attribute('hair', 'vec3');
  const is = (id) => step(abs(part.sub(id)), 0.4);
  // the seed is a whole number, rounded again here: interpolation noise would otherwise speckle the dice
  const roll = (k) => fract(sin(style.w.add(0.5).floor().mul(k * 0.7131 + 0.117)).mul(4375.85));
  const between = (v, a, b) => step(a, v).mul(step(v, b));

  // ---------------------------------------------------------------- pose. modes: walk, stand, wave, cheer, sit
  const mode = anim.y;
  const walking = step(mode, 0.5);
  const standing = between(mode, 0.5, 1.5);
  const waving = between(mode, 1.5, 2.5);
  const cheering = between(mode, 2.5, 3.5);
  const sitting = step(3.5, mode);

  const rotX = (p, py, a) => {
    const y = p.y.sub(py), c = cos(a), s = sin(a);
    return vec3(p.x, y.mul(c).sub(p.z.mul(s)).add(py), y.mul(s).add(p.z.mul(c)));
  };
  const rotZ = (p, px, py, a) => {
    const x = p.x.sub(px), y = p.y.sub(py), c = cos(a), s = sin(a);
    return vec3(x.mul(c).sub(y.mul(s)).add(px), x.mul(s).add(y.mul(c)).add(py), p.z);
  };
  const rotY = (p, a) => {
    const c = cos(a), s = sin(a);
    return vec3(p.x.mul(c).add(p.z.mul(s)), p.y, p.z.mul(c).sub(p.x.mul(s)));
  };

  const posed = (base, isNormal) => {
    const p = base.toVar();
    const t = G.time.mul(anim.w).add(anim.x);
    const s = sin(t.mul(5.4)), c = cos(t.mul(5.4));
    const right = step(0, side);
    const at = (v) => (isNormal ? float(0) : float(v));
    const isUpperArm = is(PART.upper), isLowerArm = is(PART.fore).add(is(PART.hand)), isArm = isUpperArm.add(isLowerArm);
    const isShin = is(PART.shin).add(is(PART.shoe)), isLeg = is(PART.thigh).add(isShin);
    const isHead = is(PART.head).add(is(PART.hair)).add(is(PART.hat));
    const isUpper = is(PART.torso).add(is(PART.neck)).add(isHead).add(isArm).add(is(PART.bag));
    if (!isNormal) {
      // builds differ: broader or slighter bodies, and children have big heads for their size
      const width = roll(5).mul(0.2).add(0.91);
      p.assign(mix(vec3(p.x.mul(width), p.y, p.z.mul(width)), p, isHead));
      const child = step(anim.z, 0.82).mul(isHead);
      p.assign(mix(p, p.sub(vec3(0, JOINT.neck, 0)).mul(1.16).add(vec3(0, JOINT.neck, 0)), child));
    }

    // arms: [pitch forward, out from the body, elbow bend forward, forearm out (+) or across (-)]
    const idle = sin(t.mul(1.3)).mul(0.04);
    const r2 = roll(2);
    const poseA = between(r2, 0.34, 0.54).mul(right);          // phone
    const poseB = between(r2, 0.54, 0.7);                      // hands together in front
    const poseC = between(r2, 0.7, 0.82);                      // hands on hips
    const poseD = step(0.82, r2).mul(right);                   // holding a drink
    const wag = sin(t.mul(7.5));
    const both = step(r2, 0.45), filming = between(r2, 0.45, 0.72), fist = step(0.72, r2).mul(right);
    const uneven = side.mul(roll(4).sub(0.5)).mul(0.55).add(roll(3).sub(0.5).mul(0.5));

    const pitch = float(0.02).add(idle)
      .add(walking.mul(s.mul(side).mul(0.34)))
      .add(standing.mul(poseA.mul(0.28).add(poseB.mul(0.16)).sub(poseC.mul(0.22)).add(poseD.mul(0.1))))
      .add(cheering.mul(both.mul(0.15).add(filming.mul(1.65)).add(fist.mul(0.3))))
      .add(sitting.mul(0.3));
    const out = float(0.035)
      .add(standing.mul(poseC.mul(0.55).add(poseA.mul(0.03))))
      .add(waving.mul(right).mul(1.25))
      .add(cheering.mul(both.mul(uneven.add(2.2)).add(fist.mul(2.55))));
    const bend = float(0.17)
      .add(walking.mul(max(s.mul(side), 0).mul(0.32).add(0.12)))
      .add(standing.mul(poseA.mul(1.6).add(poseB.mul(0.95)).add(poseD.mul(1.35))))
      .add(cheering.mul(filming.mul(0.95)))
      .add(sitting.mul(0.95));
    const flare = float(0)
      .sub(standing.mul(poseA.mul(0.3).add(poseB.mul(0.45)).add(poseC.mul(1.3))))
      .add(waving.mul(right).mul(wag.mul(0.38).add(1.25)))
      .add(cheering.mul(both.mul(wag.mul(0.3).add(0.3)).add(fist.mul(wag.mul(0.2).add(0.25))).sub(filming.mul(0.34))))
      .sub(sitting.mul(0.2));
    p.assign(rotZ(p, isNormal ? float(0) : side.mul(JOINT.elbow[0]), at(JOINT.elbow[1]), flare.mul(side).mul(isLowerArm)));
    p.assign(rotX(p, at(JOINT.elbow[1]), bend.mul(isLowerArm)));
    p.assign(rotZ(p, isNormal ? float(0) : side.mul(JOINT.shoulder[0]), at(JOINT.shoulder[1]), out.mul(side).mul(isArm)));
    p.assign(rotX(p, at(JOINT.shoulder[1]), pitch.mul(isArm)));

    // legs: a stride with the knee folding on the way through, one leg relaxed when standing, or seated
    const relaxed = step(abs(side.sub(step(0.5, roll(1)).mul(2).sub(1))), 0.5);
    const hip = walking.mul(s.mul(side).mul(-0.43))
      .add(standing.add(waving).mul(relaxed).mul(0.09))
      .add(sitting.mul(1.48));
    const knee = walking.mul(max(c.mul(side).negate(), 0).mul(0.85).add(0.06))
      .add(standing.add(waving).mul(relaxed).mul(0.19))
      .add(sitting.mul(1.45));
    p.assign(rotX(p, at(JOINT.knee[1]), knee.mul(isShin).negate()));
    p.assign(rotX(p, at(JOINT.hip[1]), hip.mul(isLeg)));
    // a skirt folds forward over the lap
    const lap = is(PART.skirt).mul(sitting).mul(smoothstep(1.0, 0.8, positionGeometry.y));
    p.assign(rotX(p, at(JOINT.hip[1]), lap.mul(1.3)));

    // head: looking about, down at the phone, or up at the train
    const turn = standing.add(sitting).mul(roll(3).sub(0.5).mul(1.1).add(sin(t.mul(0.41)).mul(0.22)))
      .add(walking.add(waving).add(cheering).mul(sin(t.mul(0.9)).mul(0.12)));
    const tilt = cheering.mul(0.4).add(waving.mul(0.12)).sub(standing.mul(between(r2, 0.34, 0.54)).mul(0.34));
    const turned = rotY(p, turn);
    p.assign(mix(p, turned, isHead));
    p.assign(rotX(p, at(JOINT.neck), tilt.mul(isHead)));

    // the whole upper body leans
    const lean = walking.mul(0.06).add(sitting.mul(0.04)).sub(cheering.mul(0.05));
    p.assign(rotX(p, at(JOINT.hip[1]), lean.mul(isUpper).negate()));
    // heading
    return rotY(p, place.w);
  };

  material.positionNode = Fn(() => {
    const t = G.time.mul(anim.w).add(anim.x);
    const local = posed(positionGeometry, false).mul(anim.z);
    const bob = abs(sin(t.mul(5.4))).mul(0.028).mul(walking).add(max(sin(t.mul(6)), 0).mul(cheering).mul(0.05));
    const world = local.add(place.xyz).add(vec3(0, bob.sub(sitting.mul(0.4).mul(anim.z)), 0));
    positionPrevious.assign(world);
    return world;
  })();
  const n = varying(Fn(() => posed(normalGeometry, true))(), 'vCrowdNormal');
  material.normalNode = transformNormalToView(n).normalize();
  material.aoNode = tunnelAO;

  // ---------------------------------------------------------------- dressing
  const y = positionGeometry.y, x = positionGeometry.x, z = positionGeometry.z;
  const isTorso = is(PART.torso), isSkirt = is(PART.skirt);
  const dressOne = step(0.5, roll(6));         // for skirt wearers: a one-piece dress or a separate skirt
  const bareArm = is(PART.upper).add(is(PART.fore)).mul(step(y, style.x)).add(is(PART.hand));
  const bareLeg = is(PART.thigh).add(is(PART.shin)).mul(step(y, style.y));
  const neckline = isTorso.mul(step(1.452, y)).mul(step(z, 0)).mul(step(abs(x), 0.05));
  const skinMask = is(PART.head).add(is(PART.neck)).add(bareArm).add(bareLeg).add(neckline).min(1);
  const hairMask = is(PART.hair);

  material.colorNode = Fn(() => {
    const pg = positionGeometry;
    // the top, with a stripe, a colour block, a print or nothing
    const pattern = style.z;
    const accent = mix(lin(0xe4ded0), shirt.mul(0.35), step(0.5, roll(7)));
    const stripes = between(pattern, 0.5, 1.5).mul(step(0.62, fract(y.mul(24))));
    const block = between(pattern, 1.5, 2.5).mul(between(y, 1.24, 1.33));
    const print = step(2.5, pattern).mul(step(length(vec2(x, y.sub(1.26).mul(1.2))), 0.062)).mul(step(z, -0.05));
    const top = mix(shirt, accent, stripes.add(block).add(print.mul(0.85)).min(1)).toVar();
    const col = top.toVar();
    // belt line and trousers; a dress carries the top's colour down
    const below = isTorso.mul(step(y, 0.995)).add(is(PART.thigh)).add(is(PART.shin)).min(1);
    const hasSkirt = step(0.5, isSkirt);
    col.assign(mix(col, pants, below));
    col.assign(mix(col, mix(pants, shirt, dressOne), hasSkirt));
    col.assign(mix(col, lin(0x2a241f), isTorso.mul(between(y, 0.975, 0.995))));
    // folds and weave
    const folds = mx_noise_float(pg.mul(vec3(22, 52, 22)).add(style.w)).mul(0.13);
    const weave = mx_noise_float(pg.mul(150)).mul(0.06);
    col.mulAssign(float(1).add(folds).add(weave));
    // skin
    const warmth = mx_noise_float(pg.mul(46)).mul(0.07);
    const flesh = skin.mul(float(1).add(warmth)).add(vec3(0.015, 0, 0).mul(mx_noise_float(pg.mul(19)))).toVar();
    // a face: eyes, brows, lips
    const front = is(PART.head).mul(step(z, -0.055));
    const eye = step(length(vec2(abs(x).sub(0.028), y.sub(1.634).mul(1.8))), 0.0115).mul(front);
    const brow = between(y, 1.648, 1.657).mul(between(abs(x), 0.012, 0.047)).mul(front);
    const lips = between(y, 1.557, 1.57).mul(step(abs(x), 0.023)).mul(front);
    flesh.assign(mix(flesh, lin(0x2a1a14), eye.mul(0.82)));
    flesh.assign(mix(flesh, hair.mul(0.8), brow.mul(0.7)));
    flesh.assign(mix(flesh, flesh.mul(vec3(0.86, 0.56, 0.55)), lips));
    col.assign(mix(col, flesh, skinMask));
    // hair with strands
    const strands = mx_noise_float(pg.mul(vec3(190, 24, 190))).mul(0.34).add(mx_noise_float(pg.mul(46)).mul(0.2));
    col.assign(mix(col, hair.mul(float(1).add(strands)), hairMask));
    // shoes, cap and backpack
    const shoe = mix(mix(lin(0xd8d6d0), lin(0x232326), step(0.45, roll(8))), lin(0x7a5236), step(0.8, roll(8)));
    col.assign(mix(col, shoe.mul(mix(float(0.55), float(1), step(0.032, y))), is(PART.shoe)));
    col.assign(mix(col, mix(mix(lin(0xe8e4da), lin(0x24304a), step(0.4, roll(9))), lin(0xb33a34), step(0.75, roll(9))), is(PART.hat)));
    col.assign(mix(col, mix(lin(0x33363d), lin(0x5c6340), step(0.6, roll(10))), is(PART.bag)));
    // soft occlusion where a body shades itself
    const under = isTorso.mul(step(0.135, abs(x))).mul(between(y, 1.0, 1.37)).mul(0.22);
    const inside = is(PART.thigh).add(is(PART.shin)).mul(step(abs(x), 0.06)).mul(0.2);
    const chin = is(PART.neck).mul(0.28).add(is(PART.head).mul(step(y, 1.535)).mul(0.18));
    col.mulAssign(float(1).sub(under).sub(inside).sub(chin));
    return col;
  })();
  material.roughnessNode = mix(mix(float(0.92), float(0.56), skinMask), float(0.5), hairMask.add(is(PART.shoe)).min(1));
  // a little light bleeds back out of skin, so shaded faces stay warm
  material.emissiveNode = skin.mul(vec3(0.03, 0.012, 0.006)).mul(skinMask);
  return material;
}

// what people actually wear to a park: lots of white, denim, black and grey, with the brighter colours between them
const SHIRTS = [0xe9e7e1, 0xe9e7e1, 0xd8d1c2, 0x222328, 0x222328, 0x45484f, 0x96989c, 0x222d4a, 0x4d6b92, 0x8fb2d4, 0xb23038, 0xd06a58,
  0xc4973a, 0x636c40, 0x2c5844, 0x2c7a80, 0xd5889e, 0x877aa8, 0xe0bd40, 0xd5702c, 0xc52a2a, 0x2352aa];
const PANTS = [0x34486a, 0x34486a, 0x6a84a4, 0x6a84a4, 0x1d1f24, 0x1d1f24, 0xa68f68, 0xc2b298, 0x575839, 0x696d76, 0x232b40, 0xd6d3cb];
const SKINS = [0xefc6a7, 0xe2ad8a, 0xe2ad8a, 0xc88e67, 0xab744f, 0x895535, 0x603b27, 0xeab89a];
const HAIRS = [0x17120f, 0x17120f, 0x2e1f16, 0x2e1f16, 0x4c311f, 0x6d4929, 0x9a7242, 0xc7a468, 0x793a22, 0x98928d, 0xd4d0c8];

export function createCrowd({ scene, updates, clearOfTrack, camera, seats = [] }) {
  const rng = new Rng(404);
  const total = QUALITY.people;
  const people = [];

  const person = (x, z, heading, mode, { y = 0, child = rng.chance(0.14) } = {}) => {
    let pick = rng.next(), type = 0;
    while (type < TYPES.length - 1 && pick > TYPES[type].share) pick -= TYPES[type++].share;
    const sleeves = rng.next();
    const legs = rng.next();
    people.push({
      x, y, z, heading, mode, type, scale: (child ? rng.range(0.6, 0.75) : rng.range(0.94, 1.06) * (TYPES[type].female ? 0.95 : 1)),
      phase: rng.range(0, 20), gait: rng.range(0.85, 1.15),
      shirt: rng.pick(SHIRTS), pants: rng.pick(PANTS), skin: rng.pick(SKINS), hair: rng.pick(HAIRS),
      // where the sleeve ends (short, sleeveless or long) and where the trousers stop (shorts or long)
      sleeve: sleeves < 0.68 ? 1.24 : sleeves < 0.8 ? 1.43 : 0.4,
      hem: TYPES[type].skirt ? 2 : legs < (type === 3 ? 0.45 : 0.55) ? rng.range(0.42, 0.62) : 0.02,
      pattern: rng.next() < 0.6 ? 0 : rng.int(1, 3),
      seed: rng.int(1, 900),
    });
    return people[people.length - 1];
  };
  const face = (x, z, tx, tz) => Math.atan2(-(tx - x), -(tz - z));
  const fits = (x, z) => lakeSDF(x, z) > 1 && clearOfTrack(x, z, 0.3, 2.1, 1.2);

  // people the furniture asked for: cafe chairs, benches, balloon sellers
  for (const s of seats) person(s.x, s.z, s.heading, s.mode ?? 4, { y: s.y ?? 0, child: false });

  // ---- standing: queues at the stands, rails round the rides, the lake bank, the station
  for (const s of STALLS) {
    const fx = Math.sin(s.face), fz = Math.cos(s.face);
    const n = rng.int(2, 6);
    for (let i = 0; i < n; i++) {
      const x = s.x + fx * (2.0 + i * 0.75) + rng.range(-0.2, 0.2), z = s.z + fz * (2.0 + i * 0.75) + rng.range(-0.2, 0.2);
      if (fits(x, z)) person(x, z, face(x, z, s.x, s.z) + rng.range(-0.2, 0.2), 1);
    }
  }
  for (const [name, ride] of Object.entries(RIDES)) {
    if (name === 'gate') continue;
    const n = Math.round(ride.r * 1.9);
    for (let i = 0; i < n; i++) {
      const a = (i / n) * TAU + rng.range(-0.15, 0.15);
      const r = (name === 'ferris' ? 14 : ride.r + 1.2) + rng.range(-0.3, 1.2);
      const x = ride.x + Math.cos(a) * r, z = ride.z + Math.sin(a) * r;
      if (rng.chance(0.7) && fits(x, z)) person(x, z, face(x, z, ride.x, ride.z) + rng.range(-0.4, 0.4), rng.chance(0.18) ? 2 : 1);
    }
  }
  // the lake bank and the lawns under the big drop: faces up, arms waving
  const watch = [
    [-29, -63, 3.6, 28, [-15, -32]], [-27.5, 56, 3.4, 18, [-15, 58]], [-30, -40, 4, 14, [-15, -28]], [-28, -90, 4, 16, [-12, -70]], [44, 10, 4, 12, [60, -20]], [-20.8, -55, 2.2, 12, [-15, -34]],
    [-28, 46, 3.5, 22, [-15, 40]], [24, -88, 5, 18, [20, -62]], [104, -64, 4, 10, [55, -30]], [-4, 96, 4, 10, [-15, 60]], [-36, 8, 3, 8, [-15, -20]],
  ];
  for (const [cx, cz, r, n, [tx, tz]] of watch) {
    for (let i = 0; i < n; i++) {
      const x = cx + rng.range(-r, r), z = cz + rng.range(-r, r);
      if (fits(x, z)) person(x, z, face(x, z, tx, tz) + rng.range(-0.25, 0.25), rng.chance(0.45) ? 3 : rng.chance(0.35) ? 2 : 1);
    }
  }
  // station platform and the queue below it
  for (let i = 0; i < 34; i++) {
    const x = rng.range(11.5, 27.5), z = rng.range(137.2, 139.4);
    person(x, z, face(x, z, x + rng.range(-2, 2), 135), rng.chance(0.12) ? 2 : 1, { y: 3.45 });
  }
  for (let i = 0; i < 40; i++) {
    const row = i % 3, x = 10 + (i % 14) * 1.4 + rng.range(-0.3, 0.3), z = 147.5 + row * 2.1;
    person(x, z, row % 2 ? PI / 2 : -PI / 2, 1);
  }
  // chatting groups on the plazas
  for (const p of PLAZAS) {
    const groups = Math.round(p.r * 0.42);
    for (let g = 0; g < groups; g++) {
      const a = rng.range(0, TAU), r = Math.sqrt(rng.next()) * (p.r - 2);
      const gx = p.x + Math.cos(a) * r, gz = p.z + Math.sin(a) * r;
      const n = rng.int(2, 4);
      for (let i = 0; i < n; i++) {
        const b = (i / n) * TAU;
        const x = gx + Math.cos(b) * 0.65, z = gz + Math.sin(b) * 0.65;
        if (fits(x, z)) person(x, z, face(x, z, gx, gz), rng.chance(0.08) ? 2 : 1);
      }
    }
  }

  // a few clear paces round the camera that stands in the crowd: a figure against the lens reads as a doll.
  // Moving them (not skipping them) leaves everyone else exactly where they were.
  for (const [cx, cz, room] of [[-26.5, -63, 6]]) {
    for (const p of people) {
      const d = Math.hypot(p.x - cx, p.z - cz);
      if (d >= room) continue;
      const from = Math.atan2(p.z - cz, p.x - cx), r = room + d * 0.4;
      for (const turn of [0, 0.6, -0.6, 1.2, -1.2, 1.9, -1.9, PI]) {
        const x = cx + Math.cos(from + turn) * r, z = cz + Math.sin(from + turn) * r;
        if (!fits(x, z)) continue;
        p.x = x;
        p.z = z;
        break;
      }
    }
  }

  // ---- walkers
  const routes = PATHS.map(([width, ...pts]) => {
    const acc = [0];
    for (let i = 1; i < pts.length; i++) acc.push(acc[i - 1] + Math.hypot(pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1]));
    return { width, pts, acc, length: acc[acc.length - 1] };
  });
  const totalLength = routes.reduce((s, r) => s + r.length, 0);
  const walkers = [];
  const wanted = Math.max(0, total - people.length);
  for (let i = 0; i < wanted; i++) {
    let pick = rng.next() * totalLength, route = routes[0];
    for (const r of routes) { if (pick < r.length) { route = r; break; } pick -= r.length; }
    const w = person(0, 0, 0, 0);
    walkers.push(Object.assign(w, {
      route, s: rng.range(0, route.length), dir: rng.chance(0.5) ? 1 : -1, speed: rng.range(0.65, 1.25) * w.scale,
      side: rng.range(-0.42, 0.42) * route.width,
    }));
    // feet stay planted: one stride is about 1.5 body-scaled metres, so cadence follows walking speed
    w.gait = (w.speed / (1.5 * w.scale)) * ((Math.PI * 2) / 5.4);
  }

  function walk(w, dt) {
    const r = w.route;
    w.s += w.speed * w.dir * dt;
    if (w.s > r.length) { w.s = r.length; w.dir = -1; }
    if (w.s < 0) { w.s = 0; w.dir = 1; }
    let i = 1;
    while (i < r.acc.length - 1 && r.acc[i] < w.s) i++;
    const [ax, az] = r.pts[i - 1], [bx, bz] = r.pts[i];
    const len = r.acc[i] - r.acc[i - 1] || 1;
    const t = (w.s - r.acc[i - 1]) / len;
    const dx = (bx - ax) / len, dz = (bz - az) / len;
    const off = w.side * w.dir;
    w.x = ax + (bx - ax) * t - dz * off;
    w.z = az + (bz - az) * t + dx * off;
    const heading = Math.atan2(-dx * w.dir, -dz * w.dir);
    let d = heading - w.heading;
    d = Math.atan2(Math.sin(d), Math.cos(d));
    w.heading += d * Math.min(1, dt * 5);
  }
  for (const w of walkers) { walk(w, 0); w.heading = Math.atan2(-w.dir, 0); walk(w, 1); }

  // ---- meshes: four body types x two levels of detail, refilled every frame with only the people on screen
  const material = crowdMaterial();
  const KEYS = ['shirt', 'pants', 'skin', 'hair'];
  const STRIDE = 8 + KEYS.length * 3;
  const tint = new THREE.Color();
  for (const p of people) {
    p.data = new Float32Array(STRIDE);
    p.data.set([p.phase, p.mode, p.scale, p.gait]);
    KEYS.forEach((key, k) => tint.set(p[key]).toArray(p.data, 4 + k * 3));
    p.data.set([p.sleeve, p.hem, p.pattern, p.seed], 4 + KEYS.length * 3);
  }
  const sets = [];
  TYPES.forEach((type, kind) => {
    const capacity = Math.max(1, people.filter((p) => p.type === kind).length);
    for (const near of [true, false]) {
      const geometry = new THREE.InstancedBufferGeometry().copy(personGeometry(type, near));
      const place = new THREE.InstancedBufferAttribute(new Float32Array(capacity * 4), 4);
      place.setUsage(THREE.DynamicDrawUsage);
      const fixed = new THREE.InstancedInterleavedBuffer(new Float32Array(capacity * STRIDE), STRIDE);
      fixed.setUsage(THREE.DynamicDrawUsage);
      geometry.setAttribute('place', place);
      geometry.setAttribute('anim', new THREE.InterleavedBufferAttribute(fixed, 4, 0));
      KEYS.forEach((key, k) => geometry.setAttribute(key, new THREE.InterleavedBufferAttribute(fixed, 3, 4 + k * 3)));
      geometry.setAttribute('style', new THREE.InterleavedBufferAttribute(fixed, 4, 4 + KEYS.length * 3));
      geometry.instanceCount = capacity;
      const mesh = new THREE.Mesh(geometry, material);
      mesh.frustumCulled = false;
      mesh.castShadow = near;
      mesh.receiveShadow = true;
      mesh.layers.set(2);
      mesh.name = 'crowd';
      scene.add(moving(mesh));
      sets.push({ mesh, geometry, place, fixed, near, count: 0 });
    }
  });

  const frustum = new THREE.Frustum(), clip = new THREE.Matrix4(), sphere = new THREE.Sphere(new THREE.Vector3(), 2.2);
  // lean: people walk every other frame; who is on screen is still picked every frame
  updates.push(paced((dt) => { for (const w of walkers) walk(w, dt); }, new THREE.Vector3(), camera, { far: -1, every: 2 }));
  updates.push(() => {
    camera.updateMatrixWorld();
    frustum.setFromProjectionMatrix(clip.multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse), camera.coordinateSystem);
    const eye = camera.position;
    for (const set of sets) set.count = 0;
    for (const p of people) {
      sphere.center.set(p.x, p.y + 0.9, p.z);
      const dist = (p.x - eye.x) ** 2 + (p.z - eye.z) ** 2 + (p.y - eye.y) ** 2;
      if (dist < 5.5 || (dist > 100 && !frustum.intersectsSphere(sphere))) continue;   // nobody stands in the lens
      const set = sets[p.type * 2 + (dist < 32 * 32 ? 0 : 1)];
      const i = set.count++;
      const a = set.place.array, o = i * 4;
      a[o] = p.x; a[o + 1] = p.y; a[o + 2] = p.z; a[o + 3] = p.heading;
      set.fixed.array.set(p.data, i * STRIDE);
    }
    for (const set of sets) {
      set.mesh.visible = set.count > 0;
      set.geometry.instanceCount = set.count;
      set.place.needsUpdate = true;
      set.fixed.needsUpdate = true;
    }
  });
  debug(`[crowd] ${people.length} people, ${walkers.length} walking`);
  return { people };
}
