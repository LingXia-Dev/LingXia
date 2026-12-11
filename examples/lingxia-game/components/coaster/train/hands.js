// Your own hands on the grab bar: the baked right hand (hand-mesh.js), mirrored, tinted like skin with warmer
// knuckles and fingertips, with sleeves, a wristband and a watch.
import * as THREE from 'three/webgpu';
import { Fn, positionGeometry, mx_noise_float, vec3, attribute, mix, float } from 'three/tsl';
import { tunnelAO } from '../core/gpu.js';
import { Parts } from '../core/kit.js';

function mirrored(geometry) {
  const g = geometry.clone();
  const p = g.attributes.position, n = g.attributes.normal;
  for (let i = 0; i < p.count; i++) {
    p.setX(i, -p.getX(i));
    n.setX(i, -n.getX(i));
  }
  const idx = g.index.array;
  for (let i = 0; i < idx.length; i += 3) { const t = idx[i + 1]; idx[i + 1] = idx[i + 2]; idx[i + 2] = t; }
  return g;
}

/** Both hands on the grab bar, from the baked right one. */
export function createHands({ right, shirt = 0x1f7ae0 }) {
  const left = mirrored(right);

  const skin = new THREE.MeshStandardNodeMaterial({ roughness: 0.52, metalness: 0 });
  skin.colorNode = Fn(() => {
    const base = attribute('color', 'vec3');
    const p = positionGeometry;
    const mottle = mx_noise_float(p.mul(140)).mul(0.07).add(mx_noise_float(p.mul(460)).mul(0.05));
    return base.mul(float(1).add(mottle)).add(vec3(mx_noise_float(p.mul(55)).mul(0.03), 0, 0));
  })();
  skin.aoNode = tunnelAO;
  const cloth = new THREE.MeshStandardNodeMaterial({ color: shirt, roughness: 0.85 });
  const band = new THREE.MeshStandardNodeMaterial({ color: 0xff3d8b, roughness: 0.6 });
  const strap = new THREE.MeshStandardNodeMaterial({ color: 0x23252b, roughness: 0.55 });
  const steel = new THREE.MeshStandardNodeMaterial({ color: 0xcfd4dc, roughness: 0.25, metalness: 0.9 });
  const dial = new THREE.MeshStandardNodeMaterial({ color: 0x9fd8ff, roughness: 0.08, metalness: 0.5 });
  for (const m of [cloth, band, strap, steel, dial]) m.aoNode = tunnelAO;

  const group = new THREE.Group();
  const make = (geo, side) => {
    const g = new THREE.Group();
    const mesh = new THREE.Mesh(geo, skin);
    mesh.castShadow = true;
    mesh.receiveShadow = true;
    g.add(mesh);
    // short sleeve near the elbow
    const sleeve = new THREE.Mesh(new THREE.CylinderGeometry(0.047, 0.056, 0.13, 20, 1, true), cloth);
    sleeve.position.set(side * 0.09, -0.068, 0.375);
    sleeve.lookAt(side * 0.2, -0.2, 0.7);
    sleeve.rotateX(Math.PI / 2);
    sleeve.material.side = THREE.DoubleSide;
    sleeve.castShadow = true;
    g.add(sleeve);
    return g;
  };
  const r = make(right, 1), l = make(left, -1);

  // a park wristband on the right wrist, a watch on the left
  const wristDir = new THREE.Vector3(0.024, -0.022, 0.072).normalize();
  const q = new THREE.Quaternion().setFromUnitVectors(new THREE.Vector3(0, 0, 1), wristDir);
  const ring = new THREE.Mesh(new THREE.TorusGeometry(0.0278, 0.0032, 8, 36), band);
  ring.position.set(0.016, 0.019, 0.128);
  ring.quaternion.copy(q);
  ring.scale.set(1.06, 0.9, 2.2);
  r.add(ring);

  const watch = new THREE.Group();
  const st = new THREE.Mesh(new THREE.TorusGeometry(0.0286, 0.0036, 8, 36), strap);
  st.scale.set(1.06, 0.9, 2.6);
  const face = new THREE.Mesh(new THREE.CylinderGeometry(0.0155, 0.0155, 0.008, 28), strap);
  face.position.y = 0.0285;
  const glass = new THREE.Mesh(new THREE.CylinderGeometry(0.0128, 0.0128, 0.002, 28), dial);
  const bezel = new THREE.Mesh(new THREE.TorusGeometry(0.0142, 0.0017, 8, 32).rotateX(Math.PI / 2), steel);
  bezel.position.y = 0.0332;
  glass.position.y = 0.0333;
  const hour = new THREE.Mesh(new THREE.BoxGeometry(0.0016, 0.001, 0.009), strap);
  hour.position.set(0, 0.0346, -0.004);
  const minute = new THREE.Mesh(new THREE.BoxGeometry(0.012, 0.001, 0.0013), strap);
  minute.position.set(0.005, 0.0346, 0);
  watch.add(st, face, glass, bezel, hour, minute);
  watch.position.set(-0.015, 0.0195, 0.126);
  watch.quaternion.setFromUnitVectors(new THREE.Vector3(0, 0, 1), new THREE.Vector3(-wristDir.x, wristDir.y, wristDir.z));
  l.add(watch);

  // sleeve, band and watch fold into one kit mesh per hand: double-sided and casting, as the sleeve was
  for (const side of [r, l]) {
    side.updateMatrixWorld(true);
    const inverse = side.matrixWorld.clone().invert();
    const parts = new Parts(), loose = [];
    side.traverse((o) => {
      if (!o.isMesh || o.material === skin) return;
      const matrix = new THREE.Matrix4().multiplyMatrices(inverse, o.matrixWorld);
      parts.push(o.geometry, o.material.color.getHex(), { rough: o.material.roughness, metal: o.material.metalness, matrix });
      loose.push(o);
    });
    for (const o of loose) o.removeFromParent();
    side.remove(...side.children.filter((o) => o.isGroup && !o.getObjectsByProperty('isMesh', true).length));
    side.add(parts.mesh({ double: true, receive: false }));
  }

  group.add(r, l);
  return { group, right: r, left: l };
}
