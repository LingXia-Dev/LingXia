import { NOTE_MIN_SIZE, NOTE_PADDING, PAPER, fontOf, isKnownElement } from '../schema/defaults.ts';
import type { FontRole } from '../schema/defaults.ts';
import type { DrawingElement, DrawingFile, ImageCrop } from '../schema/types.ts';
import { FRAME_NAME, cornerRadius, isTransparent } from '../geometry/outline.ts';
import { baseline, roughMeter } from '../geometry/text.ts';
import { shownColor } from './color.ts';
import type { Piece, ShapeCache } from './shape.ts';

/** CSS font families for the three kinds of lettering, each ending in a generic one. */
export type HuapingFonts = Partial<Readonly<Record<FontRole, string>>>;

/** Words for the epoch ms a note was made at; `short` on a note too narrow for the whole date. */
export type NoteDate = (created: number, options: { readonly short: boolean }) => string;

/** What a drawing is painted with, beyond its elements. */
export interface Look {
  readonly isDark: boolean;
  /** The drawing's background as stored; an outlined arrowhead is filled with it. */
  readonly paper: string;
  /** CSS families for each role of the format's numbered fonts. */
  readonly fonts: Readonly<Record<FontRole, string>>;
  readonly files: Readonly<Record<string, DrawingFile>>;
  /** A note's date in the reader's language; without it notes show none. */
  readonly noteDate?: NoteDate;
  /** What stands on a thing without words of its own. */
  readonly words?: LookWords;
}

export interface LookWords {
  readonly frame: string;
  readonly magicframe: string;
  readonly embeddable: string;
  readonly iframe: string;
  readonly image: string;
}

const WORDS: LookWords = { frame: 'Frame', magicframe: 'AI Frame', embeddable: 'Web page', iframe: 'Web page', image: 'Picture' };

export const DEFAULT_FONTS: Look['fonts'] = { hand: 'sans-serif', sans: 'sans-serif', code: 'monospace' };

export interface PathMark {
  readonly kind: 'path';
  readonly piece: Piece;
  readonly color: string;
}

export interface TextMark {
  readonly kind: 'text';
  readonly lines: readonly string[];
  readonly x: number;
  /** The baseline of the first line. */
  readonly y: number;
  readonly step: number;
  readonly size: number;
  readonly family: string;
  readonly align: 'left' | 'center' | 'right';
  readonly color: string;
  /** Lines longer than this are squeezed into it. */
  readonly most?: number;
}

export interface ImageMark {
  readonly kind: 'image';
  readonly fileId: string;
  readonly src: string;
  readonly crop: ImageCrop | null;
  readonly width: number;
  readonly height: number;
  readonly mirror: readonly [number, number];
  readonly radius: number;
}

/** A thing to paint, from the element's `x`, `y`, before it is turned. */
export type Mark = PathMark | TextMark | ImageMark;

const FRAME_INK = { light: '#999999', dark: '#7a7a7a' };
// fixed color: a frame looks the same whatever color its file stores
const FRAME_LINE = { frame: '#bbbbbb', magicframe: '#7affd7', magicframeDark: '#1d8264' };
export const FRAME_RADIUS = 8;
const QUIET = '#868e96';

const n = (value: number) => Math.round(value * 100) / 100;

/** An upright rounded box as path data. */
export function boxPath(x: number, y: number, width: number, height: number, radius: number): string {
  const r = Math.max(0, Math.min(radius, width / 2, height / 2));
  const [right, bottom] = [n(x + width), n(y + height)];
  if (!r) return `M${n(x)} ${n(y)}H${right}V${bottom}H${n(x)}Z`;
  return `M${n(x + r)} ${n(y)}H${n(right - r)}Q${right} ${n(y)} ${right} ${n(y + r)}V${n(bottom - r)}Q${right} ${bottom} ${n(right - r)} ${bottom}H${n(x + r)}Q${n(x)} ${bottom} ${n(x)} ${n(bottom - r)}V${n(y + r)}Q${n(x)} ${n(y)} ${n(x + r)} ${n(y)}Z`;
}

/** A box with a word in the middle, for what cannot be shown as itself. */
function placeholder(element: DrawingElement, word: string, look: Look): Mark[] {
  const { width, height } = element;
  const color = shownColor(QUIET, look.isDark);
  const size = Math.max(8, Math.min(16, height / 3));
  const box: PathMark = { kind: 'path', piece: { path: boxPath(0, 0, width, height, 4), ink: 'stroke', width: 1, dash: [4, 4] }, color };
  if (width < 24 || height < 12 || !word) return [box];
  return [box, { kind: 'text', lines: [shortened(word, width - 8, size)], x: width / 2, y: height / 2 + size * 0.35, step: size, size, family: look.fonts.sans, align: 'center', color, most: width - 8 }];
}

/** Whether the first letter with a direction is Arabic, Hebrew or alike, which sets the direction of the whole text. */
export const isRightToLeft = (lines: readonly string[]) => /^[^\p{L}]*[\u0591-\u07ff\u08a0-\u08ff\ufb1d-\ufdfd\ufe70-\ufefc]/u.test(lines.join('\n'));

/** One line of at most `most` px, by a rough measure: these words name a thing and are not part of the drawing. */
function shortened(text: string, most: number, size: number): string {
  if (roughMeter(text, size, 'sans') <= most) return text;
  let line = '';
  for (const letter of text) {
    if (roughMeter(`${line}${letter}…`, size, 'sans') > most) break;
    line += letter;
  }
  return line ? `${line.trimEnd()}…` : '';
}

function hostOf(link: string): string {
  return /^[a-z][a-z0-9+.-]*:\/\/(?:[^/@]*@)?([^/:?#]+)/i.exec(link)?.[1] ?? link;
}

export function marksOf(element: DrawingElement, look: Look, cache: ShapeCache): Mark[] {
  const { isDark } = look;
  if (!isKnownElement(element)) return placeholder(element, (element as { type: string }).type, look);
  if (element.type === 'text') {
    const { lines, x } = { lines: element.text.replace(/\r\n?/g, '\n').split('\n'), x: element.textAlign === 'center' ? element.width / 2 : element.textAlign === 'right' ? element.width : 0 };
    return [{ kind: 'text', lines, x, y: baseline(element), step: element.fontSize * element.lineHeight, size: element.fontSize, family: look.fonts[fontOf(element.fontFamily).role], align: element.textAlign, color: shownColor(element.strokeColor, isDark) }];
  }
  if (element.type === 'image') {
    const { fileId } = element;
    const src = fileId ? look.files[fileId]?.dataURL : undefined;
    if (!fileId || !src) return placeholder(element, (look.words ?? WORDS).image, look);
    return [{ kind: 'image', fileId, src, crop: element.crop, width: element.width, height: element.height, mirror: [element.scale[0], element.scale[1]], radius: cornerRadius(Math.min(element.width, element.height), element.roundness) }];
  }
  if (element.type === 'frame' || element.type === 'magicframe') {
    const box: PathMark = { kind: 'path', piece: { path: boxPath(0, 0, element.width, element.height, FRAME_RADIUS), ink: 'stroke', width: 2 }, color: element.type === 'frame' ? shownColor(FRAME_LINE.frame, isDark) : isDark ? shownColor(FRAME_LINE.magicframeDark, true) : FRAME_LINE.magicframe };
    const name = element.name ?? (look.words ?? WORDS)[element.type];
    if (!name) return [box];
    const { size, above } = FRAME_NAME;
    return [box, { kind: 'text', lines: [shortened(name, Math.max(24, element.width), size)], x: 0, y: -above - size * 0.35, step: size, size, family: look.fonts.sans, align: 'left', color: isDark ? FRAME_INK.dark : FRAME_INK.light, most: Math.max(24, element.width) }];
  }
  const colorOf: Record<Piece['ink'], string> = {
    stroke: shownColor(element.strokeColor, isDark),
    fill: shownColor(element.backgroundColor, isDark, 'transparent'),
    paper: shownColor(isTransparent(look.paper) ? PAPER : look.paper, isDark, PAPER),
    shadow: 'rgba(0, 0, 0, 0.16)',
    edge: 'rgba(0, 0, 0, 0.08)',
  };
  const marks: Mark[] = cache.piecesOf(element).filter(({ ink }) => colorOf[ink] !== 'transparent').map((piece): PathMark => ({ kind: 'path', piece, color: colorOf[piece.ink] }));
  if ((element.type === 'embeddable' || element.type === 'iframe') && element.width >= 24 && element.height >= 14)
    marks.push({ kind: 'text', lines: [shortened(element.link ? hostOf(element.link) : (look.words ?? WORDS)[element.type], element.width - 16, 14)], x: element.width / 2, y: element.height / 2 + 5, step: 14, size: 14, family: look.fonts.sans, align: 'center', color: colorOf.stroke, most: element.width - 16 });
  if (element.type === 'stickynote' && element.created && look.noteDate && element.width >= NOTE_MIN_SIZE && element.height >= NOTE_MIN_SIZE)
    marks.push({ kind: 'text', lines: [look.noteDate(element.created, { short: element.width - NOTE_PADDING * 2 < 80 })], x: element.width - NOTE_PADDING, y: element.height - 14, step: 12, size: 12, family: look.fonts.sans, align: 'right', color: colorOf.stroke });
  return marks;
}
