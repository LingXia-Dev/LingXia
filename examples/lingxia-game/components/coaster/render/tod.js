// The light of one summer day, from the early afternoon (h = 0) to golden hour (h = 1). Both are bright.
// Colours are authored in sRGB and blended in linear light.
import * as THREE from 'three/webgpu';
import { lerp, deg } from '../core/math.js';

const c = (hex) => new THREE.Color(hex);

const AFTERNOON = {
  sunElevation: 43, sunAzimuth: -55,       // degrees from +Z (south) toward +X; negative = western sky
  sunColor: c(0xfff0d6), sunIntensity: 4.25,
  zenith: c(0x4076b4), mid: c(0x70a6d6), horizon: c(0xc4dcee), haze: c(0xa6c3e1), glow: c(0xfff2d2),
  hazeDensity: 0.00054,
  hemiSky: c(0xb4d2f6), hemiGround: c(0xaa9a72), hemiIntensity: 0.55,
  envIntensity: 0.48,
  cloudLit: c(0xffffff), cloudShade: c(0x9db8da),
  exposure: 1.0, lamps: 0,
};

const GOLDEN = {
  sunElevation: 14, sunAzimuth: -76,
  sunColor: c(0xffac52), sunIntensity: 4.8,
  zenith: c(0x3a6aa8), mid: c(0x7ea8d6), horizon: c(0xffcb8c), haze: c(0xf2c291), glow: c(0xffa844),
  hazeDensity: 0.00054,
  hemiSky: c(0xb7c9f6), hemiGround: c(0xb8844e), hemiIntensity: 0.82,
  envIntensity: 0.6,
  cloudLit: c(0xffcd8c), cloudShade: c(0xa092b4),
  exposure: 1.22, lamps: 1,
};

export function timeOfDay(h, out = {}) {
  for (const key of Object.keys(AFTERNOON)) {
    const a = AFTERNOON[key], b = GOLDEN[key];
    if (a.isColor) out[key] = (out[key] ?? new THREE.Color()).copy(a).lerp(b, h);
    else out[key] = lerp(a, b, h);
  }
  const el = deg(out.sunElevation), az = deg(out.sunAzimuth);
  out.sunDir = (out.sunDir ?? new THREE.Vector3()).set(Math.sin(az) * Math.cos(el), Math.sin(el), Math.cos(az) * Math.cos(el));
  out.h = h;
  return out;
}
