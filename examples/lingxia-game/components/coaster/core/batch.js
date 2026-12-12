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
