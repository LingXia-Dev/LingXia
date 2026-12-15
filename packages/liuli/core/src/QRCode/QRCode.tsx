import { cx, useLocal } from '@lingxia/view';
import { qrCodeRecipe as r } from './QRCode.recipe';
import { dataOf } from '../internal/data';
import { warnOnce } from '../internal/warn';
import { encodeQR, qrRoom, type QRLevel } from './encode';

export type QRCodeSize = 'sm' | 'md' | 'lg';
export type { QRLevel };

export interface QRCodeOptions {
  /** How much of the code may be lost and still read: L 7 %, M 15 %, Q 25 %, H 30 %. Defaults to 'H' when `logo` is set, 'M' otherwise. */
  level?: QRLevel;
  /** An image centered in the code: raises the default `level` to 'H' and clears the modules behind it. */
  logo?: string;
  /** Tile size: sm (96 px), md (160 px) or lg (240 px). When set, `fitsQRCode` also checks that modules stay at least 2 px wide. */
  size?: QRCodeSize;
}

export interface QRCodeProps {
  /** What the code holds: a link, a join code, Wi-Fi details. Text of any language. */
  value: string;
  /** What the code is for, read in its place: "Code to join Harbor Café Guest". */
  label: string;
  /** 96, 160 or 240 px square. @default 'md' */
  size?: QRCodeSize;
  /** How much of the code may be lost and still read: L 7 %, M 15 %, Q 25 %, H 30 %. Higher levels make denser codes. Defaults to 'H' when `logo` is set, 'M' otherwise. */
  level?: QRLevel;
  /** An image placed in the center of the code: a brand mark or app icon. Raises the default `level` to 'H' and clears the modules behind it. */
  logo?: string;
  className?: string;
  'data-testid'?: string;
}

// The largest version whose paths stay well inside the View's vector budget.
const maxVersion = 15;
// With a logo, version 3 (29x29) is the smallest matrix with a clean 7x7 center cutout away from format and alignment patterns.
const minLogoVersion = 3;
const quiet = 4;
const tilePx: Record<QRCodeSize, number> = { sm: 96, md: 160, lg: 240 };
// Below 2 px per module, phone cameras struggle to focus on dense codes at arm's length.
const minModulePx = 2;

// fixed color: the light quiet zone and dark modules a scanner reads.
type QRPath = { d: string; fill: '#ffffff' | '#000000' };
type QRSource = {
  viewBox: [number, number, number, number];
  paths: QRPath[];
  logo: { offset: number; side: number } | null;
};
const cache = new Map<string, QRSource>();

function parseOptions(levelOrOptions?: QRLevel | QRCodeOptions): QRCodeOptions {
  if (typeof levelOrOptions === 'string') return { level: levelOrOptions };
  return levelOrOptions ?? {};
}

function resolveLevel(level: QRLevel | undefined, hasLogo: boolean): QRLevel {
  return level ?? (hasLogo ? 'H' : 'M');
}

/** Largest QR version whose modules stay at least `minModulePx` wide inside `size`, including the quiet zone. */
function maxVersionForSize(size: QRCodeSize): number {
  const maxModules = Math.floor(tilePx[size] / minModulePx) - 2 * quiet;
  return Math.min(maxVersion, Math.max(1, Math.floor((maxModules - 17) / 4)));
}

/** Odd side of the cleared center square in modules, including a 1-module quiet margin on every side. */
function cutoutSide(modulesSize: number): number {
  const raw = Math.floor(modulesSize * 0.22) | 1;
  return Math.max(7, Math.min(raw, modulesSize - 20));
}

function escapeXml(text: string): string {
  return text.replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
}

/** The code's modules as filled rectangles: runs along each row, merged down while the rows below repeat them. */
function source(value: string, level: QRLevel, hasLogo: boolean): QRSource {
  const key = `${level}\u0000${hasLogo ? 1 : 0}\u0000${value}`;
  const known = cache.get(key);
  // Least recently used goes first: a rotating code (a refreshing sign-in QR) never pushes out the one on screen.
  if (known) { cache.delete(key); cache.set(key, known); return known; }
  const modules = encodeQR(value, level, maxVersion, hasLogo ? minLogoVersion : 1);
  const size = modules.length;
  let logo: { offset: number; side: number } | null = null;
  if (hasLogo) {
    const cut = cutoutSide(size);
    const start = (size - cut) / 2;
    const end = start + cut;
    for (let y = start; y < end; y++) for (let x = start; x < end; x++) modules[y][x] = false;
    const logoSide = cut - 2;
    logo = { offset: quiet + (size - logoSide) / 2, side: logoSide };
  }
  const used = modules.map(row => row.map(() => false));
  const pieces: string[] = [];
  for (let y = 0; y < size; y++) for (let x = 0; x < size; x++) {
    if (!modules[y][x] || used[y][x]) continue;
    let width = 0;
    while (x + width < size && modules[y][x + width] && !used[y][x + width]) width++;
    const sameRun = (row: number) =>
      (x === 0 || !modules[row][x - 1]) && (x + width === size || !modules[row][x + width]) &&
      modules[row].slice(x, x + width).every((dark, k) => dark && !used[row][x + k]);
    let height = 1;
    while (y + height < size && sameRun(y + height)) height++;
    for (let dy = 0; dy < height; dy++) for (let k = 0; k < width; k++) used[y + dy][x + k] = true;
    pieces.push(`M${x + quiet} ${y + quiet}h${width}v${height}h-${width}z`);
  }
  // A path holds at most 1,024 commands; five per rectangle.
  // fixed color: scanners read dark modules on a light quiet zone, whatever the theme or appearance.
  const paths: QRPath[] = [{ d: `M0 0h${size + 2 * quiet}v${size + 2 * quiet}H0z`, fill: '#ffffff' }];
  // fixed color: as above.
  for (let i = 0; i < pieces.length; i += 200) paths.push({ d: pieces.slice(i, i + 200).join(''), fill: '#000000' });
  const result: QRSource = { viewBox: [0, 0, size + 2 * quiet, size + 2 * quiet], paths, logo };
  if (cache.size >= 32) cache.delete(cache.keys().next().value as string);
  cache.set(key, result);
  return result;
}

/**
 * Whether `value` fits a QRCode at the resolved level (and stays comfortably scannable when `size` is given);
 * branch on it before rendering a value that comes from data.
 */
export function fitsQRCode(value: string, levelOrOptions?: QRLevel | QRCodeOptions): boolean {
  const options = parseOptions(levelOrOptions);
  const hasLogo = Boolean(options.logo);
  const level = resolveLevel(options.level, hasLogo);
  const ceiling = options.size ? maxVersionForSize(options.size) : maxVersion;
  const { bytes, limit } = qrRoom(value, level, ceiling);
  return bytes <= limit;
}

/**
 * The same code as a standalone SVG document, black on white with its quiet zone (and centered logo, if given),
 * for an app to save or share with a button of its own. Pass a `data:` URI in `options.logo` when the SVG will
 * be saved or shared outside the app. Throws when `value` does not fit, where QRCode warns and draws nothing;
 * check with `fitsQRCode()` first.
 */
export function qrCodeSVG(value: string, levelOrOptions?: QRLevel | QRCodeOptions): string {
  const options = parseOptions(levelOrOptions);
  const hasLogo = Boolean(options.logo);
  const level = resolveLevel(options.level, hasLogo);
  const { viewBox, paths, logo } = source(value, level, hasLogo);
  const shapes = paths.map(path => `<path fill="${path.fill}" d="${path.d}"/>`).join('');
  const mark = options.logo && logo
    ? `<image href="${escapeXml(options.logo)}" x="${logo.offset}" y="${logo.offset}" width="${logo.side}" height="${logo.side}" preserveAspectRatio="xMidYMid slice"/>`
    : '';
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${viewBox.join(' ')}" shape-rendering="crispEdges">${shapes}${mark}</svg>`;
}

/** A QR code for a phone camera to read: a link to open, a code to join with. */
export function QRCode({ value, label, size = 'md', level, logo, className, 'data-testid': testId, ...attributes }: QRCodeProps) {
  const failed = useLocal('');
  const showLogo = logo !== undefined && logo !== '' && failed.value !== logo;
  const resolvedLevel = resolveLevel(level, showLogo);
  if (showLogo && (level === 'L' || level === 'M')) {
    warnOnce(`QRCode "${label}": a logo clears center modules and scans best at level Q or H (got ${level}). Omit level to default to H.`);
  }
  const { bytes, limit } = qrRoom(value, resolvedLevel, maxVersion);
  const fits = bytes <= limit;
  const fitHint = showLogo ? 'fitsQRCode(value, { logo })' : 'fitsQRCode()';
  if (!fits) warnOnce(`QRCode "${label}": the value is ${bytes} bytes; at level ${resolvedLevel} a code holds at most ${limit}. It is drawn empty; check with ${fitHint}.`);
  const code = fits ? source(value, resolvedLevel, showLogo) : null;
  if (code) {
    const modulePx = tilePx[size] / code.viewBox[2];
    if (modulePx < minModulePx) {
      const sizeHint = showLogo ? 'fitsQRCode(value, { size, logo })' : 'fitsQRCode(value, { size })';
      warnOnce(`QRCode "${label}": at size "${size}" (${tilePx[size]} px) each module is ${modulePx.toFixed(1)} px; use a larger size or shorter value for reliable scanning, or check with ${sizeHint}.`);
    }
  }
  const logoPx = code?.logo ? Math.round((code.logo.side / code.viewBox[2]) * tilePx[size]) : 0;
  return (
    <view role="img" aria-label={label} data-testid={testId} {...dataOf(attributes)} className={cx(r.root.base, r.root.size[size], !code && r.root.empty, className)}>
      {code && <vector aria-hidden paths={code.paths} viewBox={code.viewBox} className={r.code.base} />}
      {code && showLogo && logoPx > 0 && (
        <view aria-hidden className={r.logoFrame.base}>
          <image
            aria-hidden
            alt=""
            src={logo}
            onError={() => failed.set(logo)}
            style={{ width: logoPx, height: logoPx }}
            className={r.logo.base}
          />
        </view>
      )}
    </view>
  );
}
