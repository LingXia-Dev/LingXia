/**
 * Core Jinshu Document Schema types (@liulidesign/jinshu/schema).
 * Zero UI dependencies; shared across Logic, View, CLI, and Node tests.
 */

/** How a document is stored: Jinshu JSON, or a Markdown file holding the subset Markdown can say. */
export type JinshuFormat = 'json' | 'markdown';

/** Current document format version; a document with a higher `version` is an error. */
export const JINSHU_DOC_VERSION = 1;

/** A document: a list of blocks, all of it plain JSON. It is never changed in place; `applyOps` gives a new one that shares every block it did not touch. */
export interface JinshuDocument {
  /** The lowest version of the format that can read all of the document. A newer one than {@link JINSHU_DOC_VERSION} can be read and saved elsewhere, not edited. */
  readonly version: number;
  readonly id?: string;
  /** Without one, a leading level-1 heading names the document. */
  readonly title?: string;
  /** BCP 47 language tag; omit to follow the app language. */
  readonly lang?: string;
  /** The `id` of the template it was made from, whose slots bind agents. */
  readonly template?: string;
  /** App-defined metadata passed through without interpretation. */
  readonly meta?: Readonly<Record<string, unknown>>;
  /** At least one: an empty document holds an empty paragraph. */
  readonly blocks: readonly JinshuBlock[];
}

/** The color a highlight takes from the theme. */
export type HighlightTone = 'accent' | 'warning' | 'success' | 'danger';
/** Lowered or raised text. */
export type ScriptKind = 'sub' | 'super';

/** How a piece of text looks, and where it leads. */
export interface InlineMarks {
  readonly bold?: true;
  readonly italic?: true;
  readonly underline?: true;
  readonly strike?: true;
  readonly code?: true;
  readonly script?: ScriptKind;
  readonly highlight?: HighlightTone;
  /** External URL or in-page `#block-id`. */
  readonly link?: string;
}

/** A piece of text that looks the same throughout. */
export interface InlineRun extends InlineMarks {
  readonly text: string;
}

/** A mark as an op names it, such as `bold` or `link`. */
export type InlineMarkKey = keyof InlineMarks;

/** Soft line break (Shift+Enter). `\n` is forbidden inside `InlineRun.text`. */
export interface HardBreak {
  readonly break: true;
}

/** A custom inline, registered with `defineInline`. */
export interface InlineAtom {
  /** Unique across the document (blocks, items, rows and atoms share one id space). */
  readonly id: string;
  readonly inline: `x-${string}-${string}`;
  readonly version: number;
  readonly attributes: Readonly<Record<string, unknown>>;
  /** Shown where nothing draws it. */
  readonly fallback: string;
}

/** Built-in inline LaTeX math atom. */
export interface InlineMath {
  readonly math: string;
}

/** A piece of a line: text with its marks, a line break, math or a custom inline. */
export type Inline = InlineRun | HardBreak | InlineAtom | InlineMath;

/** Inline kinds, discriminated by which one of `text` / `break` / `math` / `inline` is present. */
export type InlineKind = 'text' | 'break' | 'math' | 'atom';

/** What every block has. */
export interface BlockBase {
  /** Once in a document, 1 to 32 of `a-z`, `0-9`, `_` and `-`. */
  readonly id: string;
}

/** An item of a list: its line, and under it any blocks, a nested list too. */
export interface ListItem {
  readonly id: string;
  /** @default false */
  readonly checked?: boolean;
  readonly runs: readonly Inline[];
  readonly blocks?: readonly JinshuBlock[];
}

/** One table cell: an object, so a cell can gain fields (a span, say) without the format changing shape. */
export interface TableCell {
  readonly runs: readonly Inline[];
}

/** A row of a table; every row has the same number of cells. */
export interface TableRow {
  readonly id: string;
  readonly cells: readonly TableCell[];
}

/** One of the columns of a `columns` block. */
export interface ColumnItem {
  readonly id: string;
  readonly blocks: readonly JinshuBlock[];
}

/** A chapter of a video or an audio, in order of `atMs`; the reader jumps to one. */
export interface MediaChapter {
  readonly atMs: number;
  readonly title: string;
}

/** A subtitle track of a video. A reader shows it only when it has its `vtt`. */
export interface VideoSubtitle {
  readonly lang: string;
  readonly label: string;
  /** The track's file, for export. A page cannot load it, so the reader shows `vtt`. */
  readonly src?: string;
  /** The track itself, as WebVTT text. */
  readonly vtt?: string;
}

/** How far a person may jump in a video or an audio: anywhere, over what was played already, or not at all. */
export type MediaSeek = 'any' | 'played-only' | 'none';

/** What a callout is for: its color and its icon. */
export type CalloutTone = 'info' | 'tip' | 'warning' | 'danger';
/** A list with bullets, numbers or check boxes. */
export type ListStyle = 'bullet' | 'ordered' | 'task';
/** How the cells of a column stand. */
export type TableAlign = 'start' | 'center' | 'end';
/** How wide an image shows: `full` is the width of the text. */
export type ImageSize = 'sm' | 'md' | 'full';
/** A file as a card to open, or in the page; one that cannot be shown there is a card either way. */
export type FileDisplay = 'attachment' | 'inline';
/** The level of a heading, 1 the highest. */
export type HeadingLevel = 1 | 2 | 3 | 4;

/** A paragraph; an empty one is a blank line. */
export interface ParagraphBlock extends BlockBase {
  readonly type: 'paragraph';
  readonly runs: readonly Inline[];
}

/** A heading; it is in the outline. */
export interface HeadingBlock extends BlockBase {
  readonly type: 'heading';
  readonly level: HeadingLevel;
  readonly runs: readonly Inline[];
}

/** A quotation of any blocks. */
export interface QuoteBlock extends BlockBase {
  readonly type: 'quote';
  readonly blocks: readonly JinshuBlock[];
}

/** A box that stands out from the text. Without a `title` it has the name of its tone. */
export interface CalloutBlock extends BlockBase {
  readonly type: 'callout';
  readonly tone: CalloutTone;
  readonly title?: readonly Inline[];
  readonly blocks: readonly JinshuBlock[];
}

/** A fold: `summary` always shows, its blocks once opened. Opening it is not an edit. */
export interface DetailsBlock extends BlockBase {
  readonly type: 'details';
  readonly summary: readonly Inline[];
  /** @default false */
  readonly defaultOpen?: boolean;
  readonly blocks: readonly JinshuBlock[];
}

/** A list. Only a `task` list has `checked` items. */
export interface ListBlock extends BlockBase {
  readonly type: 'list';
  readonly style: ListStyle;
  /** The first number of an `ordered` list. @default 1 */
  readonly start?: number;
  readonly items: readonly ListItem[];
}

/** Code, with no marks in it. */
export interface CodeBlock extends BlockBase {
  readonly type: 'code';
  readonly language: string;
  readonly code: string;
  readonly filename?: string;
  /** Counted from 1. */
  readonly highlightLines?: readonly number[];
}

/** A formula on a line of its own, in LaTeX. */
export interface MathBlock extends BlockBase {
  readonly type: 'math';
  readonly latex: string;
}

/** A table, its columns as many as its first row has cells. */
export interface TableBlock extends BlockBase {
  readonly type: 'table';
  /** One per column. @default all `start` */
  readonly align?: readonly TableAlign[];
  /** One per column, as shares of the width. @default by their text */
  readonly widths?: readonly number[];
  /** `rows[0]` is the header row; omitted when there is none. */
  readonly headerRow?: true;
  readonly rows: readonly TableRow[];
}

/** Blocks side by side; one under the other on a phone. */
export interface ColumnsBlock extends BlockBase {
  readonly type: 'columns';
  /** One per column, as shares of the width. @default equal */
  readonly widths?: readonly number[];
  readonly columns: readonly ColumnItem[];
}

/** A line across. */
export interface DividerBlock extends BlockBase {
  readonly type: 'divider';
}

/** A picture. With `width` and `height`, its place is kept before it loads. */
export interface ImageBlock extends BlockBase {
  readonly type: 'image';
  readonly src: string;
  /** What it shows, for a person who cannot see it, for search and for an agent. */
  readonly alt?: string;
  readonly width?: number;
  readonly height?: number;
  readonly caption?: readonly Inline[];
  /** @default 'full' */
  readonly size?: ImageSize;
}

/**
 * How far one video lets the reader jump, whatever the page allows.
 * - `played-only`: back, and up to where it was played.
 * - `none`: nowhere.
 */
export type VideoSeek = 'played-only' | 'none';

/** A video, played in the page. */
export interface VideoBlock extends BlockBase {
  readonly type: 'video';
  readonly src: string;
  readonly poster?: string;
  readonly durationMs?: number;
  readonly caption?: readonly Inline[];
  readonly chapters?: readonly MediaChapter[];
  readonly subtitles?: readonly VideoSubtitle[];
  /** Tightens the reader's `mediaPolicy.seek` for this video; it never loosens it, so `any` is never written. */
  readonly seek?: VideoSeek;
  /** Tightens the reader's `mediaPolicy.maxRate` for this video. */
  readonly maxRate?: number;
}

/** An audio, played in the page, with a transcript to unfold. */
export interface AudioBlock extends BlockBase {
  readonly type: 'audio';
  readonly src: string;
  readonly title?: string;
  readonly cover?: string;
  readonly durationMs?: number;
  readonly chapters?: readonly MediaChapter[];
  readonly transcript?: readonly JinshuBlock[];
}

/** A file to open or download. */
export interface FileBlock extends BlockBase {
  readonly type: 'file';
  /** @default the source's `filePolicy.default` */
  readonly display?: FileDisplay;
  readonly src: string;
  readonly name: string;
  readonly mimeType?: string;
  readonly sizeBytes?: number;
  readonly pageCount?: number;
  readonly description?: string;
}

/** A custom block, registered with `defineBlock`. */
export interface CustomBlock<TAttrs = Readonly<Record<string, unknown>>> extends BlockBase {
  /** `x-<scope>-<name>`. */
  readonly type: `x-${string}-${string}`;
  /** The version of its type that wrote its attributes. One newer than the app registers is shown by its `fallback` and stays as it is. */
  readonly version: number;
  readonly attributes: TAttrs;
  /** Shown where nothing draws it, and what it is in Markdown and to a search. */
  readonly fallback: string;
  readonly runs?: readonly Inline[];
  readonly blocks?: readonly JinshuBlock[];
}

/** Any block; `type` tells which. */
export type JinshuBlock =
  | ParagraphBlock
  | HeadingBlock
  | QuoteBlock
  | CalloutBlock
  | DetailsBlock
  | ListBlock
  | CodeBlock
  | MathBlock
  | TableBlock
  | ColumnsBlock
  | DividerBlock
  | ImageBlock
  | VideoBlock
  | AudioBlock
  | FileBlock
  | CustomBlock;

export type BuiltinBlockType = Exclude<JinshuBlock['type'], `x-${string}-${string}`>;

/** What a value of a custom block's attribute may be; `integer` takes no fraction. */
export type JsonSchemaType = 'object' | 'string' | 'number' | 'integer' | 'boolean' | 'array' | 'null';

/** Minimal JSON Schema subset used by `defineBlock` / `defineInline` for validation and AI tool export. */
export interface JsonSchema<T = unknown> {
  readonly type?: JsonSchemaType;
  readonly description?: string;
  readonly properties?: Readonly<Record<string, JsonSchema<unknown>>>;
  readonly required?: readonly string[];
  readonly items?: JsonSchema<unknown>;
  readonly enum?: readonly unknown[];
  readonly minimum?: number;
  readonly maximum?: number;
  readonly minLength?: number;
  readonly maxLength?: number;
  readonly additionalProperties?: boolean | JsonSchema<unknown>;
  readonly _type?: T;
}

/** Whether a custom block holds a line of text or blocks besides its attributes; `blocks` tells a model which, and is not checked. */
export type BlockSpecContent = 'none' | 'inline' | { readonly blocks: string };

/** What `defineBlock` takes: a custom block type. */
export interface BlockSpec<TAttrs = Record<string, unknown>> {
  /** `x-<app>-<name>`, in lowercase. It is in every stored document, so it does not change. */
  readonly type: `x-${string}-${string}`;
  /** Counted up when its attributes change in a way older code cannot read. That code then shows the block by its `fallback` and lets nobody change its attributes; it can be moved and deleted, and the rest of the document edited. */
  readonly version: number;
  /** Makes attributes that an older `version` wrote into today's. Needed once `version` is over 1. Pages and agents read every block that way; it is stored so once its attributes are edited. */
  readonly upgrade?: (attributes: Readonly<Record<string, unknown>>, version: number) => TAttrs;
  /** Checked on every edit; what it refuses is not written. */
  readonly attributesSchema: JsonSchema<TAttrs>;
  readonly content: BlockSpecContent;
  /** Tells a model what it is and when to use it. */
  readonly aiDescription: string;
  /** Attributes to show a model. */
  readonly aiExample?: Readonly<Record<string, unknown>>;
  /** What stands for it where nothing draws it, in Markdown and in search. Written again on every change of its attributes. */
  readonly fallbackText: (attributes: TAttrs) => string;
}

/** What `defineInline` takes: a custom inline, such as a person, a date or a reference. */
export interface InlineSpec<TAttrs = Record<string, unknown>> {
  /** `x-<app>-<name>`, in lowercase. It is in every stored document, so it does not change. */
  readonly inline: `x-${string}-${string}`;
  /** Counted up when its attributes change in a way older code cannot read. */
  readonly version: number;
  /** Makes attributes that an older `version` wrote into today's. Needed once `version` is over 1. */
  readonly upgrade?: (attributes: Readonly<Record<string, unknown>>, version: number) => TAttrs;
  readonly attributesSchema: JsonSchema<TAttrs>;
  readonly aiDescription: string;
  readonly aiExample?: Readonly<Record<string, unknown>>;
  readonly fallbackText: (attributes: TAttrs) => string;
}

/** Custom blocks and inlines, from `createRegistry`. */
export interface JinshuRegistry {
  readonly blocks: ReadonlyMap<string, BlockSpec<any>>;
  readonly inlines: ReadonlyMap<string, InlineSpec<any>>;
}

/** The attributes of the blocks a `defineBlock` made. */
export type BlockAttributesOf<TSpec> = TSpec extends BlockSpec<infer A> ? A : Record<string, unknown>;

/** What the renderer of a custom block gets; `BlockProps<typeof quiz>` types its attributes. */
export type BlockProps<TSpec extends BlockSpec<any> = BlockSpec<any>> = {
  readonly block: CustomBlock<BlockAttributesOf<TSpec>>;
  /** Tells of something the person did in it: a `block` event of the reader's `onObserve`. */
  readonly emit: (type: string, data: unknown) => void;
} & (
  | { /** `edit` in an editor that is not `readOnly`, else `view`. */ readonly mode: 'view'; readonly updateAttributes?: never }
  | { readonly mode: 'edit'; /** Writes these attributes, the others kept, as one step that undo takes back. */ readonly updateAttributes: (attributes: Partial<BlockAttributesOf<TSpec>>) => void }
);

/** A block without `K`, and with an `id` only if it is to have that one. */
export type BlockWithout<TBlock extends BlockBase, K extends keyof TBlock = never> = Omit<TBlock, 'id' | K> & { readonly id?: string };

/** A block as an op may give it: ids, and the `version` and `fallback` of a custom block, are filled in where they are missing. */
export type BlockInput =
  | BlockWithout<ParagraphBlock>
  | BlockWithout<HeadingBlock>
  | (BlockWithout<QuoteBlock, 'blocks'> & { readonly blocks: readonly BlockInput[] })
  | (BlockWithout<CalloutBlock, 'blocks'> & { readonly blocks: readonly BlockInput[] })
  | (BlockWithout<DetailsBlock, 'blocks'> & { readonly blocks: readonly BlockInput[] })
  | (BlockWithout<ListBlock, 'items'> & {
      readonly items: readonly {
        readonly id?: string;
        /** @default false */
        readonly checked?: boolean;
        readonly runs: readonly Inline[];
        readonly blocks?: readonly BlockInput[];
      }[];
    })
  | BlockWithout<CodeBlock>
  | BlockWithout<MathBlock>
  | (BlockWithout<TableBlock, 'rows'> & { readonly rows: readonly { readonly id?: string; readonly cells: readonly TableCell[] }[] })
  | (BlockWithout<ColumnsBlock, 'columns'> & { readonly columns: readonly { readonly id?: string; readonly blocks: readonly BlockInput[] }[] })
  | BlockWithout<DividerBlock>
  | BlockWithout<ImageBlock>
  | BlockWithout<VideoBlock>
  | (BlockWithout<AudioBlock, 'transcript'> & { readonly transcript?: readonly BlockInput[] })
  | BlockWithout<FileBlock>
  | (BlockWithout<CustomBlock, 'version' | 'fallback' | 'blocks'> & { readonly version?: number; readonly fallback?: string; readonly blocks?: readonly BlockInput[] });

/** A place among blocks, by the id of its neighbor or of what holds it; `doc` is the document itself. `start` and `end` name what holds blocks: a quote, a column, a list item. */
export type Position =
  | { readonly before: string; readonly after?: never; readonly start?: never; readonly end?: never }
  | { readonly after: string; readonly before?: never; readonly start?: never; readonly end?: never }
  | { readonly start: string | 'doc'; readonly before?: never; readonly after?: never; readonly end?: never }
  | { readonly end: string | 'doc'; readonly before?: never; readonly after?: never; readonly start?: never };

/** The text of a block an op works on. Defaults to the block's own: `runs`, or `code`. */
export type EditField =
  | 'runs'
  | 'code'
  | 'title'
  | 'summary'
  | 'caption'
  | { readonly cell: readonly [rowId: string, col: number] };

/** New blocks, as Jinshu Markup or as JSON. */
export type MarkupOrBlocks =
  | { readonly markup: string; readonly blocks?: never }
  | { readonly blocks: readonly BlockInput[]; readonly markup?: never };

/** What an op does to a row or a column. */
export type JinshuTableAction = 'insert' | 'delete' | 'move';

/** Beside which row. */
type RowPlace = { readonly before: string; readonly after?: never } | { readonly after: string; readonly before?: never };

/** An op on a row, by its id. */
type TableRowOp = { readonly op: 'table-row'; readonly id: string } & (
  /** `rowId` names the new row; without a place it comes last. */
  | ({ readonly action: 'insert'; readonly rowId?: string; readonly cells?: readonly TableCell[] } & (RowPlace | { readonly before?: never; readonly after?: never }))
  | { readonly action: 'delete'; readonly rowId: string }
  | ({ readonly action: 'move'; readonly rowId: string } & RowPlace)
);

/** An op on a column, counted from 0. */
type TableColumnOp = { readonly op: 'table-column'; readonly id: string; readonly index: number } & (
  | { readonly action: 'insert'; readonly header?: readonly Inline[]; readonly align?: TableAlign; readonly width?: number }
  | { readonly action: 'delete' }
  /** `toIndex` counts without the column that moves. */
  | { readonly action: 'move'; readonly toIndex: number }
);

/** An edit, naming what it works on by id: what an app or an agent writes. An op that fits nothing fails its whole batch. */
export type JinshuOp =
  | ({ readonly op: 'insert'; readonly at: Position } & MarkupOrBlocks)
  | ({ readonly op: 'replace'; readonly id: string } & MarkupOrBlocks)
  | {
      /** Replaces the words of `find`, which must stand in the text once unless `all`; its marks stay where they did. */
      readonly op: 'edit';
      readonly id: string;
      readonly field?: EditField;
      /** For code: only these lines, counted from 1. */
      readonly lineRange?: readonly [start: number, end: number];
      readonly find: string;
      /** Text is inline markup, so words from elsewhere go in as runs: `[run(words)]`. */
      readonly replace: string | readonly Inline[];
      /** @default false */
      readonly all?: boolean;
    }
  /** Sets the given fields. `null` clears an optional field. On a custom block, set keys of `attributes` directly. `fallbackText` writes `fallback`. */
  | { readonly op: 'update'; readonly id: string; readonly attributes: Readonly<Record<string, unknown>> }
  | TableRowOp
  | TableColumnOp
  | { readonly op: 'delete'; readonly id: string }
  | { readonly op: 'move'; readonly id: string; readonly to: Position }
  /** `null` clears the title, the language or a key of `meta`; the other keys stay. */
  | { readonly op: 'set-meta'; readonly title?: string | null; readonly lang?: string | null; readonly meta?: Readonly<Record<string, unknown>> }
  /** All of the document anew; an id kept in the markup keeps its block. */
  | ({ readonly op: 'rewrite' } & MarkupOrBlocks);

/** The text an op works on, a list item or a cell included. */
export interface TextTarget {
  readonly blockId: string;
  readonly field?: EditField;
}

/** A setting left out stays as it is in a block of that kind already, and is else the default. `childId` names the block or item that then holds the text of a quote, a callout or a list. */
type SetTypeOp = { readonly op: 'set-type'; readonly id: string; readonly childId?: string } & (
  | { readonly type: 'paragraph' }
  | { readonly type: 'quote' }
  /** @default 2 */
  | { readonly type: 'heading'; readonly level?: HeadingLevel }
  /** @default 'bullet' */
  | { readonly type: 'list'; readonly style?: ListStyle }
  /** @default 'info' */
  | { readonly type: 'callout'; readonly tone?: CalloutTone }
  /** @default 'text' */
  | { readonly type: 'code'; readonly language?: string }
);

/** An edit at a place in a text, counted in UTF-16 units with a break, an inline and math as one: what the editor writes. Its places hold only for the revision they were taken from. */
export type JinshuTextOp =
  | { readonly op: 'text'; readonly target: TextTarget; readonly from: number; readonly to: number; readonly insert: readonly Inline[] }
  | {
      readonly op: 'mark';
      readonly target: TextTarget;
      readonly from: number;
      readonly to: number;
      readonly add?: InlineMarks;
      readonly remove?: readonly InlineMarkKey[];
    }
  | { readonly op: 'split'; readonly id: string; readonly at: number; readonly newId: string }
  /** `into`, the previous sibling it folds into, is written in once applied, so a replay cannot fold elsewhere. */
  | { readonly op: 'merge'; readonly id: string; readonly into?: string }
  /** Makes another kind of block of it, its text kept; refused where that would lose something. */
  | SetTypeOp;

/** Any edit: what `applyOps` takes and the editor's `onOps` tells. */
export type AnyJinshuOp = JinshuOp | JinshuTextOp;

/** What went wrong, to decide by; `message` says it in words for a developer or an agent. */
export type ProblemCode =
  | 'NOT_FOUND'
  /** What it works on was changed since it was read, or was never read. */
  | 'CHANGED_SINCE'
  | 'NO_MATCH'
  | 'AMBIGUOUS_MATCH'
  | 'PARSE'
  | 'INVALID'
  | 'REJECTED'
  | 'LIMIT'
  /** A document, block, inline or op names a field its type does not have, or `update` names a structural field. */
  | 'UNKNOWN_FIELD'
  /** The document, or a custom block or inline, has a `version` newer than this code reads. */
  | 'VERSION'
  /** The person stopped this agent's edits; it reads the document again before editing. */
  | 'STOPPED'
  /** The document's file format cannot hold this, or it could not be read or written exactly. */
  | 'FORMAT';

/** A file-format rule a `FORMAT` problem is about, for words a person reads; `message` stays for agents. */
export type FormatRule =
  // Writing: what a Markdown file cannot say.
  | 'front-matter-line'
  | 'reads-otherwise'
  | 'unseen-lost'
  | 'cell-break'
  | 'cell-code-pipe'
  | 'inline-math'
  | 'inline-inexact'
  | 'code-language'
  | 'image-line'
  | 'list-start'
  | 'table-header'
  | 'lines-lost'
  | 'lines-rewritten'
  // Reading: what a Markdown file said that the document keeps differently.
  | 'inline-image'
  | 'link-as-text'
  | 'link-title'
  | 'link-unused'
  | 'block-in-list'
  | 'heading-in-quote'
  | 'heading-level'
  | 'code-info'
  | 'raw-html'
  | 'alert-type'
  | 'callout-title'
  | 'title-marks'
  | 'list-depth'
  | 'quote-depth'
  | 'table-cells'
  | 'unreadable';

/** What of a line a `FORMAT` problem is about. */
export type FormatSubjectMark = InlineMarkKey | 'math' | 'atom';

/** What a `LIMIT` problem is over: one block's text, the document's number of blocks or its size, or how deep blocks or lists nest. */
export type ProblemLimit = 'block-text' | 'blocks' | 'size' | 'nesting' | 'list-depth';

/** What a `FORMAT` problem is about: a block type, a mark, a field (of a block, or of the document), or a rule; for `LIMIT`, the limit. */
export type ProblemSubject =
  | { readonly block: string }
  | { readonly mark: FormatSubjectMark }
  | { readonly field: string; readonly block?: string }
  | { readonly rule: FormatRule; /** The file's lines it is about. */ readonly lines?: readonly string[] }
  | { readonly limit: ProblemLimit };

/** An `error` stops an edit or a save; a `warning` does not. */
export type ProblemSeverity = 'error' | 'warning';

/** What a check, an edit or a conversion found. */
export interface Problem {
  readonly code: ProblemCode;
  readonly severity: ProblemSeverity;
  /** Which op of the batch it is about. */
  readonly opIndex?: number;
  /** The block or item it is about. */
  readonly id?: string;
  /** In English, for an agent or a log. For a person, `formatProblemWords` has the words. */
  readonly message: string;
  /** For the person, in their language: what the app's own rule said, `beforeApply` or `validateBatch`. */
  readonly notice?: string;
  /** What stands there now, as markup: an agent that edits it again gives the result's `revision` as `base`. */
  readonly current?: string;
  /** For `FORMAT` and `LIMIT`: what it is about, so a page can word it for a person. */
  readonly subject?: ProblemSubject;
}

/** What a document may hold. */
export interface CheckOptions {
  /** Custom blocks and inlines, to check their attributes. Without it, those of an unknown type pass as they are. */
  readonly registry?: JinshuRegistry;
  /** The schemes an image, a video, an audio or a file may be loaded from, such as `['https', 'app']`; a relative `src` always may. @default any but `javascript:`, `data:`, `file:` and `vbscript:` */
  readonly allowedSrcSchemes?: readonly string[];
  /** The lxapps a link may open, as `lx://<app>/…`. @default none */
  readonly allowedLxApps?: readonly string[];
  /** The document's file format; `markdown` refuses what a Markdown file cannot hold (problem `FORMAT`). @default 'json' */
  readonly format?: JinshuFormat;
}

/** What `applyOps` gives back. */
export type ApplyOpsResult =
  /** `ops` are those it was given with every id they minted written in: applied again, they give the same ids. */
  | { readonly status: 'applied'; readonly doc: JinshuDocument; readonly ops: readonly AnyJinshuOp[]; readonly problems: readonly Problem[] }
  /** The document says what it said before. */
  | { readonly status: 'unchanged'; readonly doc: JinshuDocument; readonly ops: readonly AnyJinshuOp[]; readonly problems: readonly Problem[] }
  /** None of the ops went in; the `error` among the problems says why. `doc` is the document it was given. */
  | { readonly status: 'refused'; readonly doc: JinshuDocument; readonly ops?: never; readonly problems: readonly Problem[] };

/** A person, an agent, or the app's own code. */
export type OriginKind = 'person' | 'agent' | 'app';

/** Who made a change. */
export interface Origin {
  readonly kind: OriginKind;
  readonly id: string;
  /** The name the person knows; a `person` without one is the one reading. */
  readonly label?: string;
  /** The agent conversation that made the change, as the host names it. */
  readonly conversation?: string;
  /** The app the agent reached Jinshu through. */
  readonly via?: string;
}

/** Edits that go in or fail as one, and are undone as one step. */
export interface OpBatch {
  /** What the history and undo know it by; one no other batch has. */
  readonly batchId: string;
  readonly origin: Origin;
  /** The revision it was made from; ops of an older one follow what changed since, or fail with `CHANGED_SINCE`. */
  readonly base: number;
  readonly ops: readonly AnyJinshuOp[];
  /** `direct` writes; `suggest` waits for the person. @default 'direct' */
  readonly mode?: 'direct' | 'suggest';
  /** What it is for, in the words of whoever made it. */
  readonly note?: string;
}

/** `newer-words`: it would take away words written since it was made; `changed`: what it works on reads otherwise or is gone. */
export type OutdatedReason = 'changed' | 'newer-words';
/** A direct edit waits for review when the person is writing there or in a heading above it (`focus`) or when it changes too much of the document (`large`). */
export type SuggestionDowngrade = 'focus' | 'large';

/** One change groups [edits](format.md#edits) that must be accepted or rejected together. */
export interface SuggestedChange {
  /** Stays the same while the others are answered. */
  readonly id: string;
  /** Rewording is a `text` op, whose places follow other edits. */
  readonly ops: readonly AnyJinshuOp[];
}

/** An agent's proposed [edits](format.md#edits). Each entry in `changes` is a [SuggestedChange](#suggestedchange). An `outdated` suggestion can only be rejected until its original content returns. Its offsets refer to `madeFor`.
 * - `pending`: the person can accept or reject it.
 * - `outdated`: the person can still reject it or restore the original content.
 */
export type Suggestion = {
  /** The id to give when answering the suggestion. */
  readonly id: string;
  /** Who proposed the edits. */
  readonly origin: Origin;
  /** The revision it was made from. */
  readonly base: number;
  /** Each can be answered by itself, in any order. */
  readonly changes: readonly SuggestedChange[];
  /** The author's description of the proposed change. */
  readonly note?: string;
  /** Why a direct agent edit became this suggestion: the person was writing there or in a heading above it, or it was too large. */
  readonly downgraded?: SuggestionDowngrade;
  /** Set once the person answered some of its changes on their own: the suggestion, by id, this is what is left or a part of. */
  readonly partOf?: string;
} & (
  {
      /** The person can accept or reject it. */
      readonly status: 'pending';
    }
  | {
      /** The person can still reject it or restore the original content. */
      readonly status: 'outdated';
      /** Why the edits no longer fit. */
      readonly reason: OutdatedReason;
      /** The original content. The offsets in the proposed edits refer to this version. */
      readonly madeFor: JinshuDocument;
    }
);

/** What a step did with the words it is shown by; `about`: they are only where it worked. */
export type HistoryStepKind = 'wrote' | 'removed' | 'formatted' | 'about';
/** A few of the words a history step wrote, took out, formatted or worked on; `text` is one line, cut to about 60 characters. */
export interface HistoryStepWords {
  readonly kind: HistoryStepKind;
  readonly text: string;
}

/** A step of the history, as the history panel lists it. */
export interface HistoryEntry {
  readonly batchId: string;
  readonly revision: number;
  readonly origin: Origin;
  /** Who proposed it, for a suggestion a person accepted. */
  readonly acceptedFrom?: Origin;
  /** When, in milliseconds since 1970. */
  readonly at: number;
  readonly blockIds: readonly string[];
  readonly note?: string;
  /** Absent when the step has a `note`, wrote the whole document anew, or touched nothing with words. */
  readonly words?: HistoryStepWords;
  /** @default false */
  readonly undone?: boolean;
}

/** Whether files may be shown in the page. */
export type FilePolicyInline = 'allow' | 'never';

/** How files show, for all of a source. */
export interface FilePolicy {
  /** For a file that does not say. @default 'attachment' */
  readonly default?: FileDisplay;
  /** `never` shows every file as a card, whatever it says. @default 'allow' */
  readonly inline?: FilePolicyInline;
}

/** What a person may do with every video and audio of a reader; a block can only tighten it. */
export interface MediaPolicy {
  /** @default 'any' */
  readonly seek?: MediaSeek;
  /** The fastest speed offered. @default no limit */
  readonly maxRate?: number;
}

/** A fact about reading, from `onObserve`: `seq` counts up within a session, so one sent twice is told apart. Whether it adds up to having read something is for the app to say. */
export type Observation = { readonly seq: number; readonly sessionId: string } & (
  /** Time on screen: `seenRatio` is the most of the block that was, `idleMs` the longest time without scrolling, `contentHash` what it said. */
  | { readonly kind: 'dwell'; readonly blockId: string; readonly contentHash?: string; readonly dwellMs: number; readonly seenRatio: number; readonly idleMs: number }
  /** A stretch that was played, not jumped over. */
  | { readonly kind: 'played'; readonly blockId: string; readonly src: string; readonly range: readonly [startMs: number, endMs: number]; readonly durationMs: number; readonly rate: number; readonly ended?: true }
  /** Where the person is: the block at the top, and the points of it scrolled past. */
  | { readonly kind: 'position'; readonly blockId: string; readonly offset: number }
  /** What a custom block told with `emit`. */
  | { readonly kind: 'block'; readonly blockId: string; readonly type: string; readonly data: unknown }
);

/** What `reduceObservations` adds up, plain JSON to store; a reader given it as `progress` goes on where the person stopped. */
export interface JinshuProgress {
  readonly seenSeq?: Readonly<Record<string, number>>;
  readonly position?: { readonly blockId: string; readonly offset: number };
  readonly blocks: Readonly<Record<string, { readonly dwellMs: number; readonly seenRatio: number; readonly contentHash?: string }>>;
  readonly media: Readonly<Record<string, { readonly src: string; readonly played: readonly (readonly [number, number])[]; readonly positionMs: number; readonly durationMs: number }>>;
}

/** A heading, for a table of contents. `id` is the id of its block. */
export interface OutlineItem {
  readonly id: string;
  readonly level: HeadingLevel;
  readonly label: string;
}

/** A place an agent may fill in a document from a template. */
export interface TemplateSlot {
  /** The id of a block of the template, or of a list item or column in it. */
  readonly blockId: string;
  /** What is open: `inline` its text, or a fold's or callout's title; `blocks` what it holds: blocks, items, columns or rows; `attributes` its other fields, such as `src`. */
  readonly kind: 'inline' | 'blocks' | 'attributes';
  /** Tells the agent what goes there. */
  readonly description: string;
  /** For `blocks`: how many blocks, items, columns or rows it may hold. */
  readonly maxBlocks?: number;
}

/** A document to start from. In a document made from it an agent may change only its `slots`; a person all of it. */
export interface JinshuTemplate {
  /** Recorded as `template` in each document made from it: the slots hold in those alone. Another `id` lets go of the ones there are. */
  readonly id: string;
  readonly doc: JinshuDocument;
  readonly slots: Readonly<Record<string, TemplateSlot>>;
}
