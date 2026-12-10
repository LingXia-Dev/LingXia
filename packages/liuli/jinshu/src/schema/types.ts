/**
 * Core Jinshu Document Schema types (@liulidesign/jinshu/schema).
 * Zero UI dependencies; shared across Logic, View, CLI, and Node tests.
 */

/** How a document is stored: Jinshu JSON, or a Markdown file holding the subset Markdown can say. */
export type JinshuFormat = 'json' | 'markdown';

/** Current document format version; a document with a higher `version` is an error. */
export const JINSHU_DOC_VERSION = 1;

export interface JinshuDocument {
  /** Format version; never rewritten by normalize. A newer one is an error. */
  readonly version: number;
  readonly id?: string;
  readonly title?: string;
  /** BCP 47 language tag; omit to follow the app language. */
  readonly lang?: string;
  /** App-defined metadata passed through without interpretation. */
  readonly meta?: Readonly<Record<string, unknown>>;
  readonly blocks: readonly JinshuBlock[];
}

export type HighlightTone = 'accent' | 'warning' | 'success' | 'danger';
export type ScriptKind = 'sub' | 'super';

/** Flat inline text run with boolean/value mark attributes (no nested marks array). */
export interface InlineRun {
  readonly text: string;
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

export type InlineMarkKey = keyof Omit<InlineRun, 'text'>;

/** Soft line break (Shift+Enter). `\n` is forbidden inside `InlineRun.text`. */
export interface HardBreak {
  readonly break: true;
}

/** Inline extension atom registered via `defineInline`. */
export interface InlineAtom {
  /** Unique across the document (blocks, items, rows and atoms share one id space). */
  readonly id: string;
  readonly inline: `x-${string}-${string}`;
  readonly version: number;
  readonly attributes: Readonly<Record<string, unknown>>;
  readonly fallback: string;
}

/** Built-in inline LaTeX math atom. */
export interface InlineMath {
  readonly math: string;
}

export type Inline = InlineRun | HardBreak | InlineAtom | InlineMath;

/** Inline kinds, discriminated by which one of `text` / `break` / `math` / `inline` is present. */
export type InlineKind = 'text' | 'break' | 'math' | 'atom';

export interface BlockBase {
  readonly id: string;
}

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

export interface TableRow {
  readonly id: string;
  readonly cells: readonly TableCell[];
}

export interface ColumnItem {
  readonly id: string;
  readonly blocks: readonly JinshuBlock[];
}

export interface MediaChapter {
  readonly atMs: number;
  readonly title: string;
}

export interface VideoSubtitle {
  readonly lang: string;
  readonly label: string;
  /** The track's file, for export. A page cannot load it, so the reader shows `vtt`. */
  readonly src?: string;
  /** The track itself, as WebVTT text. */
  readonly vtt?: string;
}

export type MediaSeek = 'any' | 'played-only' | 'none';

export type CalloutTone = 'info' | 'tip' | 'warning' | 'danger';
export type ListStyle = 'bullet' | 'ordered' | 'task';
export type TableAlign = 'start' | 'center' | 'end';
export type ImageSize = 'sm' | 'md' | 'full';
export type FileDisplay = 'attachment' | 'inline';
export type HeadingLevel = 1 | 2 | 3 | 4;

export interface ParagraphBlock extends BlockBase {
  readonly type: 'paragraph';
  readonly runs: readonly Inline[];
}

export interface HeadingBlock extends BlockBase {
  readonly type: 'heading';
  readonly level: HeadingLevel;
  readonly runs: readonly Inline[];
}

export interface QuoteBlock extends BlockBase {
  readonly type: 'quote';
  readonly blocks: readonly JinshuBlock[];
}

export interface CalloutBlock extends BlockBase {
  readonly type: 'callout';
  readonly tone: CalloutTone;
  readonly title?: readonly Inline[];
  readonly blocks: readonly JinshuBlock[];
}

export interface DetailsBlock extends BlockBase {
  readonly type: 'details';
  readonly summary: readonly Inline[];
  /** @default false */
  readonly defaultOpen?: boolean;
  readonly blocks: readonly JinshuBlock[];
}

export interface ListBlock extends BlockBase {
  readonly type: 'list';
  readonly style: ListStyle;
  readonly start?: number;
  readonly items: readonly ListItem[];
}

export interface CodeBlock extends BlockBase {
  readonly type: 'code';
  readonly language: string;
  readonly code: string;
  readonly filename?: string;
  readonly highlightLines?: readonly number[];
}

export interface MathBlock extends BlockBase {
  readonly type: 'math';
  readonly latex: string;
}

export interface TableBlock extends BlockBase {
  readonly type: 'table';
  readonly align?: readonly TableAlign[];
  readonly widths?: readonly number[];
  /** `rows[0]` is the header row; omitted when there is none. */
  readonly headerRow?: true;
  readonly rows: readonly TableRow[];
}

export interface ColumnsBlock extends BlockBase {
  readonly type: 'columns';
  readonly widths?: readonly number[];
  readonly columns: readonly ColumnItem[];
}

export interface DividerBlock extends BlockBase {
  readonly type: 'divider';
}

export interface ImageBlock extends BlockBase {
  readonly type: 'image';
  readonly src: string;
  readonly alt?: string;
  readonly width?: number;
  readonly height?: number;
  readonly caption?: readonly Inline[];
  readonly size?: ImageSize;
}

export interface VideoBlock extends BlockBase {
  readonly type: 'video';
  readonly src: string;
  readonly poster?: string;
  readonly durationMs?: number;
  readonly caption?: readonly Inline[];
  readonly chapters?: readonly MediaChapter[];
  readonly subtitles?: readonly VideoSubtitle[];
  /** Tightens the reader's `mediaPolicy.seek` for this video; it never loosens it, so `any` is never written. */
  readonly seek?: Exclude<MediaSeek, 'any'>;
  /** Tightens the reader's `mediaPolicy.maxRate` for this video. */
  readonly maxRate?: number;
}

export interface AudioBlock extends BlockBase {
  readonly type: 'audio';
  readonly src: string;
  readonly title?: string;
  readonly cover?: string;
  readonly durationMs?: number;
  readonly chapters?: readonly MediaChapter[];
  readonly transcript?: readonly JinshuBlock[];
}

export interface FileBlock extends BlockBase {
  readonly type: 'file';
  readonly display?: FileDisplay;
  readonly src: string;
  readonly name: string;
  readonly mimeType?: string;
  readonly sizeBytes?: number;
  readonly pageCount?: number;
  readonly description?: string;
}

export interface ExtensionBlock extends BlockBase {
  readonly type: `x-${string}-${string}`;
  readonly version: number;
  readonly attributes: Readonly<Record<string, unknown>>;
  readonly fallback: string;
  readonly runs?: readonly Inline[];
  readonly blocks?: readonly JinshuBlock[];
}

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
  | ExtensionBlock;

export type BuiltinBlockType = Exclude<JinshuBlock['type'], `x-${string}-${string}`>;

/** Minimal JSON Schema subset used by `defineBlock` / `defineInline` for validation and AI tool export. */
export interface JsonSchema<T = unknown> {
  readonly type?: 'object' | 'string' | 'number' | 'integer' | 'boolean' | 'array' | 'null';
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

export interface BlockSpec<TAttrs = Record<string, unknown>> {
  readonly type: `x-${string}-${string}`;
  readonly version: number;
  readonly attributesSchema: JsonSchema<TAttrs>;
  readonly content: 'none' | 'inline' | { readonly blocks: string };
  readonly aiDescription: string;
  readonly aiExample?: Readonly<Record<string, unknown>>;
  readonly fallbackText: (attributes: TAttrs) => string;
}

export interface InlineSpec<TAttrs = Record<string, unknown>> {
  readonly inline: `x-${string}-${string}`;
  readonly version: number;
  readonly attributesSchema: JsonSchema<TAttrs>;
  readonly aiDescription: string;
  readonly aiExample?: Readonly<Record<string, unknown>>;
  readonly fallbackText: (attributes: TAttrs) => string;
}

export interface JinshuRegistry {
  readonly blocks: ReadonlyMap<string, BlockSpec<any>>;
  readonly inlines: ReadonlyMap<string, InlineSpec<any>>;
}

export type BlockAttributesOf<TSpec> = TSpec extends BlockSpec<infer A> ? A : Record<string, unknown>;

export type BlockMode = 'view' | 'edit';

export interface BlockProps<TSpec extends BlockSpec<any> = BlockSpec<any>> {
  readonly block: Omit<ExtensionBlock, 'attributes'> & { readonly attributes: BlockAttributesOf<TSpec> };
  readonly emit: (type: string, data: unknown) => void;
  readonly mode: BlockMode;
  readonly onUpdateAttributes?: (attributes: Partial<BlockAttributesOf<TSpec>>) => void;
}

/** Distributive Omit preserving union variants. */
export type DistributiveOmit<T, K extends keyof any> = T extends any ? Omit<T, K> : never;

export type BlockInput = DistributiveOmit<JinshuBlock, 'id' | 'fallback' | 'version' | 'blocks' | 'items' | 'columns' | 'rows' | 'transcript'> & {
  readonly id?: string;
  readonly fallback?: string;
  readonly version?: number;
  readonly rows?: readonly { readonly id?: string; readonly cells: readonly TableCell[] }[];
  readonly blocks?: readonly BlockInput[];
  readonly transcript?: readonly BlockInput[];
  readonly items?: readonly {
    readonly id?: string;
    /** @default false */
    readonly checked?: boolean;
    readonly runs: readonly Inline[];
    readonly blocks?: readonly BlockInput[];
  }[];
  readonly columns?: readonly {
    readonly id?: string;
    readonly blocks: readonly BlockInput[];
  }[];
};

export type Position =
  | { readonly before: string }
  | { readonly after: string }
  | { readonly start: string | 'doc' }
  | { readonly end: string | 'doc' };

export type EditField =
  | 'runs'
  | 'code'
  | 'title'
  | 'summary'
  | 'caption'
  | { readonly cell: readonly [rowId: string, col: number] };

/** A history note in no one language: a Jinshu word key and its arguments, worded when drawn. */
export interface NoteWord {
  readonly key: `@jinshu.note.${string}`;
  readonly args?: Readonly<Record<string, string | number>>;
}

/** `note` is free text from whoever wrote the op; `noteWord` is the editor's own, worded in the reader's language. */
export type OpCommon = { readonly note?: string; readonly noteWord?: NoteWord };

export type MarkupOrBlocks =
  | { readonly markup: string; readonly blocks?: never }
  | { readonly blocks: readonly BlockInput[]; readonly markup?: never };

export type JinshuTableAction = 'insert' | 'delete' | 'move';

export type JinshuOp = OpCommon & (
  | ({ readonly op: 'insert'; readonly at: Position } & MarkupOrBlocks)
  | ({ readonly op: 'replace'; readonly id: string } & MarkupOrBlocks)
  | {
      readonly op: 'edit';
      readonly id: string;
      readonly field?: EditField;
      readonly lineRange?: readonly [start: number, end: number];
      readonly find: string;
      readonly replace: string;
      /** @default false */
      readonly all?: boolean;
    }
  | { readonly op: 'update'; readonly id: string; readonly attributes: Readonly<Record<string, unknown>> }
  | {
      /** Rows are addressed by id. insert: `rowId` names the new row, `before`/`after` anchor it (default: append). */
      readonly op: 'table-row';
      readonly id: string;
      readonly action: JinshuTableAction;
      readonly rowId?: string;
      readonly before?: string;
      readonly after?: string;
      readonly cells?: readonly TableCell[];
    }
  | {
      readonly op: 'table-column';
      readonly id: string;
      readonly action: JinshuTableAction;
      readonly index: number;
      readonly toIndex?: number;
      readonly header?: readonly Inline[];
      readonly align?: TableAlign;
      readonly width?: number;
    }
  | { readonly op: 'delete'; readonly id: string }
  | { readonly op: 'move'; readonly id: string; readonly to: Position }
  /** `meta` is merged key by key; a key set to `null` is removed. */
  | { readonly op: 'set-meta'; readonly title?: string; readonly lang?: string; readonly meta?: Readonly<Record<string, unknown>> }
  | { readonly op: 'rewrite'; readonly markup: string }
);

export interface TextTarget {
  readonly blockId: string;
  readonly field?: EditField;
}

export type JinshuTextType = 'paragraph' | 'heading' | 'quote' | 'list' | 'callout' | 'code';

export type JinshuTextOp = OpCommon & (
  | { readonly op: 'text'; readonly target: TextTarget; readonly from: number; readonly to: number; readonly insert: readonly Inline[] }
  | {
      readonly op: 'mark';
      readonly target: TextTarget;
      readonly from: number;
      readonly to: number;
      readonly add?: Partial<Omit<InlineRun, 'text'>>;
      readonly remove?: readonly InlineMarkKey[];
    }
  | { readonly op: 'split'; readonly id: string; readonly at: number; readonly newId: string }
  /** `into`, the previous sibling it folds into, is written in once applied, so a replay cannot fold elsewhere. */
  | { readonly op: 'merge'; readonly id: string; readonly into?: string }
  | {
      readonly op: 'set-type';
      readonly id: string;
      readonly type: JinshuTextType;
      readonly level?: HeadingLevel;
      readonly style?: ListStyle;
      readonly tone?: CalloutTone;
      readonly language?: string;
      readonly childId?: string;
    }
);

export type AnyJinshuOp = JinshuOp | JinshuTextOp;

export type ProblemCode =
  | 'NOT_FOUND'
  | 'STALE_BLOCK'
  | 'NO_MATCH'
  | 'AMBIGUOUS_MATCH'
  | 'PARSE'
  | 'INVALID'
  | 'REJECTED'
  | 'LIMIT'
  /** A document, block, inline or op names a field its type does not have, or `update` names a structural field. */
  | 'UNKNOWN_FIELD'
  /** The document, or a custom block or inline atom, has a `version` newer than this code reads. */
  | 'VERSION'
  /** The person stopped this agent's edits; it reads the document again before editing. */
  | 'STOPPED'
  /** The document's file format cannot hold this, or it could not be read or written exactly. */
  | 'FORMAT';

/** A file-format rule a `FORMAT` problem is about, for words a person reads; `message` stays for agents. */
export type FormatRule =
  // Writing: what a Markdown file cannot say.
  | 'front-matter-line'
  | 'cell-break'
  | 'cell-code-pipe'
  | 'inline-math'
  | 'inline-inexact'
  | 'code-language'
  | 'image-line'
  | 'list-start'
  | 'table-header'
  // Reading: what a Markdown file said that the document keeps differently.
  | 'inline-image'
  | 'link-as-text'
  | 'link-title'
  | 'empty-alt'
  | 'block-in-list'
  | 'heading-in-quote'
  | 'heading-level'
  | 'code-info'
  | 'raw-html'
  | 'alert-type'
  | 'callout-title'
  | 'title-marks'
  | 'list-depth'
  | 'table-cells'
  | 'unreadable';

export type FormatSubjectMark = InlineMarkKey | 'math' | 'atom';

/** What a `FORMAT` problem is about: a block type, a mark, a field (of a block, or of the document), or a rule. */
export type FormatSubject =
  | { readonly block: string }
  | { readonly mark: FormatSubjectMark }
  | { readonly field: string; readonly block?: string }
  | { readonly rule: FormatRule };

export type ProblemSeverity = 'error' | 'warning';

export interface Problem {
  readonly code: ProblemCode;
  readonly severity: ProblemSeverity;
  readonly opIndex?: number;
  readonly id?: string;
  readonly message: string;
  readonly current?: string;
  /** For `FORMAT`: what it is about, so a page can word it for a person. */
  readonly subject?: FormatSubject;
}

export interface CheckOptions {
  readonly allowedSrcSchemes?: readonly string[];
  readonly allowedLxApps?: readonly string[];
  /** The document's file format; `markdown` refuses what a Markdown file cannot hold (problem `FORMAT`). */
  readonly format?: JinshuFormat;
}

export interface ApplyOpsOptions extends CheckOptions {
  /** @default false */
  readonly dryRun?: boolean;
}

export interface ApplyOpsResult {
  readonly doc: JinshuDocument;
  readonly problems: readonly Problem[];
  /** On success: the ops with every id they minted written in, so applying them again gives the same ids. */
  readonly ops?: readonly AnyJinshuOp[];
}

export type OriginKind = 'human' | 'agent' | 'external';

export interface Origin {
  readonly kind: OriginKind;
  readonly id: string;
  /** The name the person knows (Codex, Kimi); without it a human origin is the person themselves. */
  readonly label?: string;
  /** The agent conversation that made the change, as the host names it. */
  readonly conversation?: string;
  /** The app the agent reached Jinshu through. */
  readonly via?: string;
}

export type OpBatchMode = 'direct' | 'suggest';

export interface OpBatch {
  readonly batchId: string;
  readonly origin: Origin;
  readonly base: number;
  readonly ops: readonly AnyJinshuOp[];
  readonly mode?: OpBatchMode;
}

export type SuggestionStatus = 'pending' | 'stale';
export type SuggestionDowngrade = 'focus' | 'large';

export interface BlockSuggestion {
  readonly kind: 'block';
  readonly id: string;
  readonly origin: Origin;
  readonly base: number;
  readonly ops: readonly JinshuOp[];
  readonly status: SuggestionStatus;
  readonly note?: string;
  readonly noteWord?: NoteWord;
  /** Why a direct agent edit became this suggestion: it touched the block being edited, or it was too large. */
  readonly downgraded?: SuggestionDowngrade;
}

export interface RangeSuggestion {
  readonly kind: 'range';
  readonly id: string;
  readonly origin: Origin;
  readonly block: string;
  readonly field?: EditField;
  readonly from: number;
  readonly to: number;
  readonly insert: readonly Inline[];
  readonly note?: string;
  readonly noteWord?: NoteWord;
  readonly downgraded?: SuggestionDowngrade;
}

export type Suggestion = BlockSuggestion | RangeSuggestion;

export interface HistoryEntry {
  readonly batchId: string;
  readonly revision: number;
  readonly origin: Origin;
  readonly acceptedFrom?: Origin;
  readonly timestampMs: number;
  readonly blockIds: readonly string[];
  readonly note?: string;
  readonly noteWord?: NoteWord;
  /** @default false */
  readonly undone?: boolean;
}

export type ConflictKind = 'block' | 'version';

export interface ConflictItem {
  readonly id: string;
  readonly blockId?: string;
  readonly kind: ConflictKind;
  readonly localBlock?: JinshuBlock;
  readonly remoteBlock?: JinshuBlock;
  readonly remoteDoc?: JinshuDocument;
  readonly remoteVersion?: string;
  readonly message: string;
}

export type FilePolicyInline = 'allow' | 'never';

export interface FilePolicy {
  readonly default?: FileDisplay;
  readonly inline?: FilePolicyInline;
}

export interface MediaPolicy {
  readonly seek?: MediaSeek;
  readonly maxRate?: number;
}

export type Observation = { readonly seq: number; readonly sessionId: string } & (
  | { readonly kind: 'dwell'; readonly blockId: string; readonly contentHash?: string; readonly dwellMs: number; readonly seenRatio: number; readonly idleMs: number }
  | { readonly kind: 'played'; readonly blockId: string; readonly src: string; readonly range: readonly [startMs: number, endMs: number]; readonly durationMs: number; readonly rate: number; readonly ended?: true }
  | { readonly kind: 'position'; readonly blockId: string; readonly offset: number }
  | { readonly kind: 'block'; readonly blockId: string; readonly type: string; readonly data: unknown }
);

export interface JinshuProgress {
  readonly seenSeq?: Readonly<Record<string, number>>;
  readonly position?: { readonly blockId: string; readonly offset: number };
  readonly blocks: Readonly<Record<string, { readonly dwellMs: number; readonly seenRatio: number; readonly contentHash?: string }>>;
  readonly media: Readonly<Record<string, { readonly src: string; readonly played: readonly (readonly [number, number])[]; readonly positionMs: number; readonly durationMs: number }>>;
}

export interface OutlineItem {
  readonly id: string;
  readonly level: HeadingLevel;
  readonly label: string;
}

export interface TemplateSlot {
  readonly block: string;
  readonly kind: 'inline' | 'blocks' | 'attributes';
  readonly description: string;
  /** @default false */
  readonly required?: boolean;
  readonly maxBlocks?: number;
}

export interface JinshuTemplate {
  readonly id: string;
  readonly title: string;
  readonly doc: JinshuDocument;
  readonly slots: Readonly<Record<string, TemplateSlot>>;
}
