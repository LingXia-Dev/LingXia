// Small procedural textures made at load. Tileable value noise in four channels.
import * as THREE from 'three/webgpu';
import { Rng, smoothstep } from './math.js';
import { cloudVolumeOnGpu, groundNoiseOnGpu } from './noise-gpu.js';

function lattice(period, seed) {
  const rng = new Rng(seed);
  const v = new Float32Array(period * period);
  for (let i = 0; i < v.length; i++) v[i] = rng.next();
  return (x, y) => {
    const xi = Math.floor(x), yi = Math.floor(y);
    const fx = x - xi, fy = y - yi;
    const sx = fx * fx * (3 - 2 * fx), sy = fy * fy * (3 - 2 * fy);
    const at = (i, j) => v[(((j % period) + period) % period) * period + (((i % period) + period) % period)];
    const a = at(xi, yi), b = at(xi + 1, yi), c = at(xi, yi + 1), d = at(xi + 1, yi + 1);
    return a + (b - a) * sx + (c - a) * sy + (a - b - c + d) * sx * sy;
  };
}

let cloudCached = null;
const CLOUD = 48;
const CLOUD_OCTAVES = [[3, 91], [6, 173], [12, 301]];
const CLOUD_SLABS = 4;

/** One octave of tiling cellular noise, z slices `z0` to `z1` of it, into `out`. */
function worleySlab(out, size, cells, seed, z0, z1) {
  let state = seed;
  const random = () => ((state = (state * 16807) % 2147483647) - 1) / 2147483646;
  const points = new Float32Array(cells * cells * cells * 3);
  for (let i = 0; i < points.length; i++) points[i] = random();
  const wrap = (v) => (v + cells) % cells;
  for (let z = z0; z < z1; z++) {
    for (let y = 0; y < size; y++) {
      for (let x = 0; x < size; x++) {
        const px = (x / size) * cells, py = (y / size) * cells, pz = (z / size) * cells;
        const cx = Math.floor(px), cy = Math.floor(py), cz = Math.floor(pz);
        let best = 9;
        for (let dz = -1; dz <= 1; dz++) {
          for (let dy = -1; dy <= 1; dy++) {
            for (let dx = -1; dx <= 1; dx++) {
              const k = (wrap(cx + dx) + (wrap(cy + dy) + wrap(cz + dz) * cells) * cells) * 3;
              const ex = cx + dx + points[k] - px, ey = cy + dy + points[k + 1] - py, ez = cz + dz + points[k + 2] - pz;
              const d = ex * ex + ey * ey + ez * ez;
              if (d < best) best = d;
            }
          }
        }
        out[(z * size + y) * size + x] = Math.max(0, 1 - Math.sqrt(best));
      }
    }
  }
}

/**
 * Builds the cloud volume in slabs, each a task of its own through `stage(label, fn)`: as one task
 * it runs for seconds on a phone. `cloudNoise3D` then answers from the cache.
 */
export async function buildCloudNoise(stage, device) {
  if (cloudCached) return cloudCached;
  const size = CLOUD;
  const computed = device && await stage('cloud noise (compute)', () => cloudVolumeOnGpu(device, size, CLOUD_OCTAVES).catch((e) => {
    console.warn(`[boot] cloud noise compute failed, building it in JS: ${e?.message ?? e}`);
    return null;
  }));
  if (computed) return (cloudCached = cloudTexture(computed, size));
  const octaves = CLOUD_OCTAVES.map(() => new Float32Array(size * size * size));
  for (let o = 0; o < octaves.length; o++) {
    for (let slab = 0; slab < CLOUD_SLABS; slab++) {
      const z0 = (slab * size) / CLOUD_SLABS, z1 = ((slab + 1) * size) / CLOUD_SLABS;
      await stage(`cloud noise ${o * CLOUD_SLABS + slab + 1}/${CLOUD_OCTAVES.length * CLOUD_SLABS}`,
        () => worleySlab(octaves[o], size, CLOUD_OCTAVES[o][0], CLOUD_OCTAVES[o][1], z0, z1));
    }
  }
  const [low, mid, high] = octaves;
  const data = new Uint8Array(size * size * size * 4);
  const byte = (v) => Math.max(0, Math.min(255, Math.round(v * 255 * 1.35)));
  for (let i = 0; i < low.length; i++) {
    data[i * 4] = byte(low[i] * 0.62 + mid[i] * 0.26 + high[i] * 0.12);
    data[i * 4 + 1] = byte(mid[i] * 0.66 + high[i] * 0.34);
    data[i * 4 + 2] = byte(high[i]);
    data[i * 4 + 3] = 255;
  }
  cloudCached = cloudTexture(data, size);
  return cloudCached;
}

function cloudTexture(data, size) {
  const t = new THREE.Data3DTexture(data, size, size, size);
  t.format = THREE.RGBAFormat;
  t.wrapS = t.wrapT = t.wrapR = THREE.RepeatWrapping;
  t.magFilter = t.minFilter = THREE.LinearFilter;
  t.unpackAlignment = 1;
  t.needsUpdate = true;
  return t;
}

/** The cloud volume `buildCloudNoise` made. */
export function cloudNoise3D() {
  if (!cloudCached) throw new Error('cloudNoise3D before buildCloudNoise');
  return cloudCached;
}

let cached = null;
// Per channel: the base lattice period and how many octaves double it.
const GROUND = [[4, 5], [8, 4], [32, 3], [64, 2]];
/** The ground's tiling value noise, a channel per task through `stage(label, fn)`. */
export async function buildNoiseTexture(stage, device) {
  if (cached) return cached;
  const size = 256;
  const computed = device && await stage('ground noise (compute)', () => groundNoiseOnGpu(device, size, GROUND.map(([base, octaves], c) => {
    const layers = [];
    for (let o = 0; o < octaves; o++) layers.push([Math.min(size, base << o), 11 + c * 31 + o * 7, 0.5 ** o]);
    return layers;
  })).catch((e) => {
    console.warn(`[boot] ground noise compute failed, building it in JS: ${e?.message ?? e}`);
    return null;
  }));
  if (computed) return (cached = groundTexture(computed, size));
  const data = new Uint8Array(size * size * 4);
  const channels = GROUND.map(([base, octaves], c) => {
    const layers = [];
    for (let o = 0; o < octaves; o++) {
      const period = Math.min(size, base << o);
      layers.push([lattice(period, 11 + c * 31 + o * 7), period, 0.5 ** o]);
    }
    return layers;
  });
  for (let c = 0; c < 4; c++) {
    await stage(`ground noise ${c + 1}/4`, () => {
      let min = 1e9, max = -1e9;
      const raw = new Float32Array(size * size);
      for (let y = 0; y < size; y++) {
        for (let x = 0; x < size; x++) {
          let sum = 0, norm = 0;
          for (const [fn, period, amp] of channels[c]) {
            sum += fn((x / size) * period, (y / size) * period) * amp;
            norm += amp;
          }
          const v = sum / norm;
          raw[y * size + x] = v;
          min = Math.min(min, v);
          max = Math.max(max, v);
        }
      }
      for (let i = 0; i < raw.length; i++) data[i * 4 + c] = Math.round(((raw[i] - min) / (max - min)) * 255);
    });
  }
  cached = groundTexture(data, size);
  return cached;
}

function groundTexture(data, size) {
  const t = new THREE.DataTexture(data, size, size, THREE.RGBAFormat);
  t.wrapS = t.wrapT = THREE.RepeatWrapping;
  t.magFilter = THREE.LinearFilter;
  t.minFilter = THREE.LinearMipmapLinearFilter;
  t.generateMipmaps = true;
  t.anisotropy = 8;
  t.needsUpdate = true;
  return t;
}

/** The ground noise `buildNoiseTexture` made. */
export function noiseTexture() {
  if (!cached) throw new Error('noiseTexture before buildNoiseTexture');
  return cached;
}

/** A canvas-backed colour texture (signs, flags). */
export function canvasTexture(width, height, draw, { repeat = false, anisotropy = 8 } = {}) {
  const canvas = new OffscreenCanvas(width, height);
  draw(canvas.getContext('2d'), width, height);
  const t = new THREE.CanvasTexture(canvas);
  t.colorSpace = THREE.SRGBColorSpace;
  t.anisotropy = anisotropy;
  if (repeat) t.wrapS = t.wrapT = THREE.RepeatWrapping;
  return t;
}

export const soft = smoothstep;
