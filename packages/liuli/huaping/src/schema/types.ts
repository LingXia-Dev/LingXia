import type { Point } from '../rough/types.ts';

export type { Point } from '../rough/types.ts';

/** How a fill is drawn: evenly, or in pen lines. */
export type FillStyle = 'hachure' | 'cross-hatch' | 'zigzag' | 'solid';
/** How a line is drawn. */
export type StrokeStyle = 'solid' | 'dashed' | 'dotted';
/** How the lines of a text line up. */
export type TextAlign = 'left' | 'center' | 'right';
/** Where a label stands in its shape. */
export type VerticalAlign = 'top' | 'middle' | 'bottom';

/** What an arrow ends in; the `cardinality_` ones are for diagrams of data. */
export type Arrowhead =
  | 'arrow'
  | 'bar'
  | 'circle'
  | 'circle_outline'
  | 'triangle'
  | 'triangle_outline'
  | 'diamond'
  | 'diamond_outline'
  | 'cardinality_one'
  | 'cardinality_many'
  | 'cardinality_one_or_many'
  | 'cardinality_exactly_one'
  | 'cardinality_zero_or_one'
  | 'cardinality_zero_or_many';

/** How corners are rounded: 1 and 2 by a quarter of the side, 3 by `value` (32) and less on small shapes. */
export interface Roundness {
  readonly type: 1 | 2 | 3;
  readonly value?: number;
}

/** An arrow or a label that belongs to an element, kept on the element. */
export interface BoundElement {
  readonly id: string;
  readonly type: 'arrow' | 'text';
}

/** Where an arrow's end is attached: a point of the element's box as a share of its size. */
export interface Binding {
  readonly elementId: string;
  readonly fixedPoint: Point;
  /** `orbit` stops the arrow short of the outline; `inside` runs it to the point itself. */
  readonly mode: 'orbit' | 'inside' | 'skip';
}

/** What every element has. Fields this version does not know are kept as they came. */
export interface ElementBase {
  readonly id: string;
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
  /** Radians, clockwise about the center of the box. */
  readonly angle: number;
  readonly strokeColor: string;
  readonly backgroundColor: string;
  readonly fillStyle: FillStyle;
  readonly strokeWidth: number;
  readonly strokeStyle: StrokeStyle;
  readonly roundness: Roundness | null;
  readonly roughness: number;
  /** 0 to 100. */
  readonly opacity: number;
  /** Fixes the hand-drawn line, so the shape looks the same everywhere. */
  readonly seed: number;
  /** Goes up with every change; an edit made against an older one is refused as stale. */
  readonly version: number;
  readonly versionNonce: number;
  /** Sorts as the drawing order; the array order is what counts here. */
  readonly index: string | null;
  readonly isDeleted: boolean;
  /** Innermost group first. */
  readonly groupIds: readonly string[];
  readonly frameId: string | null;
  readonly boundElements: readonly BoundElement[] | null;
  readonly updated: number;
  readonly link: string | null;
  /** Agents cannot change it and `sketch().remove` refuses it. A press can select it to unlock it. The app can still move and style it. */
  readonly locked: boolean;
  /** The app's own, kept with the element: plain JSON. */
  readonly customData?: Readonly<Record<string, unknown>>;
}

/** A rectangle. */
export interface RectangleElement extends ElementBase {
  readonly type: 'rectangle';
}

/** A diamond. */
export interface DiamondElement extends ElementBase {
  readonly type: 'diamond';
}

/** An ellipse, or a slice of one. */
export interface EllipseElement extends ElementBase {
  readonly type: 'ellipse';
  /** A slice of it instead of the whole, in radians clockwise from the right. */
  readonly arc?: { readonly start: number; readonly sweep: number } | null;
}

/** A sticky note, which its text makes taller. */
export interface StickyNoteElement extends ElementBase {
  readonly type: 'stickynote';
  /** The height it returns to when its text gets shorter. */
  readonly baseHeight?: number;
  readonly created?: number | null;
}

/** A text of its own, or the label of a shape or an arrow. */
export interface TextElement extends ElementBase {
  readonly type: 'text';
  /** As drawn, with the line breaks that wrapping put in. */
  readonly text: string;
  /** As typed. */
  readonly originalText: string;
  readonly fontSize: number;
  readonly fontFamily: number | string;
  readonly lineHeight: number;
  readonly textAlign: TextAlign;
  readonly verticalAlign: VerticalAlign;
  /** The shape or arrow it labels. */
  readonly containerId: string | null;
  /** Whether the box follows the text; false wraps the text in the box. */
  readonly autoResize: boolean;
  /** How far along its arrow a label sits, 0 to 1; the middle when null. */
  readonly labelPosition?: number | null;
  readonly baseFontSize?: number | null;
}

/** A line through points. */
export interface LineElement extends ElementBase {
  readonly type: 'line';
  /** From `x`, `y`; the first is the origin. */
  readonly points: readonly Point[];
  readonly startArrowhead: Arrowhead | null;
  readonly endArrowhead: Arrowhead | null;
  readonly startBinding: Binding | null;
  readonly endBinding: Binding | null;
  /** Closed, so it can be filled. @default false */
  readonly polygon?: boolean;
}

/** A stretch of a right-angled arrow that stays where it was put. */
export interface FixedSegment {
  /** The number of the point it ends at. */
  readonly index: number;
  readonly start: Point;
  readonly end: Point;
}

/** An arrow, whose ends may be attached to elements. */
export interface ArrowElement extends ElementBase {
  readonly type: 'arrow';
  readonly points: readonly Point[];
  readonly startArrowhead: Arrowhead | null;
  readonly endArrowhead: Arrowhead | null;
  readonly startBinding: Binding | null;
  readonly endBinding: Binding | null;
  /** Runs in right angles. */
  readonly elbowed: boolean;
  /** Stretches of a right-angled run the person put by hand. */
  readonly fixedSegments?: readonly FixedSegment[] | null;
  /** The start has a corner of its own before the first hand-put stretch. Unset or null, it has none. */
  readonly startIsSpecial?: boolean | null;
  /** The same for the end, after the last one. Unset or null, it has none. */
  readonly endIsSpecial?: boolean | null;
}

/** A pen stroke. */
export interface FreedrawElement extends ElementBase {
  readonly type: 'freedraw';
  readonly points: readonly Point[];
  readonly pressures: readonly number[];
  readonly simulatePressure: boolean;
  readonly strokeOptions?: { readonly variability: 'variable' | 'constant'; readonly streamline: number };
}

/** The part of a picture that shows, in its own pixels. */
export interface ImageCrop {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
  readonly naturalWidth: number;
  readonly naturalHeight: number;
}

/** A picture; its bytes are the drawing's file `fileId`. */
export interface ImageElement extends ElementBase {
  readonly type: 'image';
  readonly fileId: string | null;
  readonly status: 'pending' | 'saved' | 'error';
  /** -1 mirrors that axis. */
  readonly scale: Point;
  readonly crop: ImageCrop | null;
}

/** A frame, which holds the elements that name it as their `frameId`. */
export interface FrameElement extends ElementBase {
  readonly type: 'frame' | 'magicframe';
  readonly name: string | null;
}

/** A web page in the drawing; shown as a box with its address. */
export interface EmbedElement extends ElementBase {
  readonly type: 'embeddable' | 'iframe';
}

/** What holds a label and can be drawn as a box. */
export type ShapeElement = RectangleElement | DiamondElement | EllipseElement | StickyNoteElement;
/** What runs through points. */
export type LinearElement = LineElement | ArrowElement;

/** Anything on a drawing; `type` tells which. */
export type DrawingElement = ShapeElement | TextElement | LinearElement | FreedrawElement | ImageElement | FrameElement | EmbedElement;
/** The `type` of an element. */
export type ElementType = DrawingElement['type'];

/** The bytes of a picture, which any number of image elements show. */
export interface DrawingFile {
  readonly id: string;
  readonly mimeType: string;
  /** The whole picture as a `data:` address. */
  readonly dataURL: string;
  readonly created: number;
  readonly lastRetrieved?: number;
}

/** A picture on its way into a drawing, with its size in pixels. */
export interface PickedImage {
  /** The same for the same picture, as a hash of it, so a second use adds no second copy. */
  readonly id: string;
  readonly mimeType: string;
  /** A `data:` address with the whole picture. */
  readonly dataUrl: string;
  readonly width: number;
  readonly height: number;
}

/** What a drawing says about itself rather than its elements. */
export interface DrawingState {
  readonly viewBackgroundColor: string;
  readonly gridSize?: number;
  readonly gridStep?: number;
  /** @default false */
  readonly gridModeEnabled?: boolean;
}

/** A drawing in the open scene format. What it holds beyond these fields is kept and written back. */
export interface Drawing {
  readonly type: 'excalidraw';
  readonly version: number;
  readonly source: string;
  /** In drawing order, the last on top. Skip deleted elements that stay in the list with `isDeleted: true`. */
  readonly elements: readonly DrawingElement[];
  readonly appState: DrawingState;
  readonly files: Readonly<Record<string, DrawingFile>>;
  /** What the file held that this version cannot read. It is not shown, and is written back as it was. */
  readonly unreadElements?: readonly UnreadElement[];
  /** What the file had in fields that cannot hold it. Something plain stands in its place, and it is written back until somebody changes the field. */
  readonly unreadFields?: readonly UnreadField[];
}

/** An element as the file had it. */
export interface UnreadElement {
  readonly element: unknown;
  /** The element it was on top of; null at the bottom. */
  readonly over: string | null;
}

/** A field as the file had it. */
export interface UnreadField {
  /** The element's; null for one of the drawing's `appState`. */
  readonly id: string | null;
  readonly field: string;
  readonly was: unknown;
  /** What was read in its place. As long as the element has this, nobody changed it. */
  readonly is: Readonly<Record<string, unknown>>;
  /** How many changes to the field have not been taken back. While there is one, the field is what it was changed to. */
  readonly edits?: number;
}

/** What kind of problem it is, for code to act on. */
export type ProblemCode =
  | 'NOT_A_DRAWING'
  /** Could not be read. One of a file stays in the file; one handed in is refused. */
  | 'BAD_ELEMENT'
  /** Held what no such field can. It is shown in a plain way, and the file keeps it until somebody changes the field. */
  | 'BAD_FIELD'
  /** Shared its id with another element, and has a new one. */
  | 'NEW_ID'
  | 'BAD_OP'
  | 'STALE_ELEMENT'
  /** It would take away or hide what somebody else put there since. */
  | 'OTHERS_WORK'
  /** Something was taken off, and words that somebody put on it later stay. */
  | 'WORDS_STAY'
  | 'NO_ELEMENT'
  | 'LOCKED_ELEMENT'
  | 'TOO_LARGE'
  | 'BAD_PICTURE'
  /** By itself it is more than the pictures of a drawing may take. */
  | 'PICTURE_TOO_LARGE'
  /** The drawing shows a picture it does not have. */
  | 'NO_PICTURE'
  /** The file holds something that would be gone if it were saved over, so it is not. */
  | 'NOT_WHOLE'
  /** An earlier draft waits until what was drawn since is saved. */
  | 'UNSAVED'
  /** Words are being typed that could not be put on the drawing. */
  | 'UNFINISHED_TEXT'
  | 'READ_ONLY'
  /** The drawing is not open: its source was closed, or it is there no more. */
  | 'NOT_OPEN';

/** Why something could not be read, changed or saved. */
export interface Problem {
  readonly code: ProblemCode;
  /** For an agent or a log; pages word the code themselves. */
  readonly message: string;
  readonly elementId?: string;
  /** With `BAD_FIELD`: which. */
  readonly field?: string;
  /** With `STALE_ELEMENT`: the element as it is now. */
  readonly current?: DrawingElement;
  /** With `OTHERS_WORK` and `WORDS_STAY`: the name of the agent whose work it is; left out for a person's. */
  readonly by?: string;
}
