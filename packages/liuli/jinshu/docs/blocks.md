# Custom blocks

A **custom block** is a block your app adds to Jinshu, such as a quiz. Its **definition** describes one type of block,
including the attributes it stores and the text to show when a page cannot draw it. Use `defineBlock` to make the definition
and `createRegistry` to collect your block and inline definitions in a **registry**.

Pass the registry to the source that reads and saves the document. On the page, `customBlocks` maps each type to its renderer.

```ts
// parts/quiz.ts
import { createRegistry, defineBlock, defineInline } from '@liulidesign/jinshu/schema';

export type Quiz = { question: string; options: string[]; answerIndex: number };

export const quiz = defineBlock<Quiz>({
  type: 'x-school-quiz',
  version: 1,
  attributesSchema: {
    type: 'object',
    additionalProperties: false,
    required: ['question', 'options', 'answerIndex'],
    properties: { question: { type: 'string' }, options: { type: 'array', items: { type: 'string' } }, answerIndex: { type: 'integer', minimum: 0 } },
  },
  content: 'none',
  aiDescription: 'A question with one correct answer.',
  fallbackText: ({ question }) => question,
});

export const due = defineInline<{ date: string }>({
  inline: 'x-school-due',
  version: 1,
  attributesSchema: { type: 'object', required: ['date'], properties: { date: { type: 'string' } } },
  aiDescription: 'The due date of an assignment, in YYYY-MM-DD form.',
  fallbackText: ({ date }) => `Due ${date}`,
});

export const registry = createRegistry({ blocks: [quiz], inlines: [due] });
```

```ts
// logic/quizzes.ts
import { lx } from '@lingxia/logic';
import { createJinshuSources, deviceSourceOptions } from '@liulidesign/jinshu/source';
import { registry } from '../parts/quiz';

export const quizzes = createJinshuSources(key => ({ ...deviceSourceOptions(lx.storage, `quiz/${key}`), registry }));
```

The source rejects edits that fail the definition's schema. Keep the type name stable because documents store it.
`fallbackText` supplies the text for Markdown export, search, pasting into a line, and pages without a renderer.

When the attributes change shape, raise `version` and provide an `upgrade` from every earlier version. For example,
a quiz that allows several correct answers could use the following definition in place of `quiz`.

```ts
// logic/quizzes2.ts
import { defineBlock } from '@liulidesign/jinshu/schema';
import { type Quiz, quiz } from '../parts/quiz';

type Quiz2 = Omit<Quiz, 'answerIndex'> & { answers: number[] };

export const quiz2 = defineBlock<Quiz2>({
  ...quiz,
  version: 2,
  upgrade: old => {
    const { answerIndex, ...rest } = old as Quiz;
    return { ...rest, answers: [answerIndex] };
  },
  attributesSchema: {
    type: 'object',
    additionalProperties: false,
    required: ['question', 'options', 'answers'],
    properties: { question: { type: 'string' }, options: { type: 'array', items: { type: 'string' } }, answers: { type: 'array', items: { type: 'integer', minimum: 0 } } },
  },
  fallbackText: ({ question }) => question,
});
```

Pages and agents see upgraded attributes immediately. In Logic, `getState().doc`, `beforeApply` and `validateBatch`
see blocks as stored. Use `attributesOf` to read them with the current definition. It calls `upgrade` for older versions
and returns `null` for a different type, a newer version, a failed upgrade or invalid attributes. The same call works with a custom inline
and its `defineInline` definition.

```ts
// logic/answers.ts
import { attributesOf } from '@liulidesign/jinshu/schema';
import type { JinshuSource } from '@liulidesign/jinshu/source';
import { quiz2 } from './quizzes2';

export function correctAnswers(source: JinshuSource, id: string): number[] | null {
  const block = source.getState().doc.blocks.find(block => block.id === id);
  return block ? attributesOf(quiz2, block)?.answers ?? null : null;
}
```

Reading leaves the stored version alone. If the page cannot read a block, it shows the fallback.
When an [update](format.md#edits) changes a custom block's attributes, the source writes the current version
and calls `fallbackText` to write `fallback`. Set keys directly, as in
`{ op: 'update', id, attributes: { answers: [0, 2] } }`. With `additionalProperties: false`, the schema rejects misspelled keys.

Here is the renderer for the original single-answer definition.

```tsx
// parts/quizBlocks.tsx
import { useLocal } from '@lingxia/view';
import { RadioGroup } from '@liulidesign/core/RadioGroup';
import type { CustomBlocks, CustomBlockView } from '@liulidesign/jinshu/JinshuEditor';
import type { BlockProps } from '@liulidesign/jinshu/schema';
import type { quiz } from './quiz';

function QuizView({ block, mode, emit, updateAttributes }: BlockProps<typeof quiz>) {
  const { question, options, answerIndex } = block.attributes;
  const picked = useLocal<string | null>(null);
  const pick = (value: string) => {
    if (mode === 'edit') return updateAttributes({ answerIndex: options.indexOf(value) });
    picked.set(value);
    emit('answer', { right: options.indexOf(value) === answerIndex });
  };
  return <RadioGroup label={question} items={options.map(option => ({ value: option, label: option }))} value={mode === 'edit' ? options[answerIndex] : picked.value} onChange={pick} />;
}

export const quizBlocks: CustomBlocks = {
  'x-school-quiz': {
    renderBlock: QuizView,
    // Offers it in the `/` menu and under `+`.
    insert: { label: 'Quiz', icon: 'checklist', keywords: ['question', 'test'], attributes: { question: 'Which one?', options: ['A', 'B'], answerIndex: 0 } },
  } satisfies CustomBlockView<typeof quiz>,
};
```

```tsx
// pages/quiz/index.tsx
import { useView } from '@lingxia/view';
import { JinshuEditor } from '@liulidesign/jinshu/JinshuEditor';
import { quizBlocks } from '../../parts/quizBlocks';
import type page from './index';

export function render() {
  const { actions } = useView<typeof page>();
  return (
    <page>
      <JinshuEditor channel={actions.syncDoc} docKey="week-1" customBlocks={quizBlocks} />
    </page>
  );
}
```

```ts
// pages/quiz/index.ts
import { definePage } from '@lingxia/logic';
import { quizzes } from '../../logic/quizzes';

export default definePage({ actions: { syncDoc: quizzes.serve } });
```

With `doc`, both `JinshuEditor` and `JinshuView` require the same `registry` when you pass `customBlocks` or
`customInlines`. The editor checks edits and updates `fallback` from the new attributes before calling `onChange`.
With `docKey`, pass the registry to `createJinshuSources`. If you supply a renderer but the source's registry lacks
the definition or knows only an older version, the page shows the fallback and logs a warning once per type.

```tsx
// pages/draft/index.tsx
import { useLocal } from '@lingxia/view';
import { JinshuEditor } from '@liulidesign/jinshu/JinshuEditor';
import { createDocument } from '@liulidesign/jinshu/schema';
import { registry } from '../../parts/quiz';
import { quizBlocks } from '../../parts/quizBlocks';

export function render() {
  const doc = useLocal(createDocument());
  return <page><JinshuEditor doc={doc.value} onChange={next => doc.set(next)} registry={registry} customBlocks={quizBlocks} /></page>;
}
```

`JinshuView` takes the same `customBlocks`; `'x-school-quiz': QuizView` alone is enough where nobody inserts the block by hand.

| What `renderBlock` gets | |
| --- | --- |
| `block` | The block; `BlockProps<typeof quiz>` types its `attributes` |
| `mode` | `edit` in an editor that is not `readOnly`, else `view` |
| `updateAttributes` | With `mode: 'edit'` only: writes the attributes given and keeps the others, as one step that undo takes back |
| `emit(type, data)` | In a reader: tells `onObserve` what the person did, as a `block` event |

Give `maxNodes` beside `renderBlock` when a block draws more than 48 nodes. Pieces of a line, such as a person or a date, are made with
`defineInline` and drawn by `customInlines`. The agent tools describe both to the model from `aiDescription` and the schema, once they have
the [registry](agents.md#tools-for-a-model) too.
