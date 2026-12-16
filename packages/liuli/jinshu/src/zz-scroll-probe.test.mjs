import test from 'node:test';
import { renderPage } from './testing/harness.mjs';
import { createDocument, heading, paragraph, list, listItem, callout } from './schema/index.ts';
import { createJinshuSource } from './source/index.ts';

test('probe: scroll visibility in 800-block scrollable editor', async () => {
  const { quote } = await import('./schema/index.ts');
  const blocks = [];
  for (let s = 0; s < 40; s++) {
    blocks.push(heading(2, `${s + 1}. Section`, { id: `b-${s * 20}` }));
    for (let b = 1; b <= 19; b++) {
      const id = `b-${s * 20 + b}`;
      if (b === 6) blocks.push(list('bullet', [listItem('A', { id: `${id}-a` })], { id }));
      else if (b === 12) blocks.push(callout('tip', [paragraph('Tip', { id: `${id}-p` })], { id }));
      else if (b === 17) blocks.push(quote([paragraph('Q', { id: `${id}-p` })], { id }));
      else blocks.push(paragraph(`Paragraph content for block ${id}.`, { id }));
    }
  }
  const doc = createDocument({ title: 'Big', blocks });
  const source = createJinshuSource({ key: 'big', defaultDoc: doc });
  const screen = await renderPage(linked => `import { useView } from '@lingxia/view';
import { JinshuEditor } from ${JSON.stringify(`${linked}/src/JinshuEditor/JinshuEditor`)};
export function render() {
  const { actions } = useView();
  if (!actions?.syncDoc) return <view />;
  return <page><JinshuEditor channel={actions.syncDoc} docKey="big" scrollable confirmLeave={false} data-testid="ed" /></page>;
}`, { env: { pointer: 'coarse', sizeClass: 'compact', viewport: { width: 346, height: 800 } }, channels: { syncDoc: (p, c) => source.serve(p, c) } });
  await screen.settle();
  const listEl = screen.getByTestId('ed-blocks');
  for (const start of [0, 10, 20, 30]) {
    const items = [];
    for (let i = start; i < start + 12; i++) items.push({ id: `b-${i}`, ratio: 1, top: (i - start) * 60 });
    screen.visible(listEl, items);
    await screen.settle();
    const r = screen.lastRender();
    console.log('visible', start, JSON.stringify(r));
  }
});
