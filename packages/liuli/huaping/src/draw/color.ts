import { isTransparent } from '../geometry/outline.ts';
import { INK } from '../schema/defaults.ts';

const NAMES: Readonly<Record<string, string>> = {
  black: '#000000', white: '#ffffff', red: '#ff0000', green: '#008000', blue: '#0000ff', yellow: '#ffff00', orange: '#ffa500',
  purple: '#800080', pink: '#ffc0cb', gray: '#808080', brown: '#a52a2a', cyan: '#00ffff', magenta: '#ff00ff',
};

type Rgba = readonly [number, number, number, number];

function rgbaOf(color: string): Rgba | null {
  // CSS spells this one name two ways.
  const name = color.trim().toLowerCase().replace(/^gr[ae]y$/, 'gray');
  const text = NAMES[name] ?? name;
  const hex = /^#?([0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})$/.exec(text)?.[1];
  if (hex) {
    const full = hex.length < 6 ? [...hex].map(digit => digit + digit).join('') : hex;
    const at = (i: number) => parseInt(full.slice(i, i + 2), 16);
    return [at(0), at(2), at(4), full.length === 8 ? at(6) / 255 : 1];
  }
  const parts = /^rgba?\(([^)]+)\)$/.exec(text)?.[1].split(/[\s,/]+/).filter(Boolean);
  if (!parts || parts.length < 3) return null;
  const channel = (part: string) => (part.endsWith('%') ? parseFloat(part) * 2.55 : parseFloat(part));
  const alpha = parts[3] === undefined ? 1 : parts[3].endsWith('%') ? parseFloat(parts[3]) / 100 : parseFloat(parts[3]);
  const rgba: Rgba = [channel(parts[0]), channel(parts[1]), channel(parts[2]), alpha];
  return rgba.every(Number.isFinite) ? rgba : null;
}

const hexOf = (rgb: readonly number[], alpha: number) =>
  `#${[...rgb, ...(alpha < 1 ? [alpha * 255] : [])].map(value => Math.max(0, Math.min(255, Math.round(value))).toString(16).padStart(2, '0')).join('')}`;

const INVERT = 0.93;
const invert = (value: number) => Math.round(value * (1 - INVERT) + (255 - value) * INVERT);
// A half turn of the hue, which puts back the hue that inverting took away.
const SIN = Math.sin(Math.PI);
const HALF_TURN = [
  [0.213 - 0.787 - SIN * 0.213, 0.715 + 0.715 - SIN * 0.715, 0.072 + 0.072 + SIN * 0.928],
  [0.213 + 0.213 + SIN * 0.143, 0.715 - 0.285 + SIN * 0.14, 0.072 + 0.072 - SIN * 0.283],
  [0.213 + 0.213 - SIN * 0.787, 0.715 + 0.715 + SIN * 0.715, 0.072 - 0.928 + SIN * 0.072],
];

const darkMemo = new Map<string, string>();

function darkOf(color: string): string {
  let dark = darkMemo.get(color);
  if (dark === undefined) {
    const rgba = rgbaOf(color)!;
    const rgb = rgba.slice(0, 3).map(invert);
    dark = hexOf(HALF_TURN.map(row => Math.max(0, Math.min(1, (rgb[0] / 255) * row[0] + (rgb[1] / 255) * row[1] + (rgb[2] / 255) * row[2])) * 255), rgba[3]);
    darkMemo.set(color, dark);
  }
  return dark;
}

const lightnessOf = (color: string): number => {
  const [r, g, b] = (rgbaOf(color) ?? [0, 0, 0]).map(value => {
    const part = value / 255;
    return part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
const contrastOf = (a: number, b: number) => (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);

/** The color the words of a shape have until somebody chooses one: its outline's, or on a dark fill what can be read there. */
export function inkOn({ strokeColor, backgroundColor, fillStyle }: { readonly strokeColor: string; readonly backgroundColor: string; readonly fillStyle: string }): string {
  if (isTransparent(strokeColor)) strokeColor = INK;
  if (fillStyle !== 'solid' || isTransparent(backgroundColor)) return strokeColor;
  const fill = lightnessOf(backgroundColor);
  if (fill > 0.4 || contrastOf(fill, lightnessOf(strokeColor)) >= 4) return strokeColor;
  return contrastOf(fill, 1) > contrastOf(fill, lightnessOf(INK)) ? '#ffffff' : INK;
}

const readMemo = new Map<string, string>();

/**
 * A stored color as it is shown: light and dark trade places on a dark page, and the hue stays. A file may
 * hold anything here; what is no color gives `fallback`, so nothing but a color ever leaves this function.
 */
export function shownColor(color: string, isDark: boolean, fallback = INK): string {
  if (typeof color !== 'string' || !rgbaOf(color)) return isTransparent(fallback) || color === 'transparent' ? 'transparent' : shownColor(fallback, isDark);
  if (isTransparent(color)) return 'transparent';
  if (isDark) return darkOf(color);
  let read = readMemo.get(color);
  if (read === undefined) {
    const rgba = rgbaOf(color)!;
    read = hexOf(rgba.slice(0, 3), rgba[3]);
    readMemo.set(color, read);
  }
  return read;
}
