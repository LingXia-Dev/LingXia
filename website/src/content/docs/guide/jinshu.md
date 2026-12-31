---
title: A document editor (Jinshu)
description: Put a document in your app that a person and their agents write together.
---

**Jinshu** (锦书) is a block editor you can put on a page: headings, lists, tables, code, equations, columns, and blocks of your own. Type `/` to insert one.

It is made for a person and their agents working on the same document, with the person in charge.

## What people see

- **A mark on every block an agent changed.** One press undoes that change and leaves the person's own words alone.
- **Suggestions instead of surprises.** In `suggest` mode, an agent's edit waits in place, word by word, to be accepted or refused. An edit to the block someone is typing in always becomes a suggestion.
- **No silent overwriting.** If the document changed elsewhere, the new version appears. If there are unsaved edits, Jinshu asks which version to keep.

It is for one person and their agents. Several people typing at once is not supported.

## Add it

```bash
npm install @liulidesign/jinshu
```

Logic loads and saves the document. You write those two functions:

```ts
// pages/doc/index.ts
import { definePage } from '@lingxia/logic';
import {
  createJinshuSources, emptyJinshuPageState,
} from '@liulidesign/jinshu/source';
import { api } from '../../shared/api';

const documents = createJinshuSources((key: string) => ({
  // resolves { doc, version }
  load: () => api.load(key),
  // resolves { status: 'saved', version }
  save: ({ doc, baseVersion }) => api.save(key, doc, baseVersion),
}));

export default definePage({
  data: { doc: emptyJinshuPageState() },
  setup(page) {
    const shown = documents.bind(page, (d, doc) => { d.doc = doc; });
    return {
      onLoad() { void shown.show('notes'); },
      actions: { syncDoc: documents.serve },
    };
  },
});
```

The View shows the editor:

```tsx
// pages/doc/index.tsx
import { JinshuEditor } from '@liulidesign/jinshu/JinshuEditor';
import type { View } from './$types';

export function render({ actions }: View) {
  return (
    <page className="bg-canvas">
      <JinshuEditor channel={actions.syncDoc} docKey="notes" scrollable
        className="grow basis-0 min-h-0 px-4" />
    </page>
  );
}
```

## Let an agent write

`createJinshuTools` gives you five tools to hand to your agent: list, read, edit, undo and save. They work on the same document that is on the screen. You tell it which documents there are:

```ts
const tools = createJinshuTools({
  documents,
  list: query => [{ key: 'notes', title: 'Notes' }]
    .filter(d => d.title.includes(query)),
});
```

## Good to know

- Jinshu is a preview: names and props can still change.
- Documents are stored as JSON, or as ordinary Markdown files with `format: 'markdown'`.
- `JinshuView` shows a document without editing. `JinshuDiff` compares two versions.
