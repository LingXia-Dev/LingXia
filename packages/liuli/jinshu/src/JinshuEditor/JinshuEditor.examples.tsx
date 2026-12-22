import { useLocal } from '@lingxia/view';
import { callout, codeBlock, createDocument, heading, list, listItem, mathBlock, paragraph, table } from '../schema/helpers';
import { applyOps } from '../schema/ops';
import { JinshuEditor } from './JinshuEditor';

const draft = createDocument({
  title: 'Limits',
  blocks: [
    heading(2, 'What a limit says', { id: 'h1' }),
    paragraph('A limit describes where a function heads.', { id: 'p1' }),
    mathBlock('\\lim_{x \\to 1} \\frac{x^2 - 1}{x - 1} = 2', { id: 'm1' }),
    list('bullet', [listItem('Definition', { id: 'i1' }), listItem('Exercises', { id: 'i2' })], { id: 'l1' }),
    callout('tip', [paragraph('Sketch the graph before you compute.', { id: 'c1p' })], { title: 'Tip', id: 'c1' }),
    table(['Week', 'Topic', 'Due'], [['3', 'Limits', 'Friday'], ['4', 'Continuity', 'Next Friday']], { id: 't1' }),
    codeBlock('const f = (x: number) => x * x;\nf(2);', { language: 'ts', id: 'k1', filename: 'square.ts' }),
  ],
});

const notes = createDocument({
  title: 'Meeting notes',
  blocks: [heading(2, 'Decisions', { id: 'n1' }), paragraph('Ship the reader first; the editor follows in May.', { id: 'n2' }), paragraph('Open: who owns the migration?', { id: 'n3' })],
});

/** The editor on a document the page holds: each edit comes back as ops the page applies. */
export function Draft() {
  const doc = useLocal(draft);
  return <JinshuEditor doc={doc.value} onOps={ops => doc.set(applyOps(doc.value, ops).doc)} confirmLeave={false} data-testid="draft" />;
}

/** Each block's menu offers to hand it to the app's agent; the app opens its own conversation with it. */
export function AskAgent() {
  const doc = useLocal(notes);
  const asked = useLocal<string>('');
  return (
    <view className="gap-3">
      <JinshuEditor
        doc={doc.value}
        onOps={ops => doc.set(applyOps(doc.value, ops).doc)}
        onAskAgent={ids => asked.set(ids.join(', '))}
        confirmLeave={false}
        data-testid="ask-agent"
      />
      {asked.value !== '' && <text className="text-footnote text-muted">{`Handed to the assistant: ${asked.value}`}</text>}
    </view>
  );
}

/** The home tile. */
export function Specimen() {
  return (
    <view className="w-36 gap-1.5 rounded-control border border-line bg-surface p-2.5">
      <text className="text-footnote font-semibold text-text">Limits</text>
      <view className="flex-row items-center gap-1.5">
        <view className="w-0.75 h-4 rounded-full bg-accent" />
        <text className="text-caption text-text">Where a function heads.</text>
      </view>
      <view className="h-1.5 w-24 rounded-full bg-text/8" />
    </view>
  );
}
