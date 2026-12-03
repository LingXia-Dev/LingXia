// CSS Color 4 colour spaces: conversion through XYZ-D65, `color-mix()` interpolation and
// gamut mapping to sRGB. A colour is `{ space, c: [x, y, z], alpha }`; a missing (`none`)
// component or alpha is `null`. HSL/HWB keep saturation, lightness, whiteness and blackness in 0–1.

const mul = (m, [a, b, c]) => [m[0][0] * a + m[0][1] * b + m[0][2] * c, m[1][0] * a + m[1][1] * b + m[1][2] * c, m[2][0] * a + m[2][1] * b + m[2][2] * c];

const SRGB_XYZ = [[0.41239079926595934, 0.357584339383878, 0.1804807884018343], [0.21263900587151027, 0.715168678767756, 0.07219231536073371], [0.01933081871559182, 0.11919477979462598, 0.9505321522496607]];
const XYZ_SRGB = [[3.2409699419045226, -1.537383177570094, -0.4986107602930034], [-0.9692436362808796, 1.8759675015077202, 0.04155505740717559], [0.05563007969699366, -0.20397695888897652, 1.0569715142428786]];
const P3_XYZ = [[0.4865709486482162, 0.26566769316909306, 0.1982172852343625], [0.2289745640697488, 0.6917385218365064, 0.079286914093745], [0, 0.04511338185890264, 1.043944368900976]];
const XYZ_P3 = [[2.4934969119414254, -0.9313836179191239, -0.40271078445071684], [-0.8294889695615747, 1.7626640603183463, 0.023624685841943577], [0.03584583024378447, -0.07617238926804182, 0.9568845240076872]];
const A98_XYZ = [[0.5766690429101305, 0.1855582379065463, 0.1882286462349947], [0.29734497525053605, 0.6273635662554661, 0.0752914584939978], [0.02703136138641234, 0.07068885253582723, 0.9913375368376388]];
const XYZ_A98 = [[2.0415879038107465, -0.5650069742788596, -0.34473135077832956], [-0.9692436362808795, 1.8759675015077202, 0.04155505740717557], [0.013444280632031142, -0.11836239223101838, 1.0151749943912054]];
const PRO_XYZ50 = [[0.7977666449006423, 0.13518129740053308, 0.0313477341283922], [0.2880748288194013, 0.711835234241873, 0.00008993693872564], [0, 0, 0.8251046025104602]];
const XYZ50_PRO = [[1.3457868816471583, -0.25557208737979464, -0.05110186497554526], [-0.5446307051249019, 1.5082477428451468, 0.02052744743642139], [0, 0, 1.2119675456389452]];
const R2020_XYZ = [[0.6369580483012914, 0.14461690358620832, 0.1688809751641721], [0.2627002120112671, 0.6779980715188708, 0.05930171646986196], [0, 0.028072693049087428, 1.060985057710791]];
const XYZ_R2020 = [[1.716651187971268, -0.355670783776392, -0.25336628137366], [-0.666684351832489, 1.616481236634939, 0.0157685458139111], [0.017639857445311, -0.042770613257809, 0.942103121235474]];
const D65_D50 = [[1.0479297925449969, 0.022946870601609652, -0.05019226628920524], [0.02962780877005599, 0.9904344267538799, -0.017073799063418826], [-0.009243040646204504, 0.015055191490298152, 0.7518742814281371]];
const D50_D65 = [[0.955473421488075, -0.02309845494876471, 0.06325924320057072], [-0.0283697093338637, 1.0099953980813041, 0.021041441191917323], [0.012314014864481998, -0.020507649298898964, 1.330365926242124]];
const XYZ_LMS = [[0.819022437996703, 0.3619062600528904, -0.1288737815209879], [0.0329836539323885, 0.9292868615863434, 0.0361446663506424], [0.0481771893596242, 0.2642395317527308, 0.6335478284694309]];
const LMS_OKLAB = [[0.210454268309314, 0.7936177747023054, -0.0040720430116193], [1.9779985324311684, -2.42859224204858, 0.450593709617411], [0.0259040424655478, 0.7827717124575296, -0.8086757549230774]];
const OKLAB_LMS = [[1, 0.3963377773761749, 0.2158037573099136], [1, -0.1055613458156586, -0.0638541728258133], [1, -0.0894841775298119, -1.2914855480194092]];
const LMS_XYZ = [[1.2268798758459243, -0.5578149944602171, 0.2813910456659647], [-0.0405757452148008, 1.112286803280317, -0.0717110580655164], [-0.0763729366746601, -0.4214933324022432, 1.5869240198367816]];
const D50 = [0.3457 / 0.3585, 1, (1 - 0.3457 - 0.3585) / 0.3585];
const EPSILON = 216 / 24389, KAPPA = 24389 / 27;

const signed = f => c => Math.sign(c) * f(Math.abs(c));
const srgbToLinear = signed(c => c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
const srgbFromLinear = signed(c => c <= 0.0031308 ? c * 12.92 : 1.055 * c ** (1 / 2.4) - 0.055);
const a98ToLinear = signed(c => c ** (563 / 256));
const a98FromLinear = signed(c => c ** (256 / 563));
const proToLinear = signed(c => c <= 16 / 512 ? c / 16 : c ** 1.8);
const proFromLinear = signed(c => c >= 1 / 512 ? c ** (1 / 1.8) : 16 * c);
const R2020_A = 1.09929682680944, R2020_B = 0.018053968510807;
const r2020ToLinear = signed(c => c < R2020_B * 4.5 ? c / 4.5 : ((c + R2020_A - 1) / R2020_A) ** (1 / 0.45));
const r2020FromLinear = signed(c => c > R2020_B ? R2020_A * c ** 0.45 - (R2020_A - 1) : 4.5 * c);

function hslToSrgb([h, s, l]) {
  h = ((h % 360) + 360) % 360;
  const f = n => { const k = (n + h / 30) % 12; return l - s * Math.min(l, 1 - l) * Math.max(-1, Math.min(k - 3, 9 - k, 1)); };
  return [f(0), f(8), f(4)];
}
function srgbToHsl([r, g, b]) {
  const max = Math.max(r, g, b), min = Math.min(r, g, b), l = (min + max) / 2, d = max - min;
  let h = NaN, s = 0;
  if (d !== 0) {
    s = l === 0 || l === 1 ? 0 : (max - l) / Math.min(l, 1 - l);
    h = max === r ? (g - b) / d + (g < b ? 6 : 0) : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
    h *= 60;
  }
  if (s < 0) { h += 180; s = -s; }
  return [((h % 360) + 360) % 360, s, l];
}
function hwbToSrgb([h, w, b]) {
  if (w + b >= 1) { const gray = w / (w + b); return [gray, gray, gray]; }
  return hslToSrgb([h, 1, 0.5]).map(c => c * (1 - w - b) + w);
}
function srgbToHwb(rgb) {
  const [h] = srgbToHsl(rgb);
  return [h, Math.min(...rgb), 1 - Math.max(...rgb)];
}
function xyz50ToLab(xyz) {
  const [fx, fy, fz] = xyz.map((v, i) => v / D50[i]).map(v => v > EPSILON ? Math.cbrt(v) : (KAPPA * v + 16) / 116);
  return [116 * fy - 16, 500 * (fx - fy), 200 * (fy - fz)];
}
function labToXyz50([l, a, b]) {
  const fy = (l + 16) / 116, fx = a / 500 + fy, fz = fy - b / 200;
  const x = fx ** 3 > EPSILON ? fx ** 3 : (116 * fx - 16) / KAPPA;
  const y = l > KAPPA * EPSILON ? fy ** 3 : l / KAPPA;
  const z = fz ** 3 > EPSILON ? fz ** 3 : (116 * fz - 16) / KAPPA;
  return [x * D50[0], y * D50[1], z * D50[2]];
}
const toPolar = ([l, a, b]) => [l, Math.hypot(a, b), ((Math.atan2(b, a) * 180 / Math.PI) % 360 + 360) % 360];
const fromPolar = ([l, c, h]) => [l, c * Math.cos(h * Math.PI / 180), c * Math.sin(h * Math.PI / 180)];
const xyzToOklab = xyz => mul(LMS_OKLAB, mul(XYZ_LMS, xyz).map(Math.cbrt));
const oklabToXyz = lab => mul(LMS_XYZ, mul(OKLAB_LMS, lab).map(v => v ** 3));

// Each space to and from XYZ-D65.
const SPACES = {
  'srgb': [c => mul(SRGB_XYZ, c.map(srgbToLinear)), x => mul(XYZ_SRGB, x).map(srgbFromLinear)],
  'srgb-linear': [c => mul(SRGB_XYZ, c), x => mul(XYZ_SRGB, x)],
  'display-p3': [c => mul(P3_XYZ, c.map(srgbToLinear)), x => mul(XYZ_P3, x).map(srgbFromLinear)],
  'a98-rgb': [c => mul(A98_XYZ, c.map(a98ToLinear)), x => mul(XYZ_A98, x).map(a98FromLinear)],
  'prophoto-rgb': [c => mul(D50_D65, mul(PRO_XYZ50, c.map(proToLinear))), x => mul(XYZ50_PRO, mul(D65_D50, x)).map(proFromLinear)],
  'rec2020': [c => mul(R2020_XYZ, c.map(r2020ToLinear)), x => mul(XYZ_R2020, x).map(r2020FromLinear)],
  'xyz-d65': [c => c, x => x],
  'xyz-d50': [c => mul(D50_D65, c), x => mul(D65_D50, x)],
  'lab': [c => mul(D50_D65, labToXyz50(c)), x => xyz50ToLab(mul(D65_D50, x))],
  'lch': [c => mul(D50_D65, labToXyz50(fromPolar(c))), x => toPolar(xyz50ToLab(mul(D65_D50, x)))],
  'oklab': [oklabToXyz, xyzToOklab],
  'oklch': [c => oklabToXyz(fromPolar(c)), x => toPolar(xyzToOklab(x))],
  'hsl': [c => SPACES.srgb[0](hslToSrgb(c)), x => srgbToHsl(SPACES.srgb[1](x))],
  'hwb': [c => SPACES.srgb[0](hwbToSrgb(c)), x => srgbToHwb(SPACES.srgb[1](x))],
};
export const spaceNames = Object.freeze(Object.keys(SPACES));
export const polarSpaces = new Set(['hsl', 'hwb', 'lch', 'oklch']);
const HUE = { hsl: 0, hwb: 0, lch: 2, oklch: 2 };

// CSS Color 4 analogous components, so a `none` survives conversion into the interpolation space.
const CATEGORY = {
  srgb: ['r', 'g', 'b'], 'srgb-linear': ['r', 'g', 'b'], 'display-p3': ['r', 'g', 'b'], 'a98-rgb': ['r', 'g', 'b'],
  'prophoto-rgb': ['r', 'g', 'b'], rec2020: ['r', 'g', 'b'], 'xyz-d65': ['r', 'g', 'b'], 'xyz-d50': ['r', 'g', 'b'],
  lab: ['l', 'oa', 'ob'], oklab: ['l', 'oa', 'ob'], lch: ['l', 'c', 'h'], oklch: ['l', 'c', 'h'],
  hsl: ['h', 'c', 'l'], hwb: ['h', null, null],
};

/** `color` in `space`, missing components carried over where the two spaces share them. */
export function convert(color, space) {
  if (color.space === space) return color;
  const c = SPACES[space][1](SPACES[color.space][0](color.c.map(v => v ?? 0)));
  const from = CATEGORY[color.space], to = CATEGORY[space];
  const out = c.map((v, i) => {
    const j = to[i] ? from.indexOf(to[i]) : -1;
    return j >= 0 && color.c[j] === null ? null : v;
  });
  // A hue with no chroma is powerless, so mixing takes the other side's.
  if (space in HUE && out[HUE[space]] !== null) {
    const chroma = space === 'hwb' ? 1 - out[1] - out[2] : space === 'hsl' ? out[1] * Math.min(out[2], 1 - out[2]) : out[1] / (space === 'lch' ? 150 : 0.4);
    if (Math.abs(chroma) < 1e-4 || Number.isNaN(out[HUE[space]])) out[HUE[space]] = null;
  }
  return { space, c: out, alpha: color.alpha };
}

function fixHues(a, b, method) {
  a = ((a % 360) + 360) % 360; b = ((b % 360) + 360) % 360;
  const d = b - a;
  if (method === 'shorter') { if (d > 180) a += 360; else if (d < -180) b += 360; }
  else if (method === 'longer') { if (d > 0 && d < 180) a += 360; else if (d > -180 && d <= 0) b += 360; }
  else if (method === 'increasing') { if (d < 0) b += 360; }
  else if (d > 0) a += 360;
  return [a, b];
}

/**
 * `color-mix(in space hue, a p, b q)` with `p` and `q` already filled in (0–100, not both 0):
 * premultiplied interpolation, as CSS Color 5 specifies.
 */
export function mix(space, hue, a, p, b, q) {
  const sum = p + q, t = q / sum;
  a = convert(a, space); b = convert(b, space);
  const alphaA = a.alpha ?? b.alpha ?? 1, alphaB = b.alpha ?? a.alpha ?? 1;
  const hueIndex = HUE[space];
  const ca = a.c.map((v, i) => v ?? b.c[i]), cb = b.c.map((v, i) => v ?? a.c[i]);
  if (hueIndex !== undefined && ca[hueIndex] !== null && cb[hueIndex] !== null) [ca[hueIndex], cb[hueIndex]] = fixHues(ca[hueIndex], cb[hueIndex], hue);
  const alpha = alphaA * (1 - t) + alphaB * t;
  const c = ca.map((v, i) => {
    if (v === null) return null;
    if (i === hueIndex) return ((v * (1 - t) + cb[i] * t) % 360 + 360) % 360;
    const mixed = v * alphaA * (1 - t) + cb[i] * alphaB * t;
    return alpha === 0 ? mixed : mixed / alpha;
  });
  const both = a.alpha === null && b.alpha === null;
  return { space, c, alpha: both ? null : alpha * Math.min(sum, 100) / 100 };
}

const inGamut = rgb => rgb.every(v => v >= -1e-6 && v <= 1 + 1e-6);
const clip = rgb => rgb.map(v => Math.min(1, Math.max(0, v)));
function deltaEOK(a, b) {
  const x = xyzToOklab(SPACES.srgb[0](a)), y = fromPolar(b);
  return Math.hypot(x[0] - y[0], x[1] - y[1], x[2] - y[2]);
}

/** `color` as sRGB 0–1 inside the gamut, by the CSS Color 4 OKLCH chroma reduction. */
export function toSrgb(color) {
  const rgb = SPACES.srgb[1](SPACES[color.space][0](color.c.map(v => v ?? 0)));
  if (inGamut(rgb)) return clip(rgb);
  const origin = toPolar(xyzToOklab(SPACES[color.space][0](color.c.map(v => v ?? 0))));
  if (origin[0] >= 1) return [1, 1, 1];
  if (origin[0] <= 0) return [0, 0, 0];
  const JND = 0.02, EPS = 0.0001;
  const srgbOf = lch => SPACES.srgb[1](oklabToXyz(fromPolar(lch)));
  let current = origin.slice();
  let clipped = clip(srgbOf(current));
  if (deltaEOK(clipped, current) < JND) return clipped;
  let min = 0, max = origin[1], minInGamut = true;
  while (max - min > EPS) {
    const chroma = (min + max) / 2;
    current = [origin[0], chroma, origin[2]];
    const rgbNow = srgbOf(current);
    if (minInGamut && inGamut(rgbNow)) { min = chroma; continue; }
    clipped = clip(rgbNow);
    const e = deltaEOK(clipped, current);
    if (e < JND) {
      if (JND - e < EPS) return clipped;
      minInGamut = false;
      min = chroma;
    } else max = chroma;
  }
  return clipped;
}

/** `[r, g, b, a]`, each 0–255. */
export function toRgba8(color) {
  const [r, g, b] = toSrgb(color).map(v => Math.round(v * 255));
  return [r, g, b, Math.round(Math.min(1, Math.max(0, color.alpha ?? 0)) * 255)];
}
