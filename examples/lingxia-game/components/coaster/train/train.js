// The train: four open cars with lofted shells, padded lap bars and wheels that wrap the rails, fifteen other
// riders who throw their arms up when the floor drops away, and you in the front-left seat.
import * as THREE from 'three/webgpu';
import { Fn, positionGeometry, normalGeometry, vec3, vec2, float, mix, smoothstep, abs, step, attribute, fract, mx_noise_float } from 'three/tsl';
import { loft, superellipse, rounded, rod, merge } from './shapes.js';
import { createHands } from './hands.js';
import { loadMesh } from '../core/baked.js';
import { createRiders } from './riders.js';
import { ROWS, SIDES } from './seats.js';
import { makeFrame } from '../track/mesh.js';
import { RIDE } from '../track/layout.js';
import { canvasTexture } from '../core/textures.js';
import { QUALITY, moving, tunnelAO } from '../core/gpu.js';
import { paint, bake, Parts } from '../core/kit.js';
import { bumped } from '../people/materials.js';


const lin = (hex) => { const c = new THREE.Color(hex); return vec3(c.r, c.g, c.b); };

function logoTexture() {
  return canvasTexture(512, 256, (g, w, h) => {
    g.clearRect(0, 0, w, h);
    // a comet and its tail
    const grad = g.createLinearGradient(40, 60, 380, 60);
    grad.addColorStop(0, 'rgba(255,255,255,0)');
    grad.addColorStop(1, 'rgba(255,255,255,1)');
    g.strokeStyle = grad;
    g.lineCap = 'round';
    for (const [y, width] of [[44, 10], [66, 18], [90, 8]]) {
      g.lineWidth = width;
      g.beginPath();
      g.moveTo(60, y + 8);
      g.quadraticCurveTo(240, y - 20, 400, y + 2);
      g.stroke();
    }
    g.fillStyle = '#d6101c';
    g.strokeStyle = '#fff';
    g.lineWidth = 8;
    g.beginPath();
    g.arc(418, 64, 40, 0, Math.PI * 2);
    g.fill();
    g.stroke();
    g.font = 'italic 900 70px "Trebuchet MS", "Segoe UI", sans-serif';
    g.textAlign = 'center';
    g.lineJoin = 'round';
    g.lineWidth = 16;
    g.strokeStyle = '#fff';
    g.strokeText('CRIMSON COMET', w / 2, 186, w - 24);
    g.fillStyle = '#d6101c';
    g.fillText('CRIMSON COMET', w / 2, 186, w - 24);
  });
}

const FINISH = {
  blue: [0x1257c9, 0.3, 0.1], seat: [0x1b2231, 0.62, 0], piping: [0xd6101c, 0.42, 0], pad: [0x121316, 0.72, 0],
  chrome: [0xe2e6ec, 0.18, 0.95], chassis: [0x2c3038, 0.5, 0.65], wheel: [0x2a2320, 0.7, 0.05], floor: [0x3a3d44, 0.85, 0.2],
};

function bodyMaterial() {
  const Paint = QUALITY.name === 'high' ? THREE.MeshPhysicalNodeMaterial : THREE.MeshStandardNodeMaterial;
  const body = new Paint({ roughness: 0.28, metalness: 0.08 });
  if (body.isMeshPhysicalNodeMaterial) { body.clearcoat = 0.8; body.clearcoatRoughness = 0.12; }
  // yellow with a blue flank stripe and white pin lines
  body.colorNode = Fn(() => {
    const y = positionGeometry.y, side = smoothstep(0.55, 0.8, abs(normalGeometry.x));
    const col = lin(0xffbe0b).toVar();
    const blue = smoothstep(0.405, 0.41, y).mul(smoothstep(0.545, 0.54, y)).mul(side);
    const white = smoothstep(0.37, 0.375, y).mul(smoothstep(0.58, 0.575, y)).mul(side);
    col.assign(mix(col, lin(0xf6f4ee), white));
    col.assign(mix(col, lin(0x1257c9), blue));
    return col;
  })();
  // a ride that has run all season: panel seams, rows of fasteners, road dust low down and uneven polish
  const p = positionGeometry;
  const side = smoothstep(0.55, 0.8, abs(normalGeometry.x));
  const seam = smoothstep(0.007, 0.002, abs(p.z.add(0.52))).add(smoothstep(0.007, 0.002, abs(p.z.sub(0.46)))).mul(side);
  const bolt = (height) => smoothstep(0.0105, 0.0075, vec2(fract(p.z.div(0.145)).sub(0.5).mul(0.145), p.y.sub(height)).length()).mul(side);
  const bolts = bolt(0.285).add(bolt(0.69));
  const dust = smoothstep(0.42, 0.24, p.y).mul(mx_noise_float(p.mul(vec3(9, 26, 9))).mul(0.5).add(0.5));
  const streak = mx_noise_float(p.mul(vec3(46, 5, 46))).mul(0.06);
  const paintColour = body.colorNode;
  body.colorNode = paintColour.mul(float(1).sub(seam.mul(0.72)).add(streak))
    .mul(mix(vec3(1, 1, 1), vec3(0.62, 0.56, 0.48), dust.mul(0.7)))
    .add(vec3(0.34, 0.34, 0.36).sub(paintColour.mul(0.5)).mul(bolts));
  body.roughnessNode = float(0.27).add(mx_noise_float(p.mul(13)).mul(0.09)).add(dust.mul(0.35)).add(mx_noise_float(p.mul(vec3(170, 12, 6))).mul(0.07)).clamp(0.12, 0.8);
  body.normalNode = bumped(mx_noise_float(p.mul(85)).mul(0.00016).sub(seam.mul(0.0012)).add(bolts.mul(0.002)));
  body.aoNode = tunnelAO;
  return body;
}

/** The train's other surfaces from the vertex colours: grained vinyl and foam, smudged chrome, worn paint. */
function trimMaterial() {
  const m = new THREE.MeshStandardNodeMaterial();
  const colour = attribute('color', 'vec3');
  const surf = attribute('surf', 'vec3');
  const p = positionGeometry;
  const soft = step(0.38, surf.x).mul(step(surf.y, 0.1));        // seats, pads, piping
  const grain = mx_noise_float(p.mul(260));
  const wear = mx_noise_float(p.mul(14));
  m.colorNode = colour.mul(float(1).add(wear.mul(0.09)).add(grain.mul(soft).mul(0.12)));
  m.roughnessNode = surf.x.add(mx_noise_float(p.mul(vec3(38, 38, 11))).mul(0.13)).add(wear.mul(0.06)).clamp(0.08, 0.95);
  m.metalnessNode = surf.y;
  m.normalNode = bumped(grain.mul(soft).mul(0.00042).add(mx_noise_float(p.mul(31)).mul(soft).mul(0.0016)));
  m.aoNode = tunnelAO;
  return m;
}

/** All static parts of a car, merged by material. */
/** A car's shell, its seats and its finish, each a task of its own through `stage(label, fn)`. */
async function carParts(front, stage) {
  const car = front ? 'train front car' : 'train rear car';
  const parts = { body: [], blue: [], seat: [], piping: [], pad: [], chrome: [], chassis: [], wheel: [], floor: [] };
  const add = (name, g) => parts[name].push(g);

  await stage(`${car} shell`, () => {
    // side walls
    const wall = (side) => {
      const profile = [
        [0.73, 0.22], [0.80, 0.205], [0.865, 0.235], [0.895, 0.32], [0.905, 0.46], [0.898, 0.6], [0.875, 0.7],
        [0.835, 0.752], [0.79, 0.772], [0.745, 0.752], [0.725, 0.70], [0.715, 0.55], [0.718, 0.35],
      ];
      const shape = (k, dy) => profile.map(([x, y]) => [side * (0.8 + (x - 0.8) * k), 0.48 + (y - 0.48) * k + dy]);
      const secs = [
        { z: -1.04, points: shape(0.82, -0.02) }, { z: -0.99, points: shape(1, 0) }, { z: -0.55, points: shape(1, 0) },
        { z: -0.05, points: shape(0.96, -0.05) }, { z: 0.45, points: shape(1, 0.015) }, { z: 1.08, points: shape(1, 0.03) },
        { z: 1.16, points: shape(0.8, 0.01) },
      ];
      return loft(secs);
    };
    add('body', wall(1));
    add('body', wall(-1));
    // back panel and front bulkhead
    add('body', rounded(1.62, 0.56, 0.1, 0.05, 0, 0.47, 1.13));
    if (front) {
      const nose = [
        [-1.0, 0.895, 0.2, 0.74], [-1.12, 0.885, 0.2, 0.705], [-1.27, 0.835, 0.2, 0.645], [-1.42, 0.73, 0.21, 0.565],
        [-1.54, 0.57, 0.23, 0.49], [-1.63, 0.36, 0.26, 0.42], [-1.665, 0.12, 0.3, 0.37],
      ].map(([z, w, lo, hi]) => ({ z, points: superellipse(0, (lo + hi) / 2, w, (hi - lo) / 2, 3.4, 40) }));
      add('body', loft(nose));
      // headlamp and a chrome bumper
      add('chrome', new THREE.SphereGeometry(0.075, 20, 14).scale(1, 0.72, 0.6).translate(0, 0.37, -1.655));
      add('chrome', rod([-0.55, 0.25, -1.5], [0.55, 0.25, -1.5], 0.032));
    } else {
      add('body', rounded(1.62, 0.44, 0.12, 0.05, 0, 0.4, -0.99));
    }
    add('floor', rounded(1.5, 0.07, 2.14, 0.02, 0, 0.225, 0.06));
    add('chrome', rod([-0.7, 0.268, -0.82], [0.7, 0.268, -0.82], 0.012));
    // chassis, axles, coupler
    add('chassis', rounded(0.42, 0.15, 2.0, 0.04, 0, 0.12, 0.05));
    add('chassis', rod([0, 0.12, 1.0], [0, 0.12, 1.45], 0.055));
    for (const z of [-0.74, 0.82]) {
      add('chassis', rounded(1.34, 0.08, 0.2, 0.03, 0, 0.16, z));
      for (const side of [-1, 1]) {
        const rail = side * (RIDE.gauge / 2);
        for (const dz of [-0.14, 0.14]) {
          const run = new THREE.CylinderGeometry(0.115, 0.115, 0.09, 24).rotateZ(Math.PI / 2).translate(rail, 0.195, z + dz);
          add('wheel', run);
          add('chrome', new THREE.CylinderGeometry(0.045, 0.045, 0.105, 14).rotateZ(Math.PI / 2).translate(rail, 0.195, z + dz));
        }
        add('wheel', new THREE.CylinderGeometry(0.075, 0.075, 0.07, 20).translate(rail + side * 0.158, 0.0, z));
        add('wheel', new THREE.CylinderGeometry(0.062, 0.062, 0.07, 18).rotateZ(Math.PI / 2).translate(rail, -0.142, z));
        // yoke that wraps the rail
        add('chassis', rounded(0.05, 0.42, 0.13, 0.015, rail + side * 0.25, 0.03, z));
        add('chassis', rounded(0.2, 0.04, 0.1, 0.012, rail + side * 0.16, -0.19, z));
        add('blue', rounded(0.17, 0.09, 0.54, 0.04, rail + side * 0.16, 0.265, z));
      }
    }
  });
  // seats and lap bars
  await stage(`${car} seats`, () => {
    for (let r = 0; r < ROWS.length; r++) {
      const z = ROWS[r];
      for (let s = 0; s < SIDES.length; s++) {
        const x = SIDES[s];
        add('seat', rounded(0.5, 0.11, 0.46, 0.05, x, 0.585, z + 0.01));
        add('chassis', rounded(0.34, 0.3, 0.3, 0.04, x, 0.4, z + 0.08));
        const own = front && r === 0 && s === 0;      // your own backrest is its own mesh, hidden in first person
        if (!own) {
          add('seat', rounded(0.5, 0.76, 0.11, 0.055, x, 0.99, z + 0.27, 0.13));
          add('seat', rounded(0.3, 0.22, 0.11, 0.055, x, 1.42, z + 0.33, 0.08));
          add('piping', rod([x - 0.2, 1.355, z + 0.3], [x + 0.2, 1.355, z + 0.3], 0.018));
          for (const side of [-1, 1]) add('seat', rounded(0.07, 0.5, 0.16, 0.035, x + side * 0.235, 0.95, z + 0.235, 0.13));
        }
        add('seat', rounded(0.07, 0.14, 0.4, 0.035, x - 0.24, 0.64, z + 0.03));
        add('seat', rounded(0.07, 0.14, 0.4, 0.035, x + 0.24, 0.64, z + 0.03));
        // padded roller with a red vinyl top, the grab bar, and the arm down to its pivot
        const ry = 0.905, rz = z - 0.265;
        add('pad', new THREE.CylinderGeometry(0.088, 0.088, 0.44, 28).rotateZ(Math.PI / 2).translate(x, ry, rz));
        add('pad', new THREE.SphereGeometry(0.088, 24, 12).scale(0.5, 1, 1).translate(x - 0.22, ry, rz));
        add('pad', new THREE.SphereGeometry(0.088, 24, 12).scale(0.5, 1, 1).translate(x + 0.22, ry, rz));
        add('piping', new THREE.CylinderGeometry(0.0905, 0.0905, 0.2, 28, 1, true, -0.2, 2.2).rotateZ(Math.PI / 2).translate(x, ry, rz));
        for (const dx of [-0.11, 0.11]) add('chrome', new THREE.TorusGeometry(0.0895, 0.005, 8, 32).rotateY(Math.PI / 2).translate(x + dx, ry, rz));
        add('chrome', rod([x - 0.215, 1.03, z - 0.33], [x + 0.215, 1.03, z - 0.33], 0.019, 16));
        for (const side of [-1, 1]) {
          add('chrome', rod([x + side * 0.215, 1.03, z - 0.33], [x + side * 0.238, 0.935, z - 0.285], 0.017));
        }
        add('chassis', rod([x, ry - 0.07, rz - 0.04], [x, 0.58, z - 0.47], 0.034));
        add('chassis', rod([x, 0.58, z - 0.47], [x, 0.27, z - 0.5], 0.04));
        add('chassis', rounded(0.14, 0.09, 0.14, 0.03, x, 0.29, z - 0.5));
      }
    }
  });
  return stage(`${car} finish`, () => {
    const trim = [];
    for (const [name, list] of Object.entries(parts)) {
      if (name === 'body' || !list.length) continue;
      const [colour, rough, metal] = FINISH[name];
      trim.push(paint(merge(list), colour, { rough, metal }));
    }
    return { body: merge(parts.body), trim: bake(trim) };
  });
}

/** `stage(label, fn)` runs each part as a task of its own. */
export async function createTrain({ scene, ride, stage }) {
  const body = bodyMaterial(), trim = trimMaterial();
  const frontParts = await carParts(true, stage);
  const rearParts = await carParts(false, stage);
  const cars = [];
  const train = new THREE.Group();
  train.name = 'train';
  scene.add(train);

  for (let i = 0; i < RIDE.cars; i++) {
    const car = new THREE.Group();
    car.matrixAutoUpdate = false;
    if (i === 0) {
      for (const [geo, mat] of [[frontParts.body, body], [frontParts.trim, trim]]) {
        const mesh = new THREE.Mesh(geo, mat);
        mesh.castShadow = true;
        mesh.receiveShadow = true;
        car.add(mesh);
      }
    }
    train.add(car);
    cars.push(car);
  }
  // The rear cars share their meshes: one instanced draw per material, placed from the cars' matrices.
  const rear = [[rearParts.body, body], [rearParts.trim, trim]].map(([geo, mat]) => {
    const mesh = new THREE.InstancedMesh(geo, mat, RIDE.cars - 1);
    mesh.castShadow = true;
    mesh.receiveShadow = true;
    train.add(mesh);
    return mesh;
  });

  // the comet badge lies on the nose
  const badgeTex = logoTexture();
  const badge = new THREE.Mesh(new THREE.PlaneGeometry(0.62, 0.31, 12, 8), // cut out, not blended: a blended decal gets the wrong velocity and smears on the cameras that ride along
    new THREE.MeshStandardNodeMaterial({ map: badgeTex, alphaTest: 0.5, roughness: 0.3, polygonOffset: true, polygonOffsetFactor: -2, polygonOffsetUnits: -2 }));
  {
    const p = badge.geometry.attributes.position;
    const top = (z) => {
      const table = [[-1.0, 0.74], [-1.12, 0.705], [-1.27, 0.645], [-1.42, 0.565], [-1.54, 0.49]];
      for (let i = 1; i < table.length; i++) {
        if (z >= table[i][0]) {
          const k = (z - table[i - 1][0]) / (table[i][0] - table[i - 1][0]);
          return table[i - 1][1] + (table[i][1] - table[i - 1][1]) * k;
        }
      }
      return 0.49;
    };
    for (let i = 0; i < p.count; i++) {
      const x = p.getX(i), v = p.getY(i);
      // lettering reads from in front of the train, where the cameras and the crowd are
      const z = -1.24 + v * 0.9;
      p.setXYZ(i, -x, top(z) + 0.006 - Math.abs(x) ** 3 * 0.02, z);
    }
    badge.geometry.computeVertexNormals();
    badge.material.aoNode = tunnelAO;
    badge.material.side = THREE.DoubleSide;
    badge.receiveShadow = true;
  }
  cars[0].add(badge);

  // your backrest, hidden in first person
  const ownBack = new THREE.Group();
  {
    const x = SIDES[0], z = ROWS[0];
    const parts = new Parts();
    parts.push(merge([rounded(0.5, 0.76, 0.11, 0.055, x, 0.99, z + 0.27, 0.13), rounded(0.3, 0.22, 0.11, 0.055, x, 1.42, z + 0.33, 0.08)]), 0x1b2231, { rough: 0.62 });
    parts.push(rod([x - 0.2, 1.355, z + 0.3], [x + 0.2, 1.355, z + 0.3], 0.018), 0xd6101c, { rough: 0.42 });
    ownBack.add(parts.mesh());
  }
  cars[0].add(ownBack);

  const rightHand = await loadMesh('public/coaster/hand.bin');
  const hands = await stage('train hands', () => createHands({ right: rightHand, shirt: 0x1f7ae0 }));
  hands.right.position.set(SIDES[0] + 0.128, 1.03, ROWS[0] - 0.33);
  hands.left.position.set(SIDES[0] - 0.128, 1.03, ROWS[0] - 0.33);
  cars[0].add(hands.group);

  const riders = await stage('train riders', () => createRiders({ scene: train, cars, ride }));

  const frame = makeFrame(), ahead = makeFrame(), behind = makeFrame();
  const fwd = new THREE.Vector3(), up = new THREE.Vector3(), right = new THREE.Vector3(), back = new THREE.Vector3();
  const track = ride.track;

  function place() {
    for (let i = 0; i < cars.length; i++) {
      const s = ride.state.s - i * RIDE.carSpacing;
      track.frame(s, frame);
      track.frame(s + 0.9, ahead);
      track.frame(s - 0.9, behind);
      fwd.subVectors(ahead.pos, behind.pos).normalize();
      up.copy(frame.up).addScaledVector(fwd, -frame.up.dot(fwd)).normalize();
      right.crossVectors(fwd, up);
      back.copy(fwd).negate();
      cars[i].matrix.makeBasis(right, up, back).setPosition(frame.pos);
      cars[i].matrixWorldNeedsUpdate = true;
      if (i > 0) for (const mesh of rear) mesh.setMatrixAt(i - 1, cars[i].matrix);
    }
    for (const mesh of rear) {
      mesh.instanceMatrix.needsUpdate = true;
      mesh.computeBoundingSphere();
    }
    train.updateMatrixWorld(true);
  }

  let pov = true;
  const api = {
    cars,
    riders,
    place,
    /** First person hides your own head and torso and shows the modelled hands. */
    setPOV(on) {
      pov = on;
      hands.group.visible = on;
      ownBack.visible = !on;
      badge.visible = !on;              // from the seat the lettering is upside down
      riders.setPOV(on);
    },
    update(dt, time) {
      place();
      riders.update(dt, time);
      if (pov) {
        // knuckles tighten and the hands ride the vibration a touch
        const j = Math.sin(time * 61) * 0.0006 * Math.min(1, ride.state.v / 20);
        hands.right.position.y = 1.03 + j;
        hands.left.position.y = 1.03 - j;
      }
    },
  };
  moving(train);
  api.setPOV(true);
  place();
  return api;
}
