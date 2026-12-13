// Meshes baked by scripts/bake-meshes.mjs: meshing them takes seconds of page time on a phone.
// Layout: u32 vertices, u32 indices, u32 has colours; f32 positions, f32 normals, u16 indices (padded to 4), u8 colours.
import * as THREE from 'three/webgpu';

/** The geometry `bake-meshes.mjs` wrote to `url`. */
export async function loadMesh(url) {
  const response = await fetch(url);
  if (!response.ok) throw new Error(`${url}: HTTP ${response.status}`);
  const buffer = await response.arrayBuffer();
  const [vertices, indices, colours] = new Uint32Array(buffer, 0, 3);
  const at = 12, indexBytes = Math.ceil((indices * 2) / 4) * 4;
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute('position', new THREE.BufferAttribute(new Float32Array(buffer, at, vertices * 3), 3));
  geometry.setAttribute('normal', new THREE.BufferAttribute(new Float32Array(buffer, at + vertices * 12, vertices * 3), 3));
  geometry.setIndex(new THREE.BufferAttribute(new Uint16Array(buffer, at + vertices * 24, indices), 1));
  if (colours) {
    const bytes = new Uint8Array(buffer, at + vertices * 24 + indexBytes, vertices * 3);
    const colour = new Float32Array(vertices * 3);
    for (let i = 0; i < colour.length; i++) colour[i] = bytes[i] / 255;
    geometry.setAttribute('color', new THREE.BufferAttribute(colour, 3));
  }
  return geometry;
}
