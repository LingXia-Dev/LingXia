import type { BlockSpec } from '@liulidesign/jinshu/schema';
import type { Drawing } from './schema/types.ts';
import { textOf } from './schema/words.ts';

/** A drawing in a document. The document holds its key and its words; the drawing itself stays with its source. */
export interface DrawingBlockAttributes extends Record<string, unknown> {
  /** The key the app's `createHuapingSources` knows it by. */
  readonly drawingKey: string;
  /** What the drawing is: "Checkout flow". */
  readonly label: string;
  /** The words in the drawing, for search, agents and a reader that cannot show it. */
  readonly summary: string;
  /** In px. Without it, 320. */
  readonly height?: number;
}

/** The block to register with `createRegistry({ blocks: [drawingBlock] })`. */
export const drawingBlock: BlockSpec<DrawingBlockAttributes> = Object.freeze({
  type: 'x-huaping-drawing',
  version: 1,
  attributesSchema: {
    type: 'object',
    required: ['drawingKey', 'label', 'summary'],
    properties: {
      drawingKey: { type: 'string', minLength: 1 },
      label: { type: 'string' },
      summary: { type: 'string' },
      height: { type: 'integer', minimum: 160, maximum: 1200 },
    },
  },
  content: 'none',
  aiDescription: 'A hand-drawn drawing, kept outside the document: `drawingKey` is its key for the huaping tools, `summary` the words in it. Change the drawing with those tools, not here.',
  fallbackText: ({ label, summary }: DrawingBlockAttributes) => [label, summary].filter(Boolean).join(': '),
} as const);

const MOST_SUMMARY = 2_000;

/** What to put in the block for a drawing, when it goes in and again after it was edited. */
export function drawingAttributes(drawingKey: string, label: string, content: Drawing): DrawingBlockAttributes {
  return { drawingKey, label, summary: textOf(content).slice(0, MOST_SUMMARY).replace(/[\ud800-\udbff]$/, '') };
}
