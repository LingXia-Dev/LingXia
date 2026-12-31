import { FURTHEST, LARGEST, isKnownElement } from './defaults.ts';
import type { Arrowhead, DrawingElement, FillStyle, ImageElement, Point, StrokeStyle, TextAlign, VerticalAlign } from './types.ts';

/** Fields that say how an element is stored rather than what it is, or follow from others; ops never set them. */
export type KeptField = 'id' | 'type' | 'version' | 'versionNonce' | 'index' | 'isDeleted' | 'seed' | 'updated' | 'boundElements';

type FieldOf<E> = E extends unknown ? Exclude<keyof E, KeptField> : never;
/** What a field holds in the elements that have it; null takes one away that may be left out. */
type ValueOf<E, K extends PropertyKey> = E extends unknown ? (K extends keyof E ? (undefined extends E[K] ? Exclude<E[K], undefined> | null : E[K]) : never) : never;

/** Element fields an `update` may set. */
export type ElementPatch = { readonly [K in FieldOf<DrawingElement>]?: ValueOf<DrawingElement, K> };

type Rule = readonly [takes: (value: unknown) => boolean, words: string];

const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === 'object' && value !== null && !Array.isArray(value);
const isNumber = (value: unknown): value is number => typeof value === 'number' && Number.isFinite(value);
const isWithin = (value: unknown, least: number, most: number) => isNumber(value) && value >= least && value <= most;
export const isPoint = (value: unknown): value is Point => Array.isArray(value) && isWithin(value[0], -FURTHEST, FURTHEST) && isWithin(value[1], -FURTHEST, FURTHEST);
const listOf = (takes: (value: unknown) => boolean) => (value: unknown) => Array.isArray(value) && value.every(takes);

const number: Rule = [isNumber, 'a number'];
const between = (least: number, most: number): Rule => [value => isWithin(value, least, most), `a number from ${least} to ${most}`];
const above = (most: number): Rule => [value => isWithin(value, 0, most) && value !== 0, `a number above 0, at most ${most}`];
const place: Rule = [value => isWithin(value, -FURTHEST, FURTHEST), 'a number within a billion of 0'];
const size = between(0, LARGEST);
const word: Rule = [value => typeof value === 'string', 'text'];
const flag: Rule = [value => typeof value === 'boolean', 'true or false'];
const oneOf = <T extends string>(...values: readonly T[]): Rule => [value => (values as readonly unknown[]).includes(value), `one of ${values.join(', ')}`];
const orNull = ([takes, words]: Rule): Rule => [value => value === null || takes(value), `${words}, or null`];

const points: Rule = [value => listOf(isPoint)(value) && (value as unknown[]).length > 0, 'a list of [x, y]'];
const binding = orNull([value => isRecord(value) && typeof value.elementId === 'string' && isPoint(value.fixedPoint), '{ elementId, fixedPoint, mode }']);
const HEADS: readonly Arrowhead[] = [
  'arrow', 'bar', 'circle', 'circle_outline', 'triangle', 'triangle_outline', 'diamond', 'diamond_outline',
  'cardinality_one', 'cardinality_many', 'cardinality_one_or_many', 'cardinality_exactly_one', 'cardinality_zero_or_one', 'cardinality_zero_or_many',
];
const head = orNull(oneOf(...HEADS));

type Rules<E> = { readonly [K in Exclude<keyof E, KeptField>]-?: Rule };
type Own<T extends DrawingElement['type']> = Omit<Rules<Extract<DrawingElement, { readonly type: T }>>, keyof typeof COMMON>;

const COMMON = {
  x: place, y: place, width: size, height: size, angle: number,
  strokeColor: word, backgroundColor: word,
  fillStyle: oneOf<FillStyle>('hachure', 'cross-hatch', 'zigzag', 'solid'),
  strokeWidth: above(1_000),
  strokeStyle: oneOf<StrokeStyle>('solid', 'dashed', 'dotted'),
  roundness: orNull([value => isRecord(value) && (value.type === 1 || value.type === 2 || value.type === 3) && (value.value === undefined || isWithin(value.value, 0, LARGEST)), '{ type: 1, 2 or 3 }']),
  roughness: between(0, 100),
  opacity: between(0, 100),
  groupIds: [listOf(value => typeof value === 'string'), 'a list of ids'],
  frameId: orNull(word), link: orNull(word), locked: flag,
  customData: orNull([isRecord, 'an object']),
} satisfies Rules<Omit<DrawingElement, 'never'>> & Record<string, Rule>;

const line: Own<'line'> = { points, startArrowhead: head, endArrowhead: head, startBinding: binding, endBinding: binding, polygon: orNull(flag) };
const frame: Own<'frame'> = { name: orNull(word) };

/** The last day a `Date` can say, in milliseconds. */
const LATEST = 8.64e15;

const OWN: { readonly [T in DrawingElement['type']]: Own<T> } = {
  rectangle: {}, diamond: {}, embeddable: {}, iframe: {},
  ellipse: { arc: orNull([value => isRecord(value) && isNumber(value.start) && isWithin(value.sweep, 0, Math.PI * 2) && value.sweep !== 0, '{ start, sweep } with a sweep above 0, at most a whole turn']) },
  stickynote: { baseHeight: orNull(size), created: orNull([value => isWithin(value, -LATEST, LATEST), 'a date in milliseconds']) },
  text: {
    text: word, originalText: word, fontSize: above(10_000), lineHeight: above(100),
    fontFamily: [value => isNumber(value) || typeof value === 'string', 'a font’s number or name'],
    textAlign: oneOf<TextAlign>('left', 'center', 'right'),
    verticalAlign: oneOf<VerticalAlign>('top', 'middle', 'bottom'),
    containerId: orNull(word), autoResize: flag, labelPosition: orNull(number), baseFontSize: orNull(above(10_000)),
  },
  line,
  arrow: {
    points, startArrowhead: head, endArrowhead: head, startBinding: binding, endBinding: binding, elbowed: flag,
    fixedSegments: orNull([listOf(value => isRecord(value) && isNumber(value.index) && isPoint(value.start) && isPoint(value.end)), 'a list of { index, start, end }']),
    startIsSpecial: orNull(flag), endIsSpecial: orNull(flag),
  },
  freedraw: { points, pressures: [listOf(isNumber), 'a list of numbers'], simulatePressure: flag, strokeOptions: orNull([value => isRecord(value) && (value.streamline === undefined || isWithin(value.streamline, 0, 1)), '{ variability, streamline }']) },
  image: {
    fileId: orNull(word), status: oneOf<ImageElement['status']>('pending', 'saved', 'error'), scale: [isPoint, '[1 or -1, 1 or -1]'],
    crop: orNull([value => isRecord(value) && ['x', 'y'].every(key => isNumber(value[key])) && ['width', 'height', 'naturalWidth', 'naturalHeight'].every(key => isWithin(value[key], 0, LARGEST) && value[key] !== 0), '{ x, y, width, height, naturalWidth, naturalHeight }']),
  },
  frame, magicframe: frame,
};

const RULES = new Map<string, ReadonlyMap<string, Rule>>(Object.entries(OWN).map(([type, own]) => [type, new Map<string, Rule>(Object.entries({ ...COMMON, ...own }))]));
const common = new Map<string, Rule>(Object.entries(COMMON));

/** Read piece by piece, or repaired later with the elements around them. */
const READ_APART: ReadonlySet<string> = new Set(['points', 'pressures', 'groupIds', 'fixedSegments', 'startBinding', 'endBinding', 'customData']);
/** A word of a later version stays: it is drawn as the plain kind. */
const OPEN_WORDS: ReadonlySet<string> = new Set(['fillStyle', 'strokeStyle', 'startArrowhead', 'endArrowhead', 'status']);

/** The fields of an element from a file that hold what no such field can. */
export function wrongFields(element: Readonly<Record<string, unknown>>): string[] {
  const wrong: string[] = [];
  for (const [key, [takes]] of RULES.get(element.type as string) ?? common) {
    const value = element[key];
    if (value !== undefined && !READ_APART.has(key) && !takes(value) && !(OPEN_WORDS.has(key) && typeof value === 'string' && value)) wrong.push(key);
  }
  return wrong;
}

const ALL = new Map([...RULES.values()].flatMap(rules => [...rules]));
export const shown = (value: unknown) => (typeof value === 'number' ? String(value) : JSON.stringify(value) ?? String(value)).slice(0, 40);

/** Why no element that has the field can hold this in it, or null. */
export function valueProblem(key: string, value: unknown): string | null {
  const rule = ALL.get(key);
  return !rule || rule[0](value) ? null : `"${key}" must be ${rule[1]}, not ${shown(value)}.`;
}

/** Why a field cannot be set to this on an element, or null. One the file brought that nobody here knows takes anything. */
export function fieldProblem(element: DrawingElement, key: string, value: unknown): string | null {
  const rules = RULES.get(element.type) ?? common;
  const rule = rules.get(key);
  if (rule) return rule[0](value) ? null : `"${key}" must be ${rule[1]}, not ${shown(value)}.`;
  if (Object.prototype.hasOwnProperty.call(element, key)) return null;
  return `"${key.slice(0, 40)}" is not a field of ${isKnownElement(element) ? `a ${element.type}` : 'this element'}. It has ${[...rules.keys()].join(', ')}.`;
}
