import { LABEL_PADDING, NOTE_MIN_SIZE, NOTE_PADDING, fontOf } from '../schema/defaults.ts';
import type { FontRole } from '../schema/defaults.ts';
import type { DrawingElement, Point, StickyNoteElement, TextElement } from '../schema/types.ts';
import { boundsOf, centerOf, distance, isLinear, rotated, runOf, sliceOf } from './box.ts';

/** The width of one line, in pixels. */
export type TextMeter = (line: string, size: number, role: FontRole) => number;

const WIDE = /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Hangul}\u3000-\u303f\uff00-\uffef]/u;
const PICTURE = /\p{Extended_Pictographic}/u;
const SHARE: Readonly<Record<FontRole, number>> = { hand: 0.54, sans: 0.56, code: 0.6 };

/** A width without a font to ask, as in Logic; pages measure with the font they draw. */
export const roughMeter: TextMeter = (line, size, role) => {
  let em = 0;
  for (const letter of line) {
    if (WIDE.test(letter) || PICTURE.test(letter)) em += 1;
    else if (role === 'code') em += SHARE.code;
    else if (/[ijl.,:;'|!]/.test(letter)) em += SHARE[role] * 0.5;
    else if (/[\smwMW@%]/.test(letter)) em += /\s/.test(letter) ? SHARE[role] * 0.6 : SHARE[role] * 1.5;
    else em += SHARE[role] * (/[A-Z]/.test(letter) ? 1.2 : 1);
  }
  return em * size;
};

// What a line may not be broken inside of: a space, one wide letter or picture with the marks that cling to it,
// and a word up to its hyphen. In one piece, as HarmonyOS runs only a pattern that is written out where it is used.
const PIECE = /\s|[(\[{<（［｛〈《「『【〔〖〘〚＜]*(?:(?:\p{RI}\p{RI}|\p{Extended_Pictographic}(?:\p{Emoji_Modifier}|\uFE0F)?(?:\u200D\p{Extended_Pictographic}(?:\p{Emoji_Modifier}|\uFE0F)?)*)|[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Hangul}ー々〆〇])[)\]}>.,:;!?…）］｝〉》」』】〕〗〙〛＞。．，、‥？！：；・]*|(?:(?!(?:\p{RI}\p{RI}|\p{Extended_Pictographic}(?:\p{Emoji_Modifier}|\uFE0F)?(?:\u200D\p{Extended_Pictographic}(?:\p{Emoji_Modifier}|\uFE0F)?)*))[^\s\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Hangul}ー々〆〇-])*-+|(?:(?!(?:\p{RI}\p{RI}|\p{Extended_Pictographic}(?:\p{Emoji_Modifier}|\uFE0F)?(?:\u200D\p{Extended_Pictographic}(?:\p{Emoji_Modifier}|\uFE0F)?)*))[^\s\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Hangul}ー々〆〇-])+/gu;

function wrapWord(word: string, fits: (line: string) => boolean): string[] {
  const lines: string[] = [];
  let line = '';
  for (const letter of word) {
    if (line && !fits(line + letter)) {
      lines.push(line);
      line = letter;
    } else line += letter;
  }
  return [...lines, line];
}

/** The text with the line breaks that fit it into `width`. */
export function wrapText(text: string, width: number, measure: (line: string) => number): string {
  if (!Number.isFinite(width) || width < 0) return text;
  const fits = (line: string) => measure(line) <= width;
  const lines: string[] = [];
  for (const typed of text.split('\n')) {
    if (fits(typed)) {
      lines.push(typed);
      continue;
    }
    let line = '';
    for (const piece of typed.normalize('NFC').match(PIECE) ?? []) {
      // A space never starts the next line; it hangs past the end.
      if (/^\s$/.test(piece) || fits(line + piece)) {
        line += piece;
        continue;
      }
      if (line) lines.push(line.trimEnd());
      if (fits(piece)) line = piece;
      else {
        const parts = wrapWord(piece, fits);
        lines.push(...parts.slice(0, -1));
        line = parts[parts.length - 1];
      }
    }
    lines.push(fits(line) ? line : line.trimEnd());
  }
  return lines.join('\n');
}

export function measured(text: TextElement, drawn: string, meter: TextMeter, size = text.fontSize): { width: number; height: number } {
  const lines = drawn.split('\n');
  const { role } = fontOf(text.fontFamily);
  return { width: Math.max(...lines.map(line => meter(line || ' ', size, role))), height: lines.length * size * text.lineHeight };
}

/** How far below the top of its line a letter stands. */
export function baseline(text: Pick<TextElement, 'fontFamily' | 'fontSize' | 'lineHeight'>): number {
  const { ascent, descent } = fontOf(text.fontFamily);
  return (text.fontSize * text.lineHeight + text.fontSize * (ascent - descent)) / 2;
}

/** The strip at a note's foot that holds its date. */
const NOTE_FOOTER = 20;
const NOTE_FONT_LEAST = 16;

/** The widest and highest a label may be inside its shape. */
export function labelRoom(container: DrawingElement, text: TextElement): { width: number; height: number } {
  const { width, height } = container;
  if (isLinear(container)) return { width: Math.max(width * 0.7, text.fontSize * 11), height: Infinity };
  if (container.type === 'ellipse') {
    if (sliceOf(container)) return { width: Math.max(width / Math.SQRT2 - LABEL_PADDING * 2, text.fontSize * 11), height: Infinity };
    return { width: Math.round((width / 2) * Math.SQRT2) - LABEL_PADDING * 2, height: Math.round((height / 2) * Math.SQRT2) - LABEL_PADDING * 2 };
  }
  if (container.type === 'diamond') return { width: Math.round(width / 2) - LABEL_PADDING * 2, height: Math.round(height / 2) - LABEL_PADDING * 2 };
  if (container.type === 'stickynote') return { width: width - NOTE_PADDING * 2, height: height - NOTE_PADDING * 2 - NOTE_FOOTER };
  return { width: width - LABEL_PADDING * 2, height: height - LABEL_PADDING * 2 };
}

/** The shape's height that gives a label `height` room. */
function heightFor(container: DrawingElement, height: number): number {
  const padded = Math.ceil(height) + LABEL_PADDING * 2;
  if (container.type === 'ellipse') return Math.round((padded / Math.SQRT2) * 2);
  if (container.type === 'diamond') return 2 * padded;
  if (container.type === 'stickynote') return Math.ceil(height) + NOTE_PADDING * 2 + NOTE_FOOTER;
  return padded;
}

export const lengthOf = (run: readonly Point[]): number => run.reduce((sum, point, i) => sum + (i ? distance(run[i - 1], point) : 0), 0);

/** The share of the way along a run where it is nearest to a point. */
export function shareAlong(run: readonly Point[], [x, y]: Point): number {
  const total = lengthOf(run);
  let [best, share, gone] = [Infinity, 0.5, 0];
  for (let i = 1; i < run.length; i++) {
    const [[ax, ay], [bx, by]] = [run[i - 1], run[i]];
    const length = distance(run[i - 1], run[i]);
    if (!length) continue;
    const part = Math.max(0, Math.min(1, ((x - ax) * (bx - ax) + (y - ay) * (by - ay)) / length ** 2));
    const away = Math.hypot(x - ax - (bx - ax) * part, y - ay - (by - ay) * part);
    if (away < best) [best, share] = [away, (gone + length * part) / total];
    gone += length;
  }
  return share;
}

/** The middle of an arrow's run, or the share of the way a label was dragged to. */
export function alongRun(run: readonly Point[], share = 0.5): Point {
  const total = lengthOf(run);
  let left = total * share;
  for (let i = 1; i < run.length; i++) {
    const [a, b] = [run[i - 1], run[i]];
    const length = distance(a, b);
    if (length && left <= length) return [a[0] + ((b[0] - a[0]) * left) / length, a[1] + ((b[1] - a[1]) * left) / length];
    left -= length;
  }
  return run[run.length - 1] ?? [0, 0];
}

/** Where a label's box goes on its shape. */
export function labelPlace(container: DrawingElement, text: TextElement): { x: number; y: number } {
  const { width, height } = text;
  const center = centerOf(container);
  const around = ([x, y]: Point) => ({ x: x - width / 2, y: y - height / 2 });
  if (isLinear(container)) {
    const [x, y] = alongRun(runOf(container), text.labelPosition ?? 0.5);
    return around(rotated([container.x + x, container.y + y], center, container.angle));
  }
  const slice = sliceOf(container);
  if (slice) {
    const middle = slice.start + slice.sweep / 2;
    const [rx, ry] = [container.width / 2 + 8, container.height / 2 + 8];
    const [x, y] = rotated([rx * Math.cos(middle), ry * Math.sin(middle)], [0, 0], container.angle);
    const off = Math.hypot(x, y) || 1;
    return around([center[0] + x + ((x / off) * width) / 2, center[1] + y + ((y / off) * height) / 2]);
  }
  const room = labelRoom(container, text);
  const isNote = container.type === 'stickynote';
  const left = isNote ? container.x + NOTE_PADDING : center[0] - room.width / 2;
  const top = isNote ? container.y + NOTE_PADDING : center[1] - room.height / 2;
  const x = text.textAlign === 'left' ? left : text.textAlign === 'right' ? left + room.width - width : left + (room.width - width) / 2;
  let y = text.verticalAlign === 'top' ? top : text.verticalAlign === 'bottom' ? top + room.height - height : top + (room.height - height) / 2;
  // Centered in the whole note, unless that would run into the date.
  if (isNote && text.verticalAlign === 'middle') y = top + Math.min((room.height + NOTE_FOOTER - height) / 2, room.height - height);
  return around(rotated([x + width / 2, y + height / 2], center, container.angle));
}

/** Under a shape, for words that find no room in it. */
export const placeUnder = (shape: DrawingElement, { width, height }: { readonly width: number; readonly height: number }): { x: number; y: number } => {
  const box = boundsOf(shape);
  return { x: box.x + (box.width - width) / 2, y: box.y + box.height + LABEL_PADDING * 2 };
};

/** Words turn with their shape, but for those on a line or a slice. */
export const labelAngle = (container: DrawingElement) => (isLinear(container) || sliceOf(container) ? 0 : container.angle);

/** A note's writing shrinks to fit before the note grows. */
function noteSize(note: StickyNoteElement, text: TextElement, meter: TextMeter): number {
  const most = text.baseFontSize ?? text.fontSize;
  const least = Math.min(NOTE_FONT_LEAST, most);
  const room = labelRoom({ ...note, height: note.baseHeight ?? note.height }, text);
  const { role } = fontOf(text.fontFamily);
  for (let size = most; size > least; size -= 2) {
    const lines = wrapText(text.originalText, room.width, line => meter(line, size, role)).split('\n').length;
    if (lines * size * text.lineHeight <= room.height) return size;
  }
  return least;
}

/** A label wrapped and placed on its shape, and the shape, taller when the text needs it. */
export function labeled<T extends DrawingElement>(container: T, text: TextElement, meter: TextMeter): { container: T; text: TextElement } {
  const isNote = container.type === 'stickynote';
  const fontSize = isNote ? noteSize(container, text, meter) : text.fontSize;
  const { role } = fontOf(text.fontFamily);
  const drawn = wrapText(text.originalText, labelRoom(container, text).width, line => meter(line, fontSize, role));
  const size = measured(text, drawn, meter, fontSize);
  const hasOwnHeight = isLinear(container) || sliceOf(container) !== null;
  let shape = container;
  if (!hasOwnHeight) {
    const base = isNote ? Math.max(NOTE_MIN_SIZE, container.baseHeight ?? container.height) : container.height;
    const needed = heightFor(container, size.height);
    const height = size.height > labelRoom({ ...container, height: base }, text).height ? needed : base;
    if (height !== container.height) shape = { ...container, height };
  }
  const next: TextElement = { ...text, text: drawn, fontSize, ...size, angle: labelAngle(container) };
  if (isNote) Object.assign(next, { baseFontSize: text.baseFontSize ?? text.fontSize });
  return { container: shape, text: { ...next, ...labelPlace(shape, next) } };
}

/** The narrowest a shape may be made for its label: its widest letter still fits a line. */
export function leastWidth(container: DrawingElement, text: TextElement, meter: TextMeter): number {
  if (isLinear(container) || container.type === 'stickynote' || sliceOf(container)) return 1;
  const { role } = fontOf(text.fontFamily);
  const letters = [...new Set(text.originalText.replace(/\s/g, ''))];
  const padded = Math.ceil(Math.max(0, ...letters.map(letter => meter(letter, text.fontSize, role)))) + LABEL_PADDING * 2;
  return container.type === 'ellipse' ? Math.ceil(padded * Math.SQRT2) : container.type === 'diamond' ? padded * 2 : padded;
}

/** Text on its own, wrapped in its box or taking the width it needs. */
export function laidOut(text: TextElement, meter: TextMeter): TextElement {
  const { role } = fontOf(text.fontFamily);
  const drawn = text.autoResize ? text.originalText : wrapText(text.originalText, text.width, line => meter(line, text.fontSize, role));
  const { width, height } = measured(text, drawn, meter);
  if (!text.autoResize) return { ...text, text: drawn, height };
  // The edge the text is aligned to stays where it is.
  const x = text.textAlign === 'center' ? text.x + (text.width - width) / 2 : text.textAlign === 'right' ? text.x + text.width - width : text.x;
  return { ...text, text: drawn, x, width, height };
}

/** Wrapping puts an accent and its letter together, which may have come as two characters. */
const lettersOf = (text: string) => text.replace(/\s+/g, '').normalize('NFC');
/** Whether what is drawn is what was written, line breaks aside. */
export const saysItsWords = ({ text, originalText }: TextElement): boolean => text === originalText || lettersOf(text) === lettersOf(originalText);
