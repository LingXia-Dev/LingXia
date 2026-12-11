// Bakes the rider's right hand into public/coaster/hand.bin: meshing it takes seconds of page time
// on a phone. Run after changing components/coaster/train/hand-mesh.js: `npm run bake`.
// Layout: u32 vertices, u32 indices; f32 positions, f32 normals, u16 indices (padded to 4), u8 colours.
import { writeFileSync } from 'node:fs';
import { buildRightHand } from '../components/coaster/train/hand-mesh.js';

const geometry = buildRightHand();
const position = geometry.attributes.position.array;
const normal = geometry.attributes.normal.array;
const colour = geometry.attributes.color.array;
const index = geometry.index.array;
const vertices = position.length / 3;
const indexBytes = Math.ceil((index.length * 2) / 4) * 4;
const out = new ArrayBuffer(8 + vertices * 24 + indexBytes + vertices * 3);
const head = new Uint32Array(out, 0, 2);
head[0] = vertices;
head[1] = index.length;
new Float32Array(out, 8, vertices * 3).set(position);
new Float32Array(out, 8 + vertices * 12, vertices * 3).set(normal);
new Uint16Array(out, 8 + vertices * 24, index.length).set(index);
const bytes = new Uint8Array(out, 8 + vertices * 24 + indexBytes, vertices * 3);
for (let i = 0; i < bytes.length; i++) bytes[i] = Math.round(Math.min(1, Math.max(0, colour[i])) * 255);
writeFileSync(new URL('../public/coaster/hand.bin', import.meta.url), new Uint8Array(out));
console.log(`hand.bin: ${vertices} vertices, ${index.length} indices, ${out.byteLength} bytes`);
