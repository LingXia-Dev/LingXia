// Type test, checked by `tsc`: a component is given a document or a source, never both, neither or half
// of one, and what only one of them can honor is refused on the other.
import { useRead } from '@lingxia/view';
import type { JinshuChannelAction } from '../channel';
import { JinshuDiff } from '../JinshuDiff/JinshuDiff';
import { JinshuEditor, type CustomBlockInsert, type JinshuEditorProps } from '../JinshuEditor/JinshuEditor';
import { JinshuProvider, JinshuView } from '../JinshuView/JinshuView';
import type { DocumentDiff } from '../schema/diff';
import { attributesOf, createRegistry } from '../schema/index';
import type { BlockSpec, Inline, InlineSpec, JinshuDocument } from '../schema/types';

declare const doc: JinshuDocument;
declare const atom: Inline;
declare const poll: BlockSpec<{ answers: number[] }>;
declare const tag: InlineSpec<{ label: string }>;
const answers: number[] | undefined = attributesOf(poll, doc.blocks[0])?.answers;
const label: string | undefined = attributesOf(tag, atom)?.label;
// @ts-expect-error a block spec cannot read an inline
attributesOf(poll, atom);
// @ts-expect-error an inline spec cannot read a block
attributesOf(tag, doc.blocks[0]);
declare const diff: DocumentDiff;
declare const syncDoc: JinshuChannelAction;
declare const load: Parameters<typeof useRead<[], JinshuDocument>>[0];
declare const docKey: string | undefined;
const none = () => {};

export function Loaded() {
  const read = useRead(load);
  return <JinshuView doc={read.value} />;
}

export const allowed = [
  <JinshuView doc={doc} registry={createRegistry()} customBlocks={{}} customInlines={{}} />,
  <JinshuEditor doc={doc} onChange={none} registry={createRegistry()} customBlocks={{}} customInlines={{}} />,
  <JinshuView docKey="a" customBlocks={{}} />,
  <JinshuEditor docKey="a" customInlines={{}} />,
  <JinshuView doc={doc} progress={{ blocks: {}, media: {} }} onCodeCopy={none} />,
  <JinshuView docKey="a" channel={syncDoc} hasUpdateHighlights hasAgentActivity={false} fallback={<text>Gone</text>} />,
  <JinshuProvider channel={syncDoc}><JinshuEditor docKey="a" toolbarPosition="static" /></JinshuProvider>,
  <JinshuEditor doc={doc} onChange={none} registry={createRegistry()} />,
  <JinshuEditor doc={null} onChange={none} />,
  <JinshuEditor doc={doc} onChange={none} saveStatus="dirty" />,
  <JinshuEditor doc={doc} readOnly />,
  <JinshuEditor docKey="a" channel={syncDoc} appAsks={['conflict', 'would-drop']} />,
  <JinshuEditor doc={doc} onChange={none} saveAction={none} saveStatus="dirty" format="markdown" />,
  <JinshuDiff before={doc} after={null} />,
  <JinshuDiff diff={diff} />,
];

export const refused = [
  // @ts-expect-error a reader with custom blocks needs their definitions
  <JinshuView doc={doc} customBlocks={{}} />,
  // @ts-expect-error the same for inline atoms
  <JinshuView doc={doc} customInlines={{}} />,
  // @ts-expect-error a source has its own registry
  <JinshuView docKey="a" registry={createRegistry()} />,
  // @ts-expect-error a page editor needs its block definitions
  <JinshuEditor doc={doc} onChange={none} customBlocks={{}} />,
  // @ts-expect-error the same for inline atoms
  <JinshuEditor doc={doc} readOnly customInlines={{}} />,
  // @ts-expect-error neither
  <JinshuView />,
  // @ts-expect-error both
  <JinshuView doc={doc} docKey="a" />,
  // @ts-expect-error a channel that names no document
  <JinshuView channel={syncDoc} />,
  // @ts-expect-error a document needs no channel
  <JinshuView doc={doc} channel={syncDoc} />,
  // @ts-expect-error loading is null, not undefined
  <JinshuView doc={undefined} />,
  // @ts-expect-error a key that may be missing
  <JinshuView docKey={docKey} />,
  // @ts-expect-error no live update reaches a document the page holds
  <JinshuView doc={doc} hasUpdateHighlights />,
  // @ts-expect-error nor an agent's change
  <JinshuView doc={doc} hasAgentActivity />,
  // @ts-expect-error the page says itself that its document is unavailable
  <JinshuView doc={doc} fallback={<text>Gone</text>} />,
  // @ts-expect-error the source has its own
  <JinshuView docKey="a" filePolicy={{ inline: 'never' }} />,
  // @ts-expect-error neither
  <JinshuEditor />,
  // @ts-expect-error both
  <JinshuEditor doc={doc} onChange={none} docKey="a" />,
  // @ts-expect-error a channel that names no document
  <JinshuEditor channel={syncDoc} />,
  // @ts-expect-error edits would be lost
  <JinshuEditor doc={doc} />,
  // @ts-expect-error ops alone leave the page to make the document again
  <JinshuEditor doc={doc} onOps={none} />,
  // @ts-expect-error a Save that never knows whether there is something to save
  <JinshuEditor doc={doc} onChange={none} saveAction={none} />,
  // @ts-expect-error nothing is edited, so nothing is saved
  <JinshuEditor doc={doc} readOnly saveAction={none} saveStatus="saved" />,
  // @ts-expect-error no source, so nothing waits
  <JinshuEditor doc={doc} onChange={none} appAsks={['conflict']} />,
  // @ts-expect-error the source takes the edits
  <JinshuEditor docKey="a" onChange={none} />,
  // @ts-expect-error the source saves
  <JinshuEditor docKey="a" saveAction={none} />,
  // @ts-expect-error the source knows where saving stands
  <JinshuEditor docKey="a" saveStatus="dirty" />,
  // @ts-expect-error the source has its own registry
  <JinshuEditor docKey="a" channel={syncDoc} registry={createRegistry()} />,
  // @ts-expect-error the source knows its format
  <JinshuEditor docKey="a" format="markdown" />,
  // @ts-expect-error neither
  <JinshuDiff />,
  // @ts-expect-error half a comparison
  <JinshuDiff before={doc} />,
  // @ts-expect-error both
  <JinshuDiff before={doc} after={doc} diff={diff} />,
];

declare const quiz: BlockSpec<{ question: string }>;
export const insert: CustomBlockInsert<typeof quiz> = { label: 'Quiz', attributes: { question: 'Why?' } };
// @ts-expect-error a misspelled attribute
export const typo: CustomBlockInsert<typeof quiz> = { label: 'Quiz', attributes: { qustion: 'Why?' } };

export const spread = (props: JinshuEditorProps) => <JinshuEditor {...props} />;
