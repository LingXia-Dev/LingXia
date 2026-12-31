import { withParts } from '../edit/edit.ts';
import { type ElementIds, checkIds, idsOf } from '../edit/public.ts';
import { type Box, boundsOf, centerOf, grown, union } from '../geometry/box.ts';
import { NOTE_SHADOW, noteDates } from './note.ts';
import { PAPER } from '../schema/defaults.ts';
import type { Drawing, DrawingElement } from '../schema/types.ts';
import { aroundOf } from './around.ts';
import { shownColor } from './color.ts';
import { DEFAULT_FONTS, FRAME_RADIUS, type HuapingFonts, type Look, type Mark, type NoteDate, boxPath, isRightToLeft, marksOf } from './marks.ts';
import { labelGap } from './gap.ts';
import { ShapeCache } from './shape.ts';
import { pathData } from '../rough/index.ts';

/** What `drawingToSvg` writes. */
export interface SvgOptions {
  /** Maps the colors as a dark page does. @default false */
  readonly dark?: boolean;
  /** Whether the drawing's background is painted. @default true */
  readonly hasBackground?: boolean;
  /** Space around the drawing. @default 16 */
  readonly padding?: number;
  /** Font families for the lettering, which whatever shows the picture must have. */
  readonly fonts?: HuapingFonts;
  /** Words for the date on a note; null leaves it out. @default the date in the system's language */
  readonly noteDate?: NoteDate | null;
  /** Only these elements, with their labels. */
  readonly ids?: ElementIds;
}

const n = (value: number) => Math.round(value * 100) / 100;
// Control characters make a file no reader opens.
const escaped = (text: string) => text.replace(/[\0-\x08\x0b\x0c\x0e-\x1f]/g, '').replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

/** How far past its box an element is painted: a pen swells with pressure, a head is wider than its line. */
function strokeRoom(element: DrawingElement): number {
  if (element.type === 'freedraw') return element.strokeWidth * 4.25;
  const hasHead = element.type === 'arrow' && (element.startArrowhead !== null || element.endArrowhead !== null);
  return element.strokeWidth / 2 + element.roughness + (hasHead ? 14 : element.type === 'stickynote' ? NOTE_SHADOW * 2 : 0);
}

const painted = new WeakMap<DrawingElement, Box>();

/** The box around what one element shows, with room for its strokes. */
export function paintedBox(element: DrawingElement): Box {
  let box = painted.get(element);
  if (!box) {
    box = grown(boundsOf(element), strokeRoom(element));
    const isNamed = (element.type === 'frame' || element.type === 'magicframe') && element.name !== '';
    if (isNamed) box = { ...box, y: box.y - 20, height: box.height + 20 };
    painted.set(element, box);
  }
  return box;
}

/** The box around what the elements show, with room for their strokes. */
export function shownBounds(elements: readonly DrawingElement[]): Box | null {
  const boxes: Box[] = [];
  for (const element of elements) if (!element.isDeleted) boxes.push(paintedBox(element));
  return union(boxes);
}

function markSvg(mark: Mark, clip: (d: string) => string): string {
  if (mark.kind === 'path') {
    const { piece } = mark;
    const color = escaped(mark.color);
    const d = typeof piece.path === 'string' ? piece.path : pathData(piece.path);
    if (piece.width === undefined) return `<path d="${d}" fill="${color}"${piece.isEvenOdd ? ' fill-rule="evenodd"' : ''}/>`;
    return `<path d="${d}" fill="none" stroke="${color}" stroke-width="${n(piece.width)}"${piece.dash ? ` stroke-dasharray="${piece.dash.map(n).join(' ')}"` : ''}/>`;
  }
  if (mark.kind === 'text') {
    const isRtl = isRightToLeft(mark.lines);
    // Start and end follow the direction of the text.
    const anchor = mark.align === 'center' ? 'middle' : (mark.align === 'right') === isRtl ? 'start' : 'end';
    return mark.lines
      .map((line, i) => (line ? `<text x="${n(mark.x)}" y="${n(mark.y + i * mark.step)}" font-family="${escaped(mark.family)}" font-size="${n(mark.size)}" fill="${escaped(mark.color)}" text-anchor="${anchor}"${isRtl ? ' direction="rtl"' : ''} xml:space="preserve">${escaped(line)}</text>` : ''))
      .join('');
  }
  const { width, height, crop, mirror, radius } = mark;
  const flip = mirror[0] < 0 || mirror[1] < 0 ? ` transform="translate(${mirror[0] < 0 ? n(width) : 0} ${mirror[1] < 0 ? n(height) : 0}) scale(${Math.sign(mirror[0]) || 1} ${Math.sign(mirror[1]) || 1})"` : '';
  const href = escaped(mark.src);
  const image = crop
    ? `<svg width="${n(width)}" height="${n(height)}" viewBox="${n(crop.x)} ${n(crop.y)} ${n(crop.width)} ${n(crop.height)}" preserveAspectRatio="none"><image href="${href}" width="${n(crop.naturalWidth)}" height="${n(crop.naturalHeight)}" preserveAspectRatio="none"/></svg>`
    : `<image href="${href}" width="${n(width)}" height="${n(height)}" preserveAspectRatio="none"/>`;
  const drawn = `<g${flip}>${image}</g>`;
  return radius ? `<g clip-path="url(#${clip(boxPath(0, 0, width, height, radius))})">${drawn}</g>` : drawn;
}

/** The drawing as an SVG picture, from the same paths its canvas shows, however large; in Logic and in a page. */
export function drawingToSvg(drawing: Drawing, options: SvgOptions = {}): string {
  const { dark: isDark = false, hasBackground = true, padding = 16 } = options;
  checkIds('drawingToSvg', options);
  const ids = options.ids === undefined ? null : withParts(drawing.elements, idsOf(options.ids));
  const elements = drawing.elements.filter(element => !element.isDeleted && (!ids || ids.has(element.id)));
  const box = grown(shownBounds(elements) ?? { x: 0, y: 0, width: 0, height: 0 }, padding);
  const paper = drawing.appState.viewBackgroundColor;
  const look: Look = { isDark, paper, fonts: { ...DEFAULT_FONTS, ...options.fonts }, files: drawing.files, noteDate: options.noteDate === null ? undefined : (options.noteDate ?? noteDates()) };
  const cache = new ShapeCache();
  const around = aroundOf(elements);
  const defs: string[] = [];
  const frames = new Map<string, string>();
  const clip = (d: string, isEvenOdd = false) => {
    const id = `clip${defs.length}`;
    defs.push(`<clipPath id="${id}"><path d="${d}"${isEvenOdd ? ' clip-rule="evenodd"' : ''}/></clipPath>`);
    return id;
  };
  const body = elements.map(element => {
    const { frame, isUncut, label } = around(element);
    const opacity = (element.opacity / 100) * (frame ? frame.opacity / 100 : 1);
    if (opacity <= 0) return '';
    const [cx, cy] = centerOf(element);
    const place = `${element.angle ? `rotate(${n((element.angle * 180) / Math.PI)} ${n(cx)} ${n(cy)}) ` : ''}translate(${n(element.x)} ${n(element.y)})`;
    let drawn = `<g transform="${place}"${opacity < 1 ? ` opacity="${n(opacity)}"` : ''}>${marksOf(element, look, cache).map(mark => markSvg(mark, clip)).join('')}</g>`;
    if (label) drawn = `<g clip-path="url(#${clip(labelGap(element, label), true)})">${drawn}</g>`;
    if (frame && !isUncut) {
      const id = frames.get(frame.id) ?? clip(boxPath(frame.x, frame.y, frame.width, frame.height, FRAME_RADIUS));
      frames.set(frame.id, id);
      drawn = `<g clip-path="url(#${id})">${drawn}</g>`;
    }
    return drawn;
  });
  const ground = shownColor(paper, isDark, PAPER);
  const background = hasBackground && ground !== 'transparent' ? `<rect x="${n(box.x)}" y="${n(box.y)}" width="${n(box.width)}" height="${n(box.height)}" fill="${escaped(ground)}"/>` : '';
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${n(box.width)}" height="${n(box.height)}" viewBox="${n(box.x)} ${n(box.y)} ${n(box.width)} ${n(box.height)}" stroke-linecap="round" stroke-linejoin="round">${defs.length ? `<defs>${defs.join('')}</defs>` : ''}${background}${body.join('')}</svg>`;
}
