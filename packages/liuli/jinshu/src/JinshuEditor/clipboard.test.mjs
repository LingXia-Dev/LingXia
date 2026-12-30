import { test } from 'node:test';
import assert from 'node:assert/strict';
import { open } from '../testing/editor.mjs';
import { callout, codeBlock, columns, createDocument, details, divider, heading, image, inlineMath, list, listItem, mathBlock, paragraph, quote, table } from '../schema/internal.ts';
import { pastedHtml } from '../schema/html.ts';

const doc = (...blocks) => createDocument({ blocks });
for (const format of ['json', 'markdown']) {
  test(format + ' copies across pages carry the structure in both the HTML and the pasted document', async () => {
    const from = await open(format, doc(
      codeBlock('print()', { language: 'js' }), table(['City'], [['East']]),
      list('task', [listItem('one', { checked: true }), listItem('two')]), paragraph('Gap'),
    ));
    const to = await open(format, doc(paragraph('End')));
    await from.into('Gap');
    await from.key('Escape');
    for (const [pattern, lines] of [[/<input[^>]*checkbox[^>]*checked/, ['[x] one', '[ ] two']], [/<table>/, ['| City |', '| East |']], [/class="language-js"/, ['```js', 'print()']]]) {
      from.screen.key(from.held(), 'ArrowUp');
      await from.settle();
      from.screen.copy(from.held());
      await from.settle();
      const clip = from.screen.clipboard.at(-1);
      assert.match(clip.html, pattern);
      await to.into('End');
      await to.key('Escape');
      await to.paste(clip);
      assert.deepEqual(to.says(), ['End', ...lines]);
      await to.undo();
    }
  });

  test(format + ' a selection in a paragraph, heading or list item keeps bold and a link together', async () => {
    const marked = [{ text: 'big', bold: true }, { text: ' and ' }, { text: 'map', link: 'https://e.org/' }];
    const runs = [{ text: 'See ' }, ...marked];
    for (const block of [paragraph(runs), heading(2, runs), list('bullet', [listItem(runs)])]) {
      const page = await open(format, doc(block, paragraph('Value')));
      await page.into('See big and map');
      page.screen.selectText(page.field(), 4, page.value().length);
      page.screen.copy(page.field());
      await page.settle();
      const clip = page.screen.clipboard.at(-1);
      await page.key('Escape');
      for (const to of [page, await open(format, doc(paragraph('Value')))]) {
        await to.into('Value');
        await to.paste(clip);
        await to.key('Escape');
        assert.deepEqual(to.doc().blocks.at(-1).runs, [{ text: 'Value' }, ...marked], block.type);
      }
    }
  });

  test(format + ' marks hidden in a heading survive a cut and a paste here and on another page', async () => {
    const last = { text: '6', ...(format === 'json' ? { script: 'super' } : { bold: true }) };
    const from = await open(format, doc(heading(2, [{ text: 'Size 10' }, last]), paragraph('Value')));
    await from.into('Size 106');
    from.screen.selectText(from.field(), 5, 8);
    from.screen.cut(from.field());
    await from.settle();
    const clip = from.screen.clipboard.at(-1);
    assert.match(clip.html, format === 'json' ? /<sup>6<\/sup>/ : /<strong>6<\/strong>/);
    await from.key('Escape');
    for (const to of [from, await open(format, doc(paragraph('Value')))]) {
      await to.into('Value');
      await to.paste(clip);
      await to.key('Escape');
      assert.deepEqual(to.doc().blocks.at(-1).runs, [{ text: 'Value10' }, last]);
    }
  });
}

test('a reference from another page can restore missing structure but cannot authorize a link or picture', () => {
  const read = (body, text) => pastedHtml('<div data-jinshu-copy="elsewhere">' + body + '</div>', { text, allowedSrcSchemes: ['https'] });
  assert.equal(read('<pre><code>run()</code></pre>', '```js\nrun()\n```')[0].language, 'js');
  assert.deepEqual(read('<p>**bold**</p>', '**bold**')[0].runs, [{ text: '**bold**' }], 'our HTML says what is bold');
  assert.equal(read('<ul><li>☑ done</li></ul>', '- [x] done')[0].items[0].checked, true);
  for (const text of ['[Run](javascript:alert)', '[Open](lx://elsewhere)', '![Secret](http://e.org/a.png)']) {
    const blocks = read('label', text);
    assert.ok(blocks.length && !JSON.stringify(blocks).match(/"(link|src)":/), text);
  }
});

const withoutIds = value => JSON.parse(JSON.stringify(value, (key, held) => (key === 'id' ? undefined : held)));

test('blocks of many kinds and marks copied together arrive on another page as they were', async () => {
  const blocks = [
    callout('warning', [paragraph([{ text: 'Keep plugged in', underline: true }]), list('bullet', [listItem('dry')])], { title: [{ text: 'Mind ' }, { text: 'this', italic: true }] }),
    callout('tip', [paragraph('No title')]),
    details('More', [paragraph([{ text: 'H' }, { text: '2', script: 'sub' }, { text: 'O' }])]),
    mathBlock('a < b^2'),
    columns([[paragraph([{ text: 'Left', highlight: 'success' }])], [heading(3, 'Right'), paragraph('Below')]]),
    paragraph([{ text: 'So ' }, inlineMath('x_1'), { text: ' is ' }, { text: 'big', highlight: 'accent', bold: true }]),
    image('https://e.org/a.png', { alt: 'A lake', caption: [{ text: 'At noon', underline: true }] }),
    quote([paragraph([{ text: 'said', strike: true }])]),
    divider(),
    paragraph([{ text: '*not* `marks`' }]),
  ];
  const from = await open('json', doc(paragraph('First'), ...blocks, paragraph('Last')));
  const to = await open('json', doc(paragraph('Start')));
  await from.into('Last');
  await from.key('Escape');
  for (let i = 0; i <= blocks.length; i++) {
    from.screen.key(from.held(), 'Shift+ArrowUp');
    await from.settle();
  }
  from.screen.copy(from.held());
  await from.settle();
  await to.into('Start');
  await to.key('Escape');
  await to.paste(from.screen.clipboard.at(-1));
  assert.deepEqual(withoutIds(to.doc().blocks.slice(2, -1)), withoutIds(from.doc().blocks.slice(1, -1)));
});

test('words copied out of a code field are letters on another page, whatever they look like', async () => {
  const sql = 'SELECT `id` FROM **users**';
  const from = await open('json', doc(codeBlock(sql, { language: 'sql' })));
  const to = await open('json', doc(paragraph('Run: ')));
  await from.press('Edit code');
  const field = from.byLabel('Code');
  from.screen.selectText(field, 0, sql.length);
  from.screen.copy(field);
  await from.settle();
  await to.into('Run: ');
  await to.paste(from.screen.clipboard.at(-1));
  await to.key('Escape');
  assert.deepEqual(to.doc().blocks[0].runs, [{ text: 'Run: ' + sql }]);
});
