// Bakes the coaster's surface-net meshes into public/coaster/*.bin: meshing them takes seconds of page
// time on a phone. Run after changing a *-mesh.js module: `npm run bake`.
// Layout: u32 vertices, u32 indices, u32 has colours; f32 positions, f32 normals, u16 indices (padded to 4), u8 colours.
import { writeFileSync } from 'node:fs';
import { buildRightHand } from '../components/coaster/train/hand-mesh.js';
import { horseGeometry } from '../components/coaster/park/horse-mesh.js';

function bake(name, geometry) {
  const position = geometry.attributes.position.array;
  const normal = geometry.attributes.normal.array;
  const colour = geometry.attributes.color?.array;
  const index = geometry.index.array;
  const vertices = position.length / 3;
  if (vertices > 65535) throw new Error(`${name}: ${vertices} vertices do not fit u16 indices`);
  const indexBytes = Math.ceil((index.length * 2) / 4) * 4;
  const out = new ArrayBuffer(12 + vertices * 24 + indexBytes + (colour ? vertices * 3 : 0));
  new Uint32Array(out, 0, 3).set([vertices, index.length, colour ? 1 : 0]);
  new Float32Array(out, 12, vertices * 3).set(position);
  new Float32Array(out, 12 + vertices * 12, vertices * 3).set(normal);
  new Uint16Array(out, 12 + vertices * 24, index.length).set(index);
  if (colour) {
    const bytes = new Uint8Array(out, 12 + vertices * 24 + indexBytes, vertices * 3);
    for (let i = 0; i < bytes.length; i++) bytes[i] = Math.round(Math.min(1, Math.max(0, colour[i])) * 255);
  }
  writeFileSync(new URL(`../public/coaster/${name}.bin`, import.meta.url), new Uint8Array(out));
  console.log(`${name}.bin: ${vertices} vertices, ${index.length} indices, ${out.byteLength} bytes`);
}

bake('hand', buildRightHand());
bake('horse', horseGeometry());
