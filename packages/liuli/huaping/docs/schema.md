<!-- Generated from the types by scripts/schema-doc.mjs; do not edit. -->

# Drawings and `nav`

The functions and types of `@liulidesign/huaping/schema`, for Logic and pages, and the handle of `useHuapingNav()`.
To write a drawing or change one by names see [sketch](sketch.md). For the source see [its reference](source.md).

- [Edits](#edits) · [Reading and writing](#reading-and-writing) · [Constants](#constants) · [`nav`](#nav) · [Types](#types)

## Edits

Use [`sketch()`](#sketch) to edit a drawing. The same calls work in `source.edit`, `agent.edit` and `nav.edit`.

```ts
// logic/tidy.ts
import type { HuapingSource } from '@liulidesign/huaping/source';

export function tidy(source: HuapingSource, ids: readonly string[]) {
  return source.edit(plan => plan.align(ids, 'left').distribute(ids, 'y'), { by: 'person' });
}
```

## Reading and writing

### emptyDrawing

```ts
emptyDrawing(): Drawing
```

A drawing with nothing on it.

### parseDrawing

```ts
parseDrawing(input: unknown): Parsed
```

A drawing from a file's text or its parsed JSON. Older files are brought up to date, references are made to agree, and an element or a field that cannot be read is put aside with a problem, to be written back as it is. Of two with one id, the second is renamed. A file already in order comes back unchanged.

### serializeDrawing

```ts
serializeDrawing(drawing: Drawing, indent: string | number = 2): string
```

The drawing as the text of a file, with two spaces for each step in, or what `indent` says; 0 or '' puts it on one line.

### applyOps

```ts
applyOps(drawing: Drawing, ops: readonly DrawingOp[], options: ApplyOptions = {}): Applied
```

Applies all ops or none. If one has a problem, `drawing` is the one you gave.

### textOf

```ts
textOf(drawing: Drawing): string
textOf(drawing: Drawing, id: string): string
```

What a drawing says, for search, an outline and a screen reader: all its words, top to bottom. The words of one element as they were typed: a text's own, the label of a shape or an arrow, a frame's name. Empty when it has none or is not there.

### drawingToSvg

```ts
drawingToSvg(drawing: Drawing, options: SvgOptions = {}): string
```

The drawing as an SVG picture, from the same paths its canvas shows, however large; in Logic and in a page.

### sketch

```ts
sketch(from?: Drawing): Sketch
```

A sketch from nothing, or one that goes on from `from`.

### SketchError

What `sketch()` throws: `code` says what is wrong and `elementId` with which element.

```ts
class SketchError extends Error {
  readonly code: ProblemCode;
  readonly elementId?: string;
  constructor(code: ProblemCode, message: string, elementId?: string);
}
```

## Constants

### FILLS

Pale fills that go with `STROKES`.

```ts
const FILLS = { none: "transparent", pink: "#ffc9c9", mint: "#b2f2bb", sky: "#a5d8ff", cream: "#ffec99", lilac: "#d0bfff", aqua: "#99e9f2", peach: "#ffd8a8" } as const;
```

### LIMITS

What keeps a drawing quick on a phone: room for 10,000 ordinary elements. `bytes` counts the elements alone, about as they are stored without indentation, `pictureBytes` the pictures as stored.

```ts
const LIMITS = { elements: 10000, bytes: 8000000, pictureBytes: 10000000, strokePoints: 2000 } as const;
```

### STROKES

The format's own first colors, so a drawing looks at home in any app that opens it; a dark page maps them when it draws.

```ts
const STROKES = { ink: "#1e1e1e", red: "#e03131", green: "#2f9e44", blue: "#1971c2", yellow: "#f08c00", violet: "#6741d9", teal: "#0c8599", rust: "#e8590c" } as const;
```

## nav

Drives the `HuapingView` or `HuapingEditor` it is given to, for a page's own buttons. A call acts on the board the handler leaves on the page, and waits while that board loads: `drawingKey.set('b'); nav.show('pay')`.

| Call | What it does |
| --- | --- |
| `nav.state: HuapingNavState` | Read in render, the page follows it. In a handler it is what was so before the handler's own calls. |
| `nav.show(target: string \| Iterable<string> \| Box): void` | Brings elements, or a box of the drawing, into the middle of the view, as large as fits at up to 100%; ids that are not there are passed over. |
| `nav.setZoom(zoom: number): void` | Zooms about the middle of the view, from 0.1 to 10; 1 is 100%. After `show` in one handler, about what that shows. |
| `nav.fit(): void` | Shows the whole drawing, and follows it as it grows until the person moves it. |
| `nav.toImage(options?: HuapingImageOptions): Promise<string>` | The drawing as it is now: the temporary path of a PNG file, from a handler. Several are made one after another. Rejects on a drawing too full for one picture, which `drawingToSvg` takes. |
| `nav.setTool(tool: Exclude<HuapingEditorTool, 'image'>): void` | Takes a tool in hand, one of the board’s `tools`. On a board that only shows, only `laser`, and `select` or `hand` to put it away. Editor only, as are the ones below. |
| `nav.pickImage(): void` | Lets the person pick a picture and puts it in the middle, as the tool bar's picture button does. Nothing happens without `pickImage` on the source. |
| `nav.select(ids: string \| Iterable<string>): void` | Selects just these elements, or clears the selection for an empty list, and does nothing on a read-only board. |
| `nav.setStyle(style: Partial<Style>): void` | Styles what is selected, and what is drawn next: `nav.setStyle({ strokeColor: '#1971c2' })`. |
| `nav.edit(recipe: (plan: Sketch) => unknown): void` | Changes the drawing with the calls of `sketch()`, as one step of the person's: `nav.edit(plan => plan.move('try', 0, 120))`. An id that is gone changes nothing. |
| `nav.openFind(): void` | Opens the search for words on the board, as Mod+F does. |
| `nav.undo(): void` | Takes back the person's last step, including an accepted suggestion, and leaves an agent's direct changes in place. |
| `nav.redo(): void` | Does the step again that was taken back last. |

What `nav.state` has:

| Field | What it is |
| --- | --- |
| `nav.state.readOnly: boolean` | Whether the drawing can only be read, whoever said so: the page, or its source. The calls that change it then tell the person and do nothing. |
| `nav.state.tool: Exclude<HuapingEditorTool, 'image'>` | The tool in hand; on a board that only shows `hand`, or `laser`. |
| `nav.state.selectedIds: readonly string[]` | In the order they were picked. |
| `nav.state.zoom: number` | 1 is 100%. It follows a pinch when the fingers lift. |
| `nav.state.style: Style` | What the next thing is drawn with. |
| `nav.state.selected: readonly DrawingElement[]` | The selected elements as they are now, for a panel of the page's own: `nav.state.selected[0]?.strokeColor`. |
| `nav.state.canUndo: boolean` | Whether there is a step for `undo`, and one for `redo`. |
| `nav.state.canRedo: boolean` | See `canUndo`. |

What `nav.toImage` takes:

| Option | What it is |
| --- | --- |
| `options.scale: number` | Pixels to a unit of the drawing, 0.1 to 4; less when the picture would be over 8,192 pixels a side. Default: 2. |
| `options.ids: string \| Iterable<string>` | Only these elements. |
| `options.hasBackground: boolean` | Whether the drawing's background is painted. Default: true. |
| `options.dark: boolean` | Maps the colors as a dark page does. Default: false. |

## Types

### AlignTo

```ts
/** The edge or the middle `align` lines up. */
type AlignTo = 'left' | 'center' | 'right' | 'top' | 'middle' | 'bottom';
```

### Applied

```ts
/** What `applyOps` gives. */
interface Applied {
  /** The one given when the ops change nothing. */
  readonly drawing: Drawing;
  /** What takes the ops back, to be applied in order. */
  readonly inverse: readonly DrawingOp[];
  readonly problems: readonly Problem[];
  /** The elements the ops touched. */
  readonly touched: ReadonlySet<string>;
}
```

### ApplyOptions

```ts
/** How `applyOps` applies. */
interface ApplyOptions {
  /** When the change was made, kept on each element it touches. */
  readonly at?: number;
  /** Skips what no longer applies instead of refusing the batch, as when one is taken back, and leaves what others wrote meanwhile. @default false */
  readonly lenient?: boolean;
}
```

### ArrowElement

```ts
/** An arrow, whose ends may be attached to elements. */
interface ArrowElement extends ElementBase {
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
```

### ArrowSide

```ts
/** The side of an element an arrow is attached to, as it stands on the drawing. */
type ArrowSide = 'top' | 'right' | 'bottom' | 'left';
```

### Arrowhead

```ts
/** What an arrow ends in; the `cardinality_` ones are for diagrams of data. */
type Arrowhead =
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
```

### Binding

```ts
/** Where an arrow's end is attached: a point of the element's box as a share of its size. */
interface Binding {
  readonly elementId: string;
  readonly fixedPoint: Point;
  /** `orbit` stops the arrow short of the outline; `inside` runs it to the point itself. */
  readonly mode: 'orbit' | 'inside' | 'skip';
}
```

### BoundElement

```ts
/** An arrow or a label that belongs to an element, kept on the element. */
interface BoundElement {
  readonly id: string;
  readonly type: 'arrow' | 'text';
}
```

### Box

```ts
/** A place and a size, in the drawing's own units. */
interface Box {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
}
```

### DiamondElement

```ts
/** A diamond. */
interface DiamondElement extends ElementBase {
  readonly type: 'diamond';
}
```

### Drawing

```ts
/** A drawing in the open scene format. What it holds beyond these fields is kept and written back. */
interface Drawing {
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
```

### DrawingElement

```ts
/** Anything on a drawing; `type` tells which. */
type DrawingElement = ShapeElement | TextElement | LinearElement | FreedrawElement | ImageElement | FrameElement | EmbedElement;
```

### DrawingFile

```ts
/** The bytes of a picture, which any number of image elements show. */
interface DrawingFile {
  readonly id: string;
  readonly mimeType: string;
  /** The whole picture as a `data:` address. */
  readonly dataURL: string;
  readonly created: number;
  readonly lastRetrieved?: number;
}
```

### DrawingOp

```ts
/** The smallest changes a drawing takes. The edits a person or an agent makes are built from these. */
type DrawingOp =
  | {
      readonly op: 'add';
      readonly elements: readonly DrawingElement[];
      /** The id they go above; null puts them at the bottom, and leaving it out on top. */
      readonly after?: string | null;
      /** Written by the editor. Leave it out of your own ops. */
      readonly under?: string | null;
    }
  | {
      readonly op: 'update';
      readonly id: string;
      /** A rectangle, a diamond and an ellipse turn into one another with `type`. */
      readonly set: ElementPatch & { readonly type?: PlainShape; /** Of a text: its words, as `originalText` is. The drawing breaks them into lines itself. */ readonly text?: string };
      /** The element's `version` the edit was made against; a newer one refuses it as stale. */
      readonly version?: number;
      /** Written by the editor. Leave it out of your own ops. */
      readonly expect?: ElementPatch & { readonly type?: PlainShape };
      /** Written by the editor. Leave it out of your own ops. */
      readonly wordsBefore?: string;
      /** Written by the editor. Leave it out of your own ops. */
      readonly asRead?: readonly string[];
    }
  | {
      readonly op: 'delete';
      readonly ids: readonly string[];
      /** Written by the editor. Leave it out of your own ops. */
      readonly wordsBefore?: Readonly<Record<string, string>>;
    }
  | { readonly op: 'reorder'; readonly ids: readonly string[]; readonly after: string | null; /** Written by the editor. Leave it out of your own ops. */ readonly under?: string | null }
  | { readonly op: 'add-files'; readonly files: Readonly<Record<string, DrawingFile>> }
  | {
      readonly op: 'background';
      readonly color: string;
      /** Written by the editor. Leave it out of your own ops. @default false */
      readonly asRead?: boolean;
    };
```

### DrawingState

```ts
/** What a drawing says about itself rather than its elements. */
interface DrawingState {
  readonly viewBackgroundColor: string;
  readonly gridSize?: number;
  readonly gridStep?: number;
  /** @default false */
  readonly gridModeEnabled?: boolean;
}
```

### ElementBase

```ts
/** What every element has. Fields this version does not know are kept as they came. */
interface ElementBase {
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
```

### ElementIds

```ts
/** One element id or several, as an array or a set. */
type ElementIds = string | Iterable<string>;
```

### ElementLook

```ts
/** How `style` changes elements and their labels. */
interface ElementLook extends Partial<Omit<Style, 'textColor'>> {
  /** Null makes a label follow the outline again. Standalone text needs a color. */
  readonly textColor?: string | null;
  /** Null takes the link away. */
  readonly link?: string | null;
  /** Where the words of a shape stand in it. */
  readonly verticalAlign?: 'top' | 'middle' | 'bottom';
}
```

### ElementPatch

A patch takes the fields of the [element](#drawingelement) except `id`, `type`, `version`, `versionNonce`, `index`, `isDeleted`, `seed`, `updated`, `boundElements`. Leave a field out to keep it. Give null to clear an optional field. An `update` op also accepts `type` for a [plain shape](#plainshape).

### ElementType

```ts
/** The `type` of an element. */
type ElementType = DrawingElement['type'];
```

### EllipseElement

```ts
/** An ellipse, or a slice of one. */
interface EllipseElement extends ElementBase {
  readonly type: 'ellipse';
  /** A slice of it instead of the whole, in radians clockwise from the right. */
  readonly arc?: { readonly start: number; readonly sweep: number } | null;
}
```

### EmbedElement

```ts
/** A web page in the drawing; shown as a box with its address. */
interface EmbedElement extends ElementBase {
  readonly type: 'embeddable' | 'iframe';
}
```

### FillStyle

```ts
/** How a fill is drawn: evenly, or in pen lines. */
type FillStyle = 'hachure' | 'cross-hatch' | 'zigzag' | 'solid';
```

### FixedSegment

```ts
/** A stretch of a right-angled arrow that stays where it was put. */
interface FixedSegment {
  /** The number of the point it ends at. */
  readonly index: number;
  readonly start: Point;
  readonly end: Point;
}
```

### FontRole

```ts
/** The kinds of lettering. Which font draws each is up to the board's `fonts`. */
type FontRole = 'hand' | 'sans' | 'code';
```

### FrameElement

```ts
/** A frame, which holds the elements that name it as their `frameId`. */
interface FrameElement extends ElementBase {
  readonly type: 'frame' | 'magicframe';
  readonly name: string | null;
}
```

### FreedrawElement

```ts
/** A pen stroke. */
interface FreedrawElement extends ElementBase {
  readonly type: 'freedraw';
  readonly points: readonly Point[];
  readonly pressures: readonly number[];
  readonly simulatePressure: boolean;
  readonly strokeOptions?: { readonly variability: 'variable' | 'constant'; readonly streamline: number };
}
```

### HuapingFonts

```ts
/** CSS font families for the three kinds of lettering, each ending in a generic one. */
type HuapingFonts = Partial<Readonly<Record<FontRole, string>>>;
```

### ImageCrop

```ts
/** The part of a picture that shows, in its own pixels. */
interface ImageCrop {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
  readonly naturalWidth: number;
  readonly naturalHeight: number;
}
```

### ImageElement

```ts
/** A picture; its bytes are the drawing's file `fileId`. */
interface ImageElement extends ElementBase {
  readonly type: 'image';
  readonly fileId: string | null;
  readonly status: 'pending' | 'saved' | 'error';
  /** -1 mirrors that axis. */
  readonly scale: Point;
  readonly crop: ImageCrop | null;
}
```

### LineElement

```ts
/** A line through points. */
interface LineElement extends ElementBase {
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
```

### LinearElement

```ts
/** What runs through points. */
type LinearElement = LineElement | ArrowElement;
```

### NoteDate

```ts
/** Words for the epoch ms a note was made at; `short` on a note too narrow for the whole date. */
type NoteDate = (created: number, options: { readonly short: boolean }) => string;
```

### OrderMove

```ts
/** Where `order` moves elements in the drawing order. */
type OrderMove = 'front' | 'forward' | 'backward' | 'back';
```

### Parsed

```ts
/** What reading a file gave. */
interface Parsed {
  /** Null when the text or value is not a drawing at all. */
  readonly drawing: Drawing | null;
  readonly problems: readonly Problem[];
}
```

### PickedImage

```ts
/** A picture on its way into a drawing, with its size in pixels. */
interface PickedImage {
  /** The same for the same picture, as a hash of it, so a second use adds no second copy. */
  readonly id: string;
  readonly mimeType: string;
  /** A `data:` address with the whole picture. */
  readonly dataUrl: string;
  readonly width: number;
  readonly height: number;
}
```

### PlainShape

```ts
/** The kinds that one shape can be turned into another of. */
type PlainShape = 'rectangle' | 'diamond' | 'ellipse';
```

### Point

```ts
/** `x` and `y`. */
type Point = readonly [number, number];
```

### Problem

```ts
/** Why something could not be read, changed or saved. */
interface Problem {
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
```

### ProblemCode

```ts
/** What kind of problem it is, for code to act on. */
type ProblemCode =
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
```

### RectangleElement

```ts
/** A rectangle. */
interface RectangleElement extends ElementBase {
  readonly type: 'rectangle';
}
```

### Roundness

```ts
/** How corners are rounded: 1 and 2 by a quarter of the side, 3 by `value` (32) and less on small shapes. */
interface Roundness {
  readonly type: 1 | 2 | 3;
  readonly value?: number;
}
```

### ShapeElement

```ts
/** What holds a label and can be drawn as a box. */
type ShapeElement = RectangleElement | DiamondElement | EllipseElement | StickyNoteElement;
```

### Side

```ts
/** On which side of an element another one goes, or inside it. */
type Side = ArrowSide | 'inside';
```

### Sketch

```ts
/**
 * A drawing written out in code: shapes by name, then arrows between the names, and changes to what is there.
 * A mistake, such as an id nobody has, throws a `SketchError` that names it.
 */
interface Sketch {
  /** A shape with words in it. */
  shape<Type extends SketchShape>(id: string, type: Type, box: SketchBox | SketchPlace, options?: SketchOptions<Type> & SketchLabel): Sketch;
  /** Words on their own, at a point or by another element. Give `width` to wrap the words. */
  text(id: string, text: string, at: Point | (SketchPlace & { readonly height?: undefined }), options?: SketchOptions<'text'>): Sketch;
  /** A frame with a name, at a box or around elements that are already there, which it then holds. */
  frame(id: string, name: string, box: SketchBox | SketchPlace | { readonly around: ElementIds }, options?: SketchOptions<'frame'>): Sketch;
  /** An arrow, attached where an end names an element that is already there: `arrow('no', { id: 'ok', side: 'bottom' }, 'login')`. Its words are 16 high unless `fontSize` says otherwise. */
  arrow(id: string, from: SketchEnd, to: SketchEnd, options?: SketchOptions<'arrow'> & SketchLabel): Sketch;
  /** A line through the points, attached to nothing and without heads. One that ends where it began can be filled. */
  line(id: string, points: readonly Point[], options?: SketchOptions<'line'>): Sketch;
  /** A pen stroke through the points, smooth between them. One that ends where it began can be filled. */
  pen(id: string, points: readonly Point[], options?: SketchOptions<'pen'>): Sketch;
  /** A picture, with its bytes, as `readImage` gives it. Without a size of its own it is at most 320 on its longer side. */
  image(id: string, picture: PickedImage, box: SketchBox | SketchPlace, options?: SketchOptions<'image'>): Sketch;
  /** Moves elements, with their labels and what stands in their frames; attached arrows follow, and one moved without any of its shapes comes off them. */
  move(ids: ElementIds, dx: number, dy: number): Sketch;
  /** Lines up edges or centers. `center` gives items the same middle from left to right, `middle` from top to bottom. A group moves as one item. One item alone stays put. */
  align(ids: ElementIds, to: AlignTo): Sketch;
  /** Leaves equal gaps along the axis, keeping the outer two items in place. */
  distribute(ids: ElementIds, axis: 'x' | 'y'): Sketch;
  /** Mirrors the selection left to right for `x` or top to bottom for `y`, keeping words readable. */
  flip(ids: ElementIds, axis: 'x' | 'y'): Sketch;
  /** Moves elements up or down in the drawing order. */
  order(ids: ElementIds, to: OrderMove): Sketch;
  /** Makes elements one group that moves together. */
  group(ids: ElementIds): Sketch;
  /** Takes the outermost group apart. */
  ungroup(ids: ElementIds): Sketch;
  /** Agents cannot change a locked element and `remove` refuses it. A press can select it to unlock it. The app can still move and style it. */
  lock(ids: ElementIds): Sketch;
  /** Lets agents and the person edit the elements again. */
  unlock(ids: ElementIds): Sketch;
  /** Changes the box around the elements, keeping the coordinates and sizes left out. */
  resize(ids: ElementIds, to: Partial<Box>): Sketch;
  /** Turns elements clockwise in radians around `about` or the center of their box. */
  turn(ids: ElementIds, radians: number, about?: Point): Sketch;
  /** Copies live elements and their pictures. Give `at` for a new top left corner and `prefix` for predictable ids in place of fresh ones. */
  insert(from: Drawing, options?: { readonly at?: Point; readonly prefix?: string }): Sketch;
  /** Replaces the element's own JSON data or clears it with null. */
  setCustomData(id: string, data: Readonly<Record<string, unknown>> | null): Sketch;
  /** Sets the paper color of the drawing. */
  background(color: string): Sketch;
  /** The words of an element: a text's own, a frame's name, or a label. Empty takes a label away. */
  setText(id: string, words: string): Sketch;
  /** Changes how elements look, including their labels, which follow the outline unless given a `textColor`. */
  style(ids: ElementIds, look: ElementLook): Sketch;
  /** Takes elements off, with their labels. A locked one is refused. */
  remove(ids: ElementIds): Sketch;
  /** The drawing as it is now. */
  drawing(): Drawing;
  /** What changed since the drawing it started from, for `source.apply` or `applyOps`. */
  ops(): DrawingOp[];
}
```

### SketchBox

```ts
/** `x`, `y`, `width`, `height`. */
type SketchBox = readonly [number, number, number, number];
```

### SketchEnd

```ts
/** Where an arrow ends: on an element, by the nearest side or by a given one, or free at a point. */
type SketchEnd = string | Point | { readonly id: string; readonly side: ArrowSide };
```

### SketchExtras

```ts
/** What anything drawn can carry beside its look. */
interface SketchExtras {
  /** An address, opened by the board's `onLinkClick`. */
  readonly link?: string;
  /** The app's own JSON values. They go into the file, including copies you share. */
  readonly customData?: Readonly<Record<string, unknown>>;
}
```

### SketchKind

```ts
/** What a sketch can draw, with `pen` for a freehand stroke. */
type SketchKind = SketchShape | 'frame' | 'text' | 'arrow' | 'line' | 'pen' | 'image';
```

### SketchLabel

```ts
/** The words on a shape or an arrow. */
interface SketchLabel {
  /** Words on it. */
  readonly text?: string;
}
```

### SketchOptions

`SketchOptions<Kind>` combines [`SketchExtras`](#sketchextras) with the [options for that kind](sketch.md#options). Each field is optional.

### SketchPlace

```ts
/** Beside or inside an existing element. Where nothing fits inside, it goes in the middle. */
interface SketchPlace {
  /** `gap` is the room between the two, or to the edge inside. By default an arrow with a word or two on it fits: 140 beside, 80 above and below. */
  readonly place: { readonly side: Side; readonly of: string; readonly gap?: number };
  readonly width?: number;
  readonly height?: number;
}
```

### SketchShape

```ts
/** What `sketch().shape` draws. */
type SketchShape = 'rectangle' | 'diamond' | 'ellipse' | 'stickynote';
```

### StickyNoteElement

```ts
/** A sticky note, which its text makes taller. */
interface StickyNoteElement extends ElementBase {
  readonly type: 'stickynote';
  /** The height it returns to when its text gets shorter. */
  readonly baseHeight?: number;
  readonly created?: number | null;
}
```

### StrokeStyle

```ts
/** How a line is drawn. */
type StrokeStyle = 'solid' | 'dashed' | 'dotted';
```

### Style

```ts
/** What a new element is drawn with. */
interface Style {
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
```

### SvgOptions

```ts
/** What `drawingToSvg` writes. */
interface SvgOptions {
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
```

### TextAlign

```ts
/** How the lines of a text line up. */
type TextAlign = 'left' | 'center' | 'right';
```

### TextElement

```ts
/** A text of its own, or the label of a shape or an arrow. */
interface TextElement extends ElementBase {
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
```

### UnreadElement

```ts
/** An element as the file had it. */
interface UnreadElement {
  readonly element: unknown;
  /** The element it was on top of; null at the bottom. */
  readonly over: string | null;
}
```

### UnreadField

```ts
/** A field as the file had it. */
interface UnreadField {
  /** The element's; null for one of the drawing's `appState`. */
  readonly id: string | null;
  readonly field: string;
  readonly was: unknown;
  /** What was read in its place. As long as the element has this, nobody changed it. */
  readonly is: Readonly<Record<string, unknown>>;
  /** How many changes to the field have not been taken back. While there is one, the field is what it was changed to. */
  readonly edits?: number;
}
```

### VerticalAlign

```ts
/** Where a label stands in its shape. */
type VerticalAlign = 'top' | 'middle' | 'bottom';
```
