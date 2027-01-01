import type { DrawingElement, ElementBase, ElementType } from './types.ts';

export const INK = '#1e1e1e';
export const PAPER = '#ffffff';
export const NOTE_PAPER = '#ffdf6b';
/** Papers to choose from, pale enough for every color on them. */
export const PAPERS = { white: PAPER, gray: '#f8f9fa', blue: '#f5faff', cream: '#fffce8', rose: '#fdf8f6' } as const;

/** The format's own first colors, so a drawing looks at home in any app that opens it; a dark page maps them when it draws. */
export const STROKES = { ink: INK, red: '#e03131', green: '#2f9e44', blue: '#1971c2', yellow: '#f08c00', violet: '#6741d9', teal: '#0c8599', rust: '#e8590c' } as const;
/** Pale fills that go with `STROKES`. */
export const FILLS = { none: 'transparent', pink: '#ffc9c9', mint: '#b2f2bb', sky: '#a5d8ff', cream: '#ffec99', lilac: '#d0bfff', aqua: '#99e9f2', peach: '#ffd8a8' } as const;

export const STROKE_WIDTHS = [1, 2, 4] as const;
export const PEN_WIDTHS = [0.5, 1, 2] as const;
export const FONT_SIZES = [16, 20, 28, 36] as const;
export const DEFAULT_FONT_SIZE = 20;
export const NOTE_SIZE = 250;
export const NOTE_MIN_SIZE = 75;

/** Space between a shape's box and its label. */
export const LABEL_PADDING = 5;
export const NOTE_PADDING = 16;

/** What keeps a drawing quick on a phone: room for 10,000 ordinary elements. `bytes` counts the elements alone, about as they are stored without indentation, `pictureBytes` the pictures as stored. */
export const LIMITS = { elements: 10_000, bytes: 8_000_000, pictureBytes: 10_000_000, strokePoints: 2_000 } as const;

/** How far from 0 a thing may be and how large: beyond, sums lose their last digits and a fill takes more lines than memory holds. */
export const FURTHEST = 1e9;
export const LARGEST = 1e6;

export const HAND_FONT = 5;

/** The kinds of lettering. Which font draws each is up to the board's `fonts`. */
export type FontRole = 'hand' | 'sans' | 'code';

interface Font {
  readonly role: FontRole;
  readonly lineHeight: number;
  /** How high and low letters reach, in em, for a baseline where other tools put it. */
  readonly ascent: number;
  readonly descent: number;
}

const font = (role: FontRole, lineHeight: number, ascent: number, descent: number): Font => ({ role, lineHeight, ascent, descent });

/** The format's numbered fonts. */
const FONTS: Readonly<Record<number, Font>> = {
  1: font('hand', 1.25, 0.886, 0.374),
  2: font('sans', 1.15, 1577 / 2048, 471 / 2048),
  3: font('code', 1.2, 1900 / 2048, 480 / 2048),
  5: font('hand', 1.25, 0.886, 0.374),
  6: font('sans', 1.25, 1.011, 0.353),
  7: font('sans', 1.15, 0.923, 0.22),
  8: font('code', 1.25, 0.75, 0.25),
  9: font('sans', 1.15, 1854 / 2048, 434 / 2048),
  10: font('sans', 1.25, 1021 / 2048, 287 / 2048),
};

/** The font a new text of each role is written in, by the number a file has for it. */
export const ROLE_FONTS: Readonly<Record<FontRole, number>> = { hand: HAND_FONT, sans: 6, code: 8 };

/** A family this version does not know is most likely a plain one: handwriting would change the drawing's tone. */
export const fontOf = (family: number | string): Font => (typeof family === 'number' && FONTS[family]) || FONTS[6];

const COMMON = {
  angle: 0,
  strokeColor: INK,
  backgroundColor: 'transparent',
  fillStyle: 'solid',
  strokeWidth: 2,
  strokeStyle: 'solid',
  roughness: 1,
  opacity: 100,
  groupIds: [],
  frameId: null,
  index: null,
  roundness: null,
  seed: 1,
  version: 1,
  versionNonce: 0,
  isDeleted: false,
  boundElements: [],
  updated: 1,
  link: null,
  locked: false,
} satisfies Partial<ElementBase>;

export const commonDefaults = (): typeof COMMON => ({ ...COMMON, groupIds: [], boundElements: [] });

const KNOWN: ReadonlySet<string> = new Set<ElementType>([
  'rectangle', 'diamond', 'ellipse', 'stickynote', 'text', 'line', 'arrow', 'freedraw', 'image', 'frame', 'magicframe', 'embeddable', 'iframe',
]);

/** What can carry words of its own: a shape's label, an arrow's caption. */
export const canHoldText = ({ type }: { readonly type: string }) => type === 'rectangle' || type === 'diamond' || type === 'ellipse' || type === 'stickynote' || type === 'arrow';

/** Whether this version can draw and edit the element; another is kept and shown as its box. */
export const isKnownElement = (element: { readonly type: string }): element is DrawingElement => KNOWN.has(element.type);
