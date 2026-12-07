import { Code, CodeBlock } from './Code';

const install = `npm install @liulidesign/core
npx lingxia dev --platform ios`;

const response = `{
  "id": "note_8f2c",
  "title": "Trip to the coast",
  "updatedAt": "2026-11-14T09:42:00Z",
  "sharedWith": ["ana@example.com", "kai@example.com"]
}`;

/** A command to copy: the title says what it is, and the copy button puts the code on the clipboard. */
export function Command() {
  return <CodeBlock code={install} language="bash" label="Install commands" title="Terminal" data-testid="install" />;
}

/** Without a header: an example response to read, not to copy, whose long line scrolls sideways. */
export function Plain() {
  return <CodeBlock code={response} language="json" label="Example response" isCopyable={false} data-testid="response" />;
}

const excerpt = `export function total(items: readonly Item[]) {
  let sum = 0;
  for (const item of items) sum += item.price * item.count;
  return Math.round(sum * 100) / 100;
}`;

/** An excerpt with its numbers in the file, two lines marked. */
export function Numbered() {
  return <CodeBlock code={excerpt} language="ts" label="total in cart.ts" title="cart.ts" hasLineNumbers startLineNumber={41} highlightLines={[43, 44]} data-testid="numbered" />;
}

const change = `--- a/cart.ts
+++ b/cart.ts
@@ -42,4 +42,4 @@
   let sum = 0;
   for (const item of items)
-    sum += item.price;
+    sum += item.price * item.count;
   return Math.round(sum * 100) / 100;`;

/** A change as a unified diff: each sign in its own column, added and removed lines tinted. */
export function Diff() {
  return <CodeBlock code={change} language="ts" label="Change to cart.ts" title="cart.ts" isDiff data-testid="diff" />;
}

const wholeFile = `@@ -1,18 +1,18 @@
 export interface Item {
-  price: number;
+  price: number; // in cents
   count: number;
 }
 
 export function total(items: readonly Item[]) {
   let sum = 0;
   for (const item of items) sum += item.price * item.count;
   return sum;
 }
 
 export function isEmpty(items: readonly Item[]) {
   return items.length === 0;
 }
 
 export function label(items: readonly Item[]) {
-  return \`\${items.length} items\`;
+  return items.length === 1 ? '1 item' : \`\${items.length} items\`;
 }`;

/** A whole file's diff: unchanged lines far from a change fold into a row that shows them. */
export function DiffFolded() {
  return <CodeBlock code={wholeFile} language="ts" label="Change to cart.ts" title="cart.ts" isDiff data-testid="whole-diff" />;
}

const reworked = `--- a/cart.ts
+++ b/cart.ts
@@ -40,7 +40,9 @@
 export function total(items: readonly Item[]) {
   let sum = 0;
-  for (const item of items)
-    sum += item.price;
+  for (const item of items) {
+    if (item.count <= 0) continue;
+    sum += item.price * item.count;
+  }
   return Math.round(sum * 100) / 100;
 }
 
@@ -60,4 +62,3 @@
 export function isEmpty(items: readonly Item[]) {
-  // An empty cart has no items.
   return items.length === 0;
 }`;

/** The old file beside the new on a wide screen, each numbered from the hunk headers; a phone shows the unified diff. */
export function DiffSplit() {
  return <CodeBlock code={reworked} language="ts" label="Change to cart.ts" title="cart.ts" isDiff diffLayout="split" data-testid="split" />;
}

const config = `export default {
  name: 'notes',
  version: '1.4.0',
  pages: ['pages/home/index', 'pages/note/index', 'pages/settings/index'],
  window: { title: 'Notes', theme: 'system' },
  network: { timeout: 15000, retries: 2 },
  storage: { quota: '50MB', encrypt: true },
  share: { targets: ['link', 'image'] },
  sync: { interval: 300, onCellular: false },
  logs: { level: 'warn' },
};`;

/** A long file in a short box: past `maxHeight` the code scrolls up and down under the title's line. */
export function Capped() {
  return <CodeBlock code={config} language="ts" label="lxapp.config.ts" title="lxapp.config.ts" maxHeight={160} data-testid="capped" />;
}

const prompt = 'Summarise the note in three short bullet points, keep every date and amount exactly as written, and end with one line listing anything that still needs an answer.';

/** Prose-like text, such as a prompt, wrapped at the block's width rather than scrolled. */
export function Wrapped() {
  return <CodeBlock code={prompt} label="Prompt" title="Prompt" isWrapped data-testid="wrapped" />;
}

/** In a sentence: a file name and a value to type exactly. */
export function InSentence() {
  return (
    <text className="text-body text-text">
      Set <Code text="minRuntime" data-testid="key" /> in <Code text="lxapp.json" /> to the oldest runtime you test on.
    </text>
  );
}

const handler = `import { lx } from '@lingxia/logic';

export async function sync(notes: readonly Note[]) {
  const changed = notes.filter(note => note.isDirty);
  if (changed.length === 0) return { sent: 0 };
  const response = await fetch('https://api.example.com/notes', {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify(changed),
  });
  if (!response.ok) {
    lx.log.warn('sync failed', response.status);
    return { sent: 0, status: response.status };
  }
  for (const note of changed) note.isDirty = false;
  return { sent: changed.length };
}`;

/** A whole file in a chat answer: its first lines, and a button for the rest. Copying gets the whole file. */
export function Folded() {
  return <CodeBlock code={handler} language="ts" label="sync.ts" title="sync.ts" hasLineNumbers collapsedLines={6} data-testid="folded" />;
}

/** The home tile. */
export function Specimen() {
  return <CodeBlock code={'const a = 1;\nconst b = 2;'} label="Sample" className="w-36" />;
}
