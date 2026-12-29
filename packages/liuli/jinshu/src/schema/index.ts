/** The document format, as pure functions for Logic, a page, a server and a script alike. */

// Making documents.
export {
  audio, callout, codeBlock, columns, createDocument, customBlock, details, divider, fileBlock, hardBreak, heading, image, inlineAtom, inlineMath,
  list, listItem, mathBlock, paragraph, quote, run, table, tableRow, video,
} from './internal.ts';
export type { TableRowInput } from './internal.ts';

// Reading and checking them.
export { checkDocument, documentTitle, extractOutline, normalizeDocument, plainText, walkBlocks } from './internal.ts';
export type { CheckOptions, OutlineItem, Problem, ProblemCode, ProblemLimit, ProblemSeverity, ProblemSubject, FormatRule, FormatSubjectMark } from './internal.ts';

// Editing them.
export { applyOps, spaceCjkOps } from './internal.ts';
export type {
  AnyJinshuOp, ApplyOpsResult, BlockInput, BlockWithout, EditField, JinshuOp, JinshuTableAction, JinshuTextOp, MarkupOrBlocks, Position, TextTarget,
} from './internal.ts';

// Converting them.
export { documentToMarkdown, documentToMarkup, htmlToBlocks, markdownToBlocks, markdownToDocument, markupToBlocks } from './internal.ts';
export type { HtmlReadOptions, MarkdownOriginal, MarkdownOriginalSegment, MarkupReadResult, MarkupWriteOptions } from './internal.ts';

// Comparing them.
export { diffDocuments } from './internal.ts';
export type { AttributeChange, BlockDiffEntry, JinshuDiffMode, DocumentDiff, TextChange } from './internal.ts';

// Custom blocks, and what a model is told of the format.
export { attributesOf } from './upgrade.ts';
export { createRegistry, defineBlock, defineInline, exportAiSchema } from './internal.ts';
export type { BlockAttributesOf, BlockProps, BlockSpec, BlockSpecContent, ExportedAiSchema, InlineSpec, JinshuRegistry, JsonSchema, JsonSchemaType } from './internal.ts';

// What was read and played.
export { playedRatio, reduceObservations } from './internal.ts';
export type { JinshuProgress, Observation } from './internal.ts';

// The document.
export type {
  AudioBlock, CalloutBlock, CalloutTone, CodeBlock, ColumnItem, ColumnsBlock, CustomBlock, DetailsBlock, DividerBlock, FileBlock, FileDisplay, HardBreak, HeadingBlock, HeadingLevel, HighlightTone,
  ImageBlock, ImageSize, Inline, InlineAtom, InlineMarkKey, InlineMarks, InlineMath, InlineRun, JinshuBlock, JinshuDocument, JinshuFormat, ListBlock, ListItem, ListStyle, MathBlock, MediaChapter, MediaSeek, ParagraphBlock,
  QuoteBlock, ScriptKind, TableAlign, TableBlock, TableCell, TableRow, VideoBlock, VideoSeek, VideoSubtitle,
} from './internal.ts';

// What a source answers with, and what it is given.
export type {
  FilePolicy, FilePolicyInline, HistoryEntry, HistoryStepKind, HistoryStepWords, JinshuTemplate, MediaPolicy, OpBatch, Origin, OriginKind, OutdatedReason, SuggestedChange, Suggestion, SuggestionDowngrade, TemplateSlot,
} from './internal.ts';
