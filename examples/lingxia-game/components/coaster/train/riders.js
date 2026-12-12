// Sixteen riders drawn as instanced body parts and posed on the CPU: hands on the bar on the way up, arms in the
// air and mouths open when the floor drops away. Rider 0 is you; in first person only your legs are drawn.
import * as THREE from 'three/webgpu';
import { vec3 } from 'three/tsl';
import { ROWS, SIDES } from './seats.js';
import { Rng, damp, clamp } from '../core/math.js';
import { tunnelAO } from '../core/gpu.js';
import { mergeGeometries } from 'three/addons/utils/BufferGeometryUtils.js';
import { limb, ellipsoid, blend, surfaceNets } from '../core/sdf.js';
import { loft, limbUnit, headGeometry, hairGeometry, torsoRings } from '../people/body.js';
import { clothMaterial, skinMaterial, faceMaterial, hairMaterial } from '../people/materials.js';

const SHIRTS = [0x4d6b92, 0xb23038, 0xe9e7e1, 0x2c5844, 0xc4973a, 0x222328, 0x96989c, 0x2c7a80, 0x8fb2d4, 0x222d4a, 0xd06a58, 0x636c40];
const PANTS = [0x2d4a7a, 0x3b3f4a, 0xb59a6a, 0x5272a8, 0x222730, 0x7d8896];
const HAIR = [0x2a1a10, 0x5a3418, 0x9a6a2c, 0xd9b45a, 0x141013, 0x8e3b1c, 0x43271a];
const SKIN = [0xe8b48c, 0xc88a62, 0xa86a45, 0xf2c6a2, 0x84533a, 0xd9a278];

/** A small hand: wrist at the origin, fingers along +y curling toward -z (the palm side), thumb toward -x. */
function handGeometry(left) {
  const items = [[ellipsoid(0, 0.04, 0, 0.034, 0.044, 0.017), 0.012], [ellipsoid(0, 0.008, 0, 0.028, 0.025, 0.021), 0.012]];
  [-0.024, -0.008, 0.008, 0.024].forEach((x, f) => {
    const len = [0.94, 1.04, 1, 0.84][f];
    items.push([limb(x, 0.062, 0.001, x * 1.1, 0.062 + 0.037 * len, -0.006, 0.0092, 0.0085), 0.004]);
    items.push([limb(x * 1.1, 0.062 + 0.037 * len, -0.006, x * 1.15, 0.062 + 0.052 * len, -0.026, 0.0085, 0.0074), 0.003]);
  });
  items.push([limb(-0.022, 0.022, -0.004, -0.045, 0.05, -0.014, 0.0135, 0.0105), 0.008]);
  items.push([limb(-0.045, 0.05, -0.014, -0.05, 0.074, -0.024, 0.0105, 0.0088), 0.003]);
  const geometry = surfaceNets(blend(items), [-0.068, -0.024, -0.044], [0.046, 0.128, 0.028], 0.0055);
  if (left) {
    // mirrored copy, with the winding turned back round
    geometry.scale(-1, 1, 1);
    const index = geometry.index.array;
    for (let i = 0; i < index.length; i += 3) { const t = index[i + 1]; index[i + 1] = index[i + 2]; index[i + 2] = t; }
    geometry.computeVertexNormals();
  }
  return geometry;
}

export function createRiders({ scene, cars, ride }) {
  const rng = new Rng(77);
  const riders = [];
  for (let car = 0; car < cars.length; car++) {
    for (let row = 0; row < ROWS.length; row++) {
      for (let side = 0; side < SIDES.length; side++) {
        const you = car === 0 && row === 0 && side === 0;
        const style = rng.next();
        riders.push({
          car, row, side, you,
          shirt: you ? 0x1f7ae0 : rng.pick(SHIRTS), pants: you ? 0x35517d : rng.pick(PANTS),
          hair: rng.pick(HAIR), skin: you ? 0xd99a73 : rng.pick(SKIN),
          long: !you && rng.chance(0.4), cap: !you && rng.chance(0.18), shades: !you && rng.chance(0.2),
          shorts: you || rng.chance(0.6),
          shoe: rng.pick([0xffffff, 0xe5383b, 0x222222, 0x2f6bd8]),
          size: rng.range(0.93, 1.05),
          arms: [0, 0], brave: style < 0.62 ? 1 : style < 0.8 ? 0.5 : 0, delay: rng.range(0, 1), phase: rng.range(0, 6.3),
        });
      }
    }
  }
  // your neighbour is the enthusiastic one
  riders[1].brave = 1;
  riders[1].delay = 0.1;
  riders[1].long = true;
  riders[1].cap = false;
  riders[1].shirt = 0xd5788e;
  const N = riders.length;

  const mat = clothMaterial();
  const skin = skinMaterial(), face = faceMaterial(), hairMat = hairMaterial();
  // limbs and joints are unit shapes stretched into place: tell their materials how big they end up
  const LIMB = vec3(0.06, 0.32, 0.06), JOINT = 0.055;
  const limbCloth = clothMaterial(LIMB), jointCloth = clothMaterial(JOINT), limbSkin = skinMaterial(LIMB), jointSkin = skinMaterial(JOINT);
  const gloss = new THREE.MeshStandardNodeMaterial({ color: 0xffffff, roughness: 0.25, metalness: 0.2 });
  gloss.aoNode = tunnelAO;

  // Parts that share a material ride in one BatchedMesh: a draw object per material, not per part.
  const batches = new Map();
  const make = (geo, count, material = mat) => {
    if (!batches.has(material)) batches.set(material, []);
    const view = { geo, count, ids: null, mesh: null };
    view.setMatrixAt = (i, m) => view.mesh.setMatrixAt(view.ids[i], m);
    view.setColorAt = (i, c) => view.mesh.setColorAt(view.ids[i], c);
    batches.get(material).push(view);
    return view;
  };
  const bare = (geo) => {
    const g = new THREE.BufferGeometry();
    g.setAttribute('position', geo.attributes.position);
    if (!geo.attributes.normal) geo.computeVertexNormals();
    g.setAttribute('normal', geo.attributes.normal);
    g.setIndex(geo.index ?? Array.from({ length: geo.attributes.position.count }, (_, i) => i));
    return g;
  };
  const assemble = () => {
    for (const [material, views] of batches) {
      const geos = new Map();
      for (const v of views) if (!geos.has(v.geo)) geos.set(v.geo, bare(v.geo));
      const vertices = [...geos.values()].reduce((n, g) => n + g.attributes.position.count, 0);
      const indices = [...geos.values()].reduce((n, g) => n + g.index.count, 0);
      const mesh = new THREE.BatchedMesh(views.reduce((n, v) => n + v.count, 0), vertices, indices, material);
      const ids = new Map([...geos].map(([geo, g]) => [geo, mesh.addGeometry(g)]));
      for (const v of views) {
        v.mesh = mesh;
        v.ids = Array.from({ length: v.count }, () => mesh.addInstance(ids.get(v.geo)));
      }
      // the riders sit in the eye's lap: culling each part per pass costs more JS than drawing it
      mesh.sortObjects = false;
      mesh.perObjectFrustumCulled = false;
      mesh.castShadow = true;
      mesh.receiveShadow = true;
      mesh.frustumCulled = false;
      mesh.layers.set(2);
      scene.add(mesh);
    }
  };

  // the same anatomy as the crowd, finer, and centred where each part is placed
  const torsoGeo = loft(torsoRings(false), 24, 2.5).translate(0, -1.2, 0);
  const chestGeo = loft(torsoRings(true), 24, 2.5).translate(0, -1.2, 0);
  const upperGeo = limbUnit([0.96, 1.06, 0.92, 0.7]);
  const foreGeo = limbUnit([0.82, 1.04, 0.84, 0.6]);
  const thighGeo = limbUnit([1.06, 1.02, 0.84, 0.68]);
  const shinGeo = limbUnit([0.8, 0.98, 0.78, 0.54]);
  const neckGeo = limbUnit([1, 0.9, 0.92]);
  const ball = new THREE.SphereGeometry(1, 14, 10);
  const headGeo = headGeometry(true, 28).translate(0, -1.632, 0);
  const hairGeo = hairGeometry('short', true).translate(0, -1.632, 0);
  const longGeo = loft([[-0.14, 0.07, 0.022, 0, 0.018], [-0.06, 0.1, 0.038, 0, 0.012], [0.03, 0.104, 0.05, 0, -0.004], [0.11, 0.088, 0.05, 0, -0.03]], 14);
  const capGeo = (() => {
    const dome = loft([[0.052, 0.089, 0.105, 0, 0], [0.1, 0.082, 0.096, 0, 0.006], [0.14, 0.052, 0.062, 0, 0.008], [0.156, 0.012, 0.014, 0, 0.008]], 20);
    const brim = loft([[0.052, 0.054, 0.062, 0, -0.118], [0.062, 0.052, 0.058, 0, -0.118]], 16);
    return mergeGeometries([dome, brim]);
  })();
  const shoeGeo = loft([[-0.04, 0.05, 0.125, 0, -0.004], [-0.012, 0.055, 0.13, 0, -0.004], [0.022, 0.047, 0.095, 0, 0.016], [0.058, 0.036, 0.044, 0, 0.046]], 14);
  const shadeGeo = new THREE.BoxGeometry(0.15, 0.032, 0.012);

  const parts = {
    torso: make(torsoGeo, N), chest: make(chestGeo, N), neck: make(neckGeo, N, limbSkin), head: make(headGeo, N, face), hair: make(hairGeo, N, hairMat),
    long: make(longGeo, N, hairMat), cap: make(capGeo, N), pelvis: make(ball, N, jointCloth),
    thigh: make(thighGeo, N * 2, limbCloth), knee: make(ball, N * 2, jointCloth), shin: make(shinGeo, N * 2, limbCloth), shoe: make(shoeGeo, N * 2),
    bareKnee: make(ball, N * 2, jointSkin), bareShin: make(shinGeo, N * 2, limbSkin),
    upper: make(upperGeo, N * 2, limbCloth), shoulder: make(ball, N * 2, jointCloth), elbow: make(ball, N * 2, jointSkin), fore: make(foreGeo, N * 2, limbSkin),
    handR: make(handGeometry(false), N, skin), handL: make(handGeometry(true), N, skin),
    mouth: make(ball, N, gloss), shades: make(shadeGeo, N, gloss),
  };
  assemble();

  const colour = new THREE.Color();
  const paint = (mesh, i, hex) => mesh.setColorAt(i, colour.set(hex));
  riders.forEach((r, i) => {
    paint(parts.torso, i, r.shirt);
    paint(parts.chest, i, r.shirt);
    paint(parts.neck, i, r.skin);
    paint(parts.head, i, r.skin);
    paint(parts.hair, i, r.hair);
    paint(parts.long, i, r.hair);
    paint(parts.cap, i, rng.pick([0xe5383b, 0x1f7ae0, 0xffffff, 0xffd23f]));
    paint(parts.pelvis, i, r.pants);
    paint(parts.mouth, i, 0x4a1218);
    paint(parts.shades, i, 0x14161c);
    for (let k = 0; k < 2; k++) {
      const j = i * 2 + k;
      paint(parts.thigh, j, r.pants);
      paint(parts.knee, j, r.pants);
      paint(parts.shin, j, r.pants);
      paint(parts.bareKnee, j, r.skin);
      paint(parts.bareShin, j, r.skin);
      paint(parts.shoe, j, r.shoe);
      paint(parts.upper, j, r.shirt);
      paint(parts.shoulder, j, r.shirt);
      paint(parts.elbow, j, r.skin);
      paint(parts.fore, j, r.skin);
      paint(k ? parts.handR : parts.handL, i, r.skin);
    }
  });

  const base = new THREE.Matrix4(), m = new THREE.Matrix4(), local = new THREE.Matrix4();
  const q = new THREE.Quaternion(), qh = new THREE.Quaternion(), qHair = new THREE.Quaternion(), e = new THREE.Euler();
  const a = new THREE.Vector3(), b = new THREE.Vector3(), d = new THREE.Vector3(), s = new THREE.Vector3(), p = new THREE.Vector3();
  const Y = new THREE.Vector3(0, 1, 0);
  const along = new THREE.Vector3(), back = new THREE.Vector3(), side = new THREE.Vector3();
  const ZERO = new THREE.Matrix4().makeScale(0, 0, 0);

  const put = (mesh, i, x, y, z, sx, sy, sz, quat = null) => {
    local.compose(p.set(x, y, z), quat ?? q.identity(), s.set(sx, sy, sz));
    mesh.setMatrixAt(i, m.multiplyMatrices(base, local));
  };
  const segment = (mesh, i, ax, ay, az, bx, by, bz, r) => {
    a.set(ax, ay, az);
    b.set(bx, by, bz);
    d.subVectors(b, a);
    const len = d.length();
    q.setFromUnitVectors(Y, d.divideScalar(len || 1));
    local.compose(p.addVectors(a, b).multiplyScalar(0.5), q, s.set(r, len, r));
    mesh.setMatrixAt(i, m.multiplyMatrices(base, local));
  };
  const hide = (mesh, i) => mesh.setMatrixAt(i, ZERO);
  const mix = (x, y, k) => x + (y - x) * k;

  let pov = true;
  let excitedFor = 0;

  return {
    riders,
    setPOV(on) { pov = on; },
    update(dt, time) {
      const st = ride.state;
      excitedFor = st.airtime > 0.5 ? excitedFor + dt : 0;
      const speed = clamp(st.v / 30, 0, 1);
      for (let i = 0; i < N; i++) {
        const r = riders[i];
        const car = cars[r.car];
        const x0 = SIDES[r.side], z0 = ROWS[r.row];
        base.copy(car.matrix).multiply(local.makeTranslation(x0, 0, z0));
        const k = r.size;
        const excited = excitedFor > r.delay * 0.7 ? 1 : 0;
        const inversion = st.section === 'loop' || st.section === 'corkscrew' ? 0.75 : 0;
        const want = Math.max(st.airtime * excited, inversion) * r.brave;
        for (let h = 0; h < 2; h++) {
          const target = r.brave === 0.5 && h === (r.side ? 0 : 1) ? 0 : clamp(want * (r.brave ? 1.4 : 0), 0, 1);
          r.arms[h] = damp(r.arms[h], target, target > r.arms[h] ? 6.5 : 2.4, dt);
        }
        const lean = clamp(-st.gLong * 0.12, -0.09, 0.12) + Math.sin(time * 1.3 + r.phase) * 0.01;
        const bob = Math.sin(time * 17 + r.phase * 3) * 0.004 * speed;
        const calm = 1 - speed;
        const yaw = Math.sin(time * 0.37 + r.phase) * 0.55 * calm * calm + (r.side ? 1 : -1) * Math.max(0, Math.sin(time * 0.21 + r.phase * 2)) * 0.3 * calm;
        const scream = clamp(st.airtime * 1.2 + (inversion ? 0.7 : 0), 0, 1) * (r.brave ? 1 : 0.6);
        const tz = 0.13 + lean * 0.4;
        const headY = 1.355 * k + bob, headZ = 0.105 + lean;
        const own = r.you && pov;

        e.set(-lean * 1.2, 0, 0);
        qh.setFromEuler(e);
        if (own) {
          for (const mesh of [parts.torso, parts.chest, parts.neck, parts.head, parts.hair, parts.long, parts.cap, parts.mouth, parts.shades]) hide(mesh, i);
          for (let h = 0; h < 2; h++) for (const mesh of [parts.upper, parts.shoulder, parts.elbow, parts.fore]) hide(mesh, i * 2 + h);
          hide(parts.handR, i);
          hide(parts.handL, i);
        } else {
          put(r.long ? parts.chest : parts.torso, i, 0, 0.935 * k + bob, tz, k, k, k, qh);
          hide(r.long ? parts.torso : parts.chest, i);
          segment(parts.neck, i, 0, 1.19 * k + bob, tz, 0, headY - 0.05, headZ, 0.047);
          e.set(-lean + (scream > 0.4 ? 0.12 : 0), yaw, Math.sin(time * 2.1 + r.phase) * 0.05);
          qh.setFromEuler(e);
          put(parts.head, i, 0, headY, headZ, 1, 1, 1, qh);
          const hx = (ox, oy, oz) => p.set(ox, oy, oz).applyQuaternion(qh).add(a.set(0, headY, headZ));
          put(parts.hair, i, 0, headY, headZ, 1, 1, 1, qh);
          if (r.long) {
            // long hair streams out behind with speed
            e.set(-lean + speed * 0.9 + Math.sin(time * 21 + r.phase) * 0.14 * speed, yaw * 0.6, Math.sin(time * 13 + r.phase) * 0.1 * speed);
            qHair.setFromEuler(e);
            put(parts.long, i, 0, headY - 0.1 + speed * 0.05, headZ + 0.085 + speed * 0.08, 1, 1, 1, qHair);
          } else hide(parts.long, i);
          if (r.cap) put(parts.cap, i, 0, headY, headZ, 1, 1, 1, qh); else hide(parts.cap, i);
          // the lips are painted on; a mouth only opens when someone screams
          if (scream > 0.12) { hx(0, -0.068, -0.083); put(parts.mouth, i, p.x, p.y, p.z, 0.019 + scream * 0.006, 0.004 + scream * 0.02, 0.01, qh); } else hide(parts.mouth, i);
          if (r.shades) { hx(0, 0.002, -0.102); put(parts.shades, i, p.x, p.y, p.z, 1, 1, 1, qh); } else hide(parts.shades, i);

          for (let h = 0; h < 2; h++) {
            const sx = h ? 1 : -1, j = i * 2 + h;
            const up = r.arms[h];
            const wave = Math.sin(time * 9 + r.phase + h * 2) * 0.05 * up;
            const shx = sx * 0.19 * k, shy = 1.115 * k + bob, shz = tz;
            const ex = sx * mix(0.265, 0.37, up) + wave * 0.5, ey = mix(0.92, 1.35, up) + bob, ez = mix(-0.02, 0.07, up);
            const hX = sx * mix(0.13, 0.4, up) + wave, hY = mix(1.04, 1.66, up) + bob, hZ = mix(-0.325, -0.01, up) + wave * 0.6;
            put(parts.shoulder, j, shx, shy, shz, 0.054, 0.054, 0.054);
            segment(parts.upper, j, shx, shy, shz, ex, ey, ez, 0.053);
            put(parts.elbow, j, ex, ey, ez, 0.035, 0.035, 0.035);
            // the hand carries on from the forearm: palm down over the bar, palm forward when the arm is up
            along.set(hX - ex, hY - ey, hZ - ez).normalize();
            back.set(0, 1 - up, up);
            back.addScaledVector(along, -back.dot(along)).normalize();
            side.crossVectors(along, back);
            const wx = hX - along.x * 0.048, wy = hY - along.y * 0.048, wz = hZ - along.z * 0.048;
            segment(parts.fore, j, ex, ey, ez, wx, wy, wz, 0.039);
            local.makeBasis(side, along, back).setPosition(wx, wy, wz);
            (h ? parts.handR : parts.handL).setMatrixAt(i, m.multiplyMatrices(base, local));
          }
        }
        // legs are always there
        put(parts.pelvis, i, 0, 0.7, 0.1, 0.175, 0.1, 0.14);
        for (let h = 0; h < 2; h++) {
          const sx = h ? 1 : -1, j = i * 2 + h;
          const kick = Math.sin(time * 3 + r.phase + h * 3) * 0.015 * st.airtime;
          segment(parts.thigh, j, sx * 0.095, 0.7, 0.06, sx * 0.125, 0.718 + kick, -0.36, 0.083);
          // shorts end above the knee: bare legs are skin, not fabric
          put(r.shorts ? parts.bareKnee : parts.knee, j, sx * 0.125, 0.718 + kick, -0.365, 0.053, 0.053, 0.053);
          segment(r.shorts ? parts.bareShin : parts.shin, j, sx * 0.125, 0.718 + kick, -0.37, sx * 0.13, 0.35, -0.455, 0.062);
          hide(r.shorts ? parts.knee : parts.bareKnee, j);
          hide(r.shorts ? parts.shin : parts.bareShin, j);
          put(parts.shoe, j, sx * 0.13, 0.32, -0.5, 1, 1, 1);
        }
      }
    },
  };
}
