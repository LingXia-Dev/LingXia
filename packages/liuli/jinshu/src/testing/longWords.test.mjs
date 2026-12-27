import assert from 'node:assert/strict';
import { test } from 'node:test';
import { longWord, longWords } from '../../../core/src/testing/longWords.mjs';
import { renderPage } from './harness.mjs';

// A document is somebody's words: read, edited or compared, one with no place to break stays inside.
test('a word longer than the line is cut at the edge in every block, read, edited and compared', async () => {
  const screen = await renderPage(linked => `import { JinshuDiff, JinshuEditor, JinshuView } from '@liulidesign/jinshu';
    import * as d from ${JSON.stringify(`${linked}/src/schema/helpers`)};
    const words = ${JSON.stringify(`See ${longWord} for it`)};
    const none = () => {};
    const p = id => d.paragraph([d.run(words)], { id });
    const blocks = [
      p('a'), d.heading(2, words, { id: 'b' }), d.quote([p('c1')], { id: 'c' }), d.callout('tip', [p('d1')], { title: words, id: 'd' }),
      d.list('bullet', [d.listItem(words, { id: 'e1' })], { id: 'e' }), d.details(words, [p('f1')], { id: 'f' }),
      d.table(['Week', words], [['3', words], [words, 'Friday']], { id: 'g' }), d.codeBlock(words, { language: 'ts', filename: words, id: 'h' }),
      d.image('https://example.com/a.png', { alt: 'A', caption: words, id: 'i' }), d.video('https://example.com/a.mp4', { caption: words, id: 'j' }),
      d.audio('https://example.com/a.mp3', { title: words, id: 'k', transcript: [p('k1')] }),
      d.fileBlock('https://example.com/a.pdf', words, { description: words, id: 'l' }),
    ];
    const doc = d.createDocument({ title: words, blocks });
    const changed = d.createDocument({ title: words, blocks: [d.paragraph([d.run(words + ' now')], { id: 'a' }), p('new'), ...blocks.slice(2)] });
    export function render() { return <page>
      <view data-testid="View"><JinshuView doc={doc} /></view>
      <view data-testid="Wide view"><JinshuView doc={doc} contentWidth="full" /></view>
      <view data-testid="Scrolling view" className="h-100"><JinshuView doc={doc} scrollable /></view>
      <view data-testid="Editor"><JinshuEditor doc={doc} onOps={none} confirmLeave={false} /></view>
      <view data-testid="Diff"><JinshuDiff before={doc} after={changed} /></view>
    </page>; }`);
  const wrong = ['View', 'Wide view', 'Scrolling view', 'Editor', 'Diff'].flatMap(name => {
    const texts = longWords(screen.getByTestId(name));
    return texts.length === 0 ? [`${name}: shows the word nowhere`] : texts.filter(({ fault }) => fault).map(({ fault }) => `${name}: ${fault}`);
  });
  assert.deepEqual(wrong, []);
});
