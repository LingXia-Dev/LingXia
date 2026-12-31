import { inkOn } from '../draw/color.ts';
import { DEFAULT_FONT_SIZE, type FontRole, INK, NOTE_MIN_SIZE, NOTE_PAPER, ROLE_FONTS, commonDefaults, fontOf } from '../schema/defaults.ts';
import { shown, valueProblem } from '../schema/fields.ts';
import type { ArrowElement, DrawingElement, ElementBase, FillStyle, FreedrawElement, ImageElement, LineElement, Point, Roundness, ShapeElement, StrokeStyle, TextAlign, TextElement } from '../schema/types.ts';
import { placedPoints } from '../geometry/box.ts';

const LETTERS = 'abcdefghijklmnopqrstuvwxyz0123456789';

export function newId(): string {
  let id = '';
  while (id.length < 16) id += LETTERS[Math.floor(Math.random() * LETTERS.length)];
  return id;
}

export const newSeed = (): number => Math.floor(Math.random() * 2 ** 31) || 1;

/** What a new element is drawn with. */
export interface Style {
  /** Hex, or `transparent`, as on a light page; a dark page maps it. */
  readonly strokeColor: string;
  /** Words follow the outline and turn light on a dark fill unless set here, and on standalone text this wins over `strokeColor`. */
  readonly textColor?: string;
  /** The fill, as `strokeColor`. */
  readonly backgroundColor: string;
  readonly fillStyle: FillStyle;
  /** Above 0, at most 1000. The editor offers 1, 2 and 4. */
  readonly strokeWidth: number;
  readonly strokeStyle: StrokeStyle;
  /** 0 neat, 1 hand-drawn, 2 loose. */
  readonly roughness: number;
  /** 0 to 100. */
  readonly opacity: number;
  /** Corners of a shape, bends of a line. Unset is round. */
  readonly rounded: boolean;
  /** The kind of lettering; `fonts` on the board says which font draws each. */
  readonly fontFamily: FontRole;
  /** Above 0. The editor offers 16, 20, 28 and 36. */
  readonly fontSize: number;
  /** How lines of text line up. Labels are centered by default. */
  readonly textAlign: TextAlign;
  /** Null is none. */
  readonly startArrowhead: ArrowElement['startArrowhead'];
  readonly endArrowhead: ArrowElement['endArrowhead'];
  /** An arrow in right angles. Unset is not. */
  readonly elbowed: boolean;
}

export const DEFAULT_STYLE: Style = {
  strokeColor: INK,
  textColor: undefined,
  backgroundColor: 'transparent',
  fillStyle: 'solid',
  strokeWidth: 2,
  strokeStyle: 'solid',
  roughness: 1,
  opacity: 100,
  rounded: true,
  fontFamily: 'hand',
  fontSize: DEFAULT_FONT_SIZE,
  textAlign: 'left',
  startArrowhead: null,
  endArrowhead: 'arrow',
  elbowed: false,
};

/** A file may hold any CSS color; what is written here is hex, which a dark page and every other app can read. */
export const isColor = (value: unknown): boolean => typeof value === 'string' && /^(?:transparent|#[0-9a-f]{3,4}|#[0-9a-f]{6}|#[0-9a-f]{8})$/i.test(value);

/** Why a style cannot hold this, or null. */
export function styleProblem(key: string, value: unknown): string | null {
  if (key === 'strokeColor' || key === 'backgroundColor' || key === 'textColor')
    return isColor(value) ? null : `"${key}" must be hex, such as ${key === 'backgroundColor' ? 'FILLS.sky or "#a5d8ff"' : 'STROKES.red or "#e03131"'}, or "transparent", not ${shown(value)}.`;
  if (key === 'fontFamily') return Object.prototype.hasOwnProperty.call(ROLE_FONTS, value as string) ? null : `"fontFamily" must be one of ${Object.keys(ROLE_FONTS).join(', ')}, not ${shown(value)}.`;
  if (key === 'rounded') return typeof value === 'boolean' ? null : `"rounded" must be true or false, not ${shown(value)}.`;
  return valueProblem(key, value);
}

/** How each type rounds its corners. */
export const roundnessFor = (type: DrawingElement['type'], rounded: boolean): Roundness | null => (rounded ? { type: type === 'rectangle' || type === 'image' ? 3 : 2 } : null);

function base(style: Style): Omit<ElementBase, 'x' | 'y' | 'width' | 'height'> {
  const { strokeColor, backgroundColor, fillStyle, strokeWidth, strokeStyle, roughness, opacity } = style;
  const seed = newSeed();
  return { ...commonDefaults(), id: newId(), strokeColor, backgroundColor, fillStyle, strokeWidth, strokeStyle, roughness, opacity, seed, versionNonce: seed };
}

export interface Place {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
}

/** The shapes `sketch().shape` and an agent draw. */
export type ShapeType = 'rectangle' | 'diamond' | 'ellipse' | 'stickynote' | 'frame';

export function newShape(type: ShapeType, place: Place, style: Style = DEFAULT_STYLE): DrawingElement {
  const common = { ...base(style), ...place };
  // fixed color: stored in the file; the frame's gray in every app that opens it
  if (type === 'frame') return { ...common, type, name: null, strokeColor: '#bbbbbb', backgroundColor: 'transparent', roughness: 0, roundness: null, strokeWidth: 2, strokeStyle: 'solid' };
  if (type === 'stickynote')
    return { ...common, type, width: Math.max(NOTE_MIN_SIZE, place.width), height: Math.max(NOTE_MIN_SIZE, place.height), baseHeight: Math.max(NOTE_MIN_SIZE, place.height), created: null, roundness: null, backgroundColor: style.backgroundColor === 'transparent' ? NOTE_PAPER : style.backgroundColor };
  return { ...common, type, roundness: type === 'ellipse' ? null : roundnessFor(type, style.rounded) } as ShapeElement;
}

export function newText(text: string, place: { readonly x: number; readonly y: number; readonly width?: number }, style: Style = DEFAULT_STYLE, container: DrawingElement | null = null): TextElement {
  const fontFamily = ROLE_FONTS[style.fontFamily];
  const { lineHeight } = fontOf(fontFamily);
  return {
    ...base(style),
    type: 'text',
    x: place.x,
    y: place.y,
    width: place.width ?? 0,
    height: style.fontSize * lineHeight,
    backgroundColor: 'transparent',
    strokeColor: style.textColor ?? (container ? inkOn(container) : style.strokeColor),
    text,
    originalText: text,
    fontSize: style.fontSize,
    fontFamily,
    lineHeight,
    textAlign: container ? 'center' : style.textAlign,
    verticalAlign: container ? 'middle' : 'top',
    containerId: container?.id ?? null,
    autoResize: place.width === undefined,
    groupIds: container?.groupIds ?? [],
    frameId: container?.frameId ?? null,
  };
}

/** A line or an arrow along points of the drawing. */
export function newLinear(type: 'line' | 'arrow', points: readonly Point[], style: Style = DEFAULT_STYLE): LineElement | ArrowElement {
  const elbowed = type === 'arrow' && style.elbowed;
  const common = { ...base(style), ...placedPoints(points), roundness: roundnessFor(type, style.rounded && !elbowed), startBinding: null, endBinding: null };
  if (type === 'line') return { ...common, type, startArrowhead: null, endArrowhead: null };
  return { ...common, type, backgroundColor: 'transparent', startArrowhead: style.startArrowhead, endArrowhead: style.endArrowhead, elbowed };
}

const hundredth = (value: number) => Math.round(value * 100) / 100;

interface Extent { left: number; top: number; right: number; bottom: number }
const extents = new WeakMap<FreedrawElement, Extent>();

/** A pen stroke. `pressures` is empty for a finger or a mouse, whose width then follows its speed; `streamline` smooths, 0 to 1. */
export function newStroke(points: readonly Point[], pressures: readonly number[], style: Style = DEFAULT_STYLE, streamline = 0.5, previous?: FreedrawElement): FreedrawElement {
  const before = previous && extents.get(previous);
  const run = before ? previous!.points.slice() : [];
  const force = before ? previous!.pressures.slice() : [];
  const [x, y] = [hundredth(points[0][0]), hundredth(points[0][1])];
  let { left, top, right, bottom } = before ?? { left: x, top: y, right: x, bottom: y };
  for (let i = run.length; i < points.length; i++) {
    const [px, py] = [hundredth(points[i][0]), hundredth(points[i][1])];
    left = Math.min(left, px);
    top = Math.min(top, py);
    right = Math.max(right, px);
    bottom = Math.max(bottom, py);
    run.push([hundredth(px - x), hundredth(py - y)]);
  }
  for (let i = force.length; i < pressures.length; i++) force.push(hundredth(pressures[i]));
  const shape: FreedrawElement = {
    ...base(style),
    ...(previous && { id: previous.id, seed: previous.seed }),
    x, y, width: right - left, height: bottom - top,
    points: run,
    type: 'freedraw',
    strokeStyle: 'solid',
    roundness: null,
    pressures: force,
    simulatePressure: pressures.length === 0,
    strokeOptions: { variability: 'variable', streamline },
  };
  extents.set(shape, { left, top, right, bottom });
  return shape;
}

/** A picture whose bytes are the drawing's file `fileId`. */
export const newImage = (fileId: string, place: Place): ImageElement => ({
  ...base({ ...DEFAULT_STYLE, strokeColor: 'transparent' }), ...place, type: 'image', fileId, status: 'saved', scale: [1, 1], crop: null,
});
