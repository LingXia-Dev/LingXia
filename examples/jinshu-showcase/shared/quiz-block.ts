import { createRegistry, defineBlock } from '@liulidesign/jinshu/schema';

/** The demo's custom block: Logic registers it, the View renders it. */
export interface QuizAttributes extends Record<string, unknown> {
  readonly question: string;
  readonly options: readonly string[];
  readonly answerIndex: number;
  readonly explanation: string;
}

export const quizBlock = defineBlock<QuizAttributes>({
  type: 'x-demo-quiz',
  version: 1,
  attributesSchema: {
    type: 'object',
    required: ['question', 'options', 'answerIndex', 'explanation'],
    properties: {
      question: { type: 'string', minLength: 1 },
      options: { type: 'array', items: { type: 'string' } },
      answerIndex: { type: 'integer', minimum: 0 },
      explanation: { type: 'string' },
    },
  },
  content: 'none',
  aiDescription: 'Single-choice comprehension quiz card with instant feedback.',
  aiExample: {
    type: 'x-demo-quiz',
    attributes: {
      question: 'Why does every Jinshu block carry a stable id?',
      options: ['For CSS selectors', 'For lossless live reconcile & surgical AI patches'],
      answerIndex: 1,
      explanation: 'Stable IDs anchor AI edits, external links, observations, and live reconciliation.',
    },
  },
  fallbackText: attributes => `[测验] ${attributes.question}`,
});

export const demoRegistry = createRegistry({ blocks: [quizBlock] });
