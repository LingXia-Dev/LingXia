// Fewer draws for kit-material parts: still scenery merged by place, moving parts batched. A draw's JS, not its
// triangles, is what a phone without a JIT runs out of.
import * as THREE from 'three/webgpu';
import { mergeGeometries } from 'three/addons/utils/BufferGeometryUtils.js';
import { kitMaterial } from './kit.js';

const CELL = 150;

const signature = (g) => Object.entries(g.attributes)
  .map(([k, a]) => `${k}:${a.array.constructor.name}:${a.itemSize}:${a.normalized}`).sort().join() + (g.index ? ':indexed' : '');

/** Merges every still kit mesh of `scene` that shares material, layers, shadow flags and attributes with others in its cell. */
export function batchStatic(scene) {
  const kit = new Set([kitMaterial(false), kitMaterial(true)]);
  const groups = new Map();
  const centre = new THREE.Vector3();
  scene.updateMatrixWorld(true);
  scene.traverse((o) => {
    if (!o.isMesh || o.isInstancedMesh || o.isBatchedMesh || !kit.has(o.material)) return;
    // moving things, anything carrying children, and mirrored placements (their winding would flip) stay as they are
    if (o.userData.moving || o.children.length || o.matrixWorld.determinant() < 0) return;
    o.geometry.boundingSphere ?? o.geometry.computeBoundingSphere();
    centre.copy(o.geometry.boundingSphere.center).applyMatrix4(o.matrixWorld);
    const key = [o.material.id, o.layers.mask, o.castShadow, o.receiveShadow, o.visible, signature(o.geometry),
      Math.floor(centre.x / CELL), Math.floor(centre.z / CELL)].join('|');
    if (!groups.has(key)) groups.set(key, []);
    groups.get(key).push(o);
  });
  let merged = 0, parts = 0;
  for (const list of groups.values()) {
    if (list.length < 2) continue;
    const [first] = list;
    const mesh = new THREE.Mesh(mergeGeometries(list.map((o) => o.geometry.clone().applyMatrix4(o.matrixWorld))), first.material);
    mesh.geometry.computeBoundingSphere();
    mesh.layers.mask = first.layers.mask;
    mesh.castShadow = first.castShadow;
    mesh.receiveShadow = first.receiveShadow;
    mesh.visible = first.visible;
    mesh.name = 'scenery';
    mesh.matrixAutoUpdate = false;
    for (const o of list) o.removeFromParent();
    scene.add(mesh);
    merged++;
    parts += list.length;
  }
  return { merged, parts };
}

/**
 * Parts in the kit material that move apart, drawn as one BatchedMesh. `place(i, object)` puts part `i` where
 * `object` stands. Nothing is culled per part: the culling would cost more JS than drawing them.
 */
export function swarm(meshes, name) {
  const [first] = meshes;
  const geometries = meshes.map((m) => m.geometry);
  const vertices = geometries.reduce((n, g) => n + g.attributes.position.count, 0);
  const indices = geometries.reduce((n, g) => n + (g.index?.count ?? 0), 0);
  const mesh = new THREE.BatchedMesh(meshes.length, vertices, indices || undefined, first.material);
  const ids = geometries.map((g) => mesh.addInstance(mesh.addGeometry(g)));
  mesh.castShadow = first.castShadow;
  mesh.receiveShadow = first.receiveShadow;
  mesh.perObjectFrustumCulled = false;
  mesh.sortObjects = false;
  mesh.frustumCulled = false;
  mesh.name = name;
  return {
    mesh,
    place(i, object) {
      object.updateMatrix();
      mesh.setMatrixAt(ids[i], object.matrix);
    },
  };
}

/**
 * Records the still scenery into one BundleGroup per `cell` m square, so three replays each square's draws
 * instead of walking them every pass. Left out: anything moving or `userData.live` (it changes what it draws),
 * transparent or ordered. three does not cull inside a bundle, so each square is culled whole, per pass.
 */
export function bundleStatic(scene, { cell = 200 } = {}) {
  scene.updateMatrixWorld(true);
  const squares = new Map();
  for (const o of [...scene.children]) {
    if (!o.isMesh || o.isBatchedMesh || o.userData.moving || o.userData.live || o.children.length || !o.visible
      || o.renderOrder !== 0 || o.material.transparent) continue;
    const sphere = worldSphere(o);
    const key = `${Math.floor(sphere.center.x / cell)},${Math.floor(sphere.center.z / cell)}`;
    if (!squares.has(key)) {
      const bundle = new THREE.BundleGroup();
      bundle.name = `still ${key}`;
      squares.set(key, { bundle, sphere: sphere.clone() });
      scene.add(bundle);
    }
    const square = squares.get(key);
    square.sphere.union(sphere);
    square.bundle.attach(o);
  }
  const list = [...squares.values()];
  const frustum = new THREE.Frustum(), clip = new THREE.Matrix4();
  const previous = scene.onBeforeRender;
  scene.onBeforeRender = (renderer, s, camera, ...rest) => {
    frustum.setFromProjectionMatrix(clip.multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse), camera.coordinateSystem);
    for (const { bundle, sphere } of list) bundle.visible = frustum.intersectsSphere(sphere);
    previous.call(scene, renderer, s, camera, ...rest);
  };
  return {
    squares: list.length,
    parts: list.reduce((n, { bundle }) => n + bundle.children.length, 0),
    /** Records every square again: lights or quality changed what its draws were recorded with. */
    refresh() {
      for (const { bundle } of list) bundle.needsUpdate = true;
    },
  };
}

function worldSphere(o) {
  if (o.isInstancedMesh) {
    if (o.boundingSphere === null) o.computeBoundingSphere();
    return o.boundingSphere.clone().applyMatrix4(o.matrixWorld);
  }
  if (o.geometry.boundingSphere === null) o.geometry.computeBoundingSphere();
  return o.geometry.boundingSphere.clone().applyMatrix4(o.matrixWorld);
}
