import { test } from 'node:test';
import assert from 'node:assert/strict';
import { checkDocument, createDocument, createRegistry, documentToMarkup } from '@liulidesign/jinshu/schema';
import { drawingAttributes, drawingBlock } from './jinshu.ts';
import { createHuapingSource } from './source/source.ts';
import { drawn, layBoard, renderPage } from './testing/harness.mjs';
import { flow } from './testing/make.mjs';

const registry = createRegistry({ blocks: [drawingBlock] });
const document = () => createDocument({ title: 'Notes', blocks: [{ id: 'b1', type: drawingBlock.type, version: 1, attributes: drawingAttributes('flow', 'Sign-in', flow()), fallback: 'Sign-in: Login · Session' }] });

test('a document takes the block, checks it, and gives an agent its key and words', () => {
  const doc = document();
  assert.deepEqual(checkDocument(doc, { registry }), []);
  const bad = { ...doc, blocks: [{ ...doc.blocks[0], attributes: { label: 'No key' } }] };
  assert.notDeepEqual(checkDocument(bad, { registry }), []);
  const view = documentToMarkup(doc, { registry });
  assert.match(view, /flow/);
  assert.match(view, /Login · Session/);
});

test('the block shows the drawing live, and an edit to it leaves the document alone', async () => {
  const source = createHuapingSource({ key: 'flow' });
  await source.open();
  source.apply([{ op: 'add', elements: flow().elements }]);
  const screen = await renderPage(
    linked => `import { useView } from '@lingxia/view';
import { JinshuView } from '@liulidesign/jinshu/JinshuView';
import { HuapingProvider, HuapingView } from ${JSON.stringify(`${linked}/src/HuapingView/HuapingView`)};
const doc = ${JSON.stringify(document())};
const Drawing = ({ block: { attributes } }) => <view style={{ height: 320 }}><HuapingView drawingKey={attributes.drawingKey} label={attributes.label} dragMode="scroll" className="grow" data-testid="drawing" /></view>;
export function render() {
  const { actions } = useView();
  return <page><HuapingProvider channel={actions.syncDrawing}><JinshuView doc={doc} customBlocks={{ 'x-huaping-drawing': Drawing }} /></HuapingProvider></page>;
}
`,
    { channels: { syncDrawing: (params, channel) => source.serve(params, channel) } },
  );
  await screen.settle();
  const words = () => drawn(screen).flatMap(({ texts }) => texts);
  layBoard(screen, 'drawing', 640, 320);
  assert.ok(screen.queryAll(node => node.props.ariaLabel === 'Sign-in').length > 0);
  source.apply([{ op: 'delete', ids: ['login', 'login-text'] }]);
  await screen.settle();
  const left = words();
  assert.ok(left.includes('Session'));
  assert.ok(!left.includes('Login'));
  source.close();
});
