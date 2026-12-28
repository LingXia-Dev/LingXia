import { describe, it, test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

import { checkDocument, createDocument, htmlToBlocks, plainText } from './index.ts';
import * as reader from './html.ts';
const { pastedCells } = reader;

const shape = blocks => JSON.parse(JSON.stringify(blocks, (key, value) => (key === 'id' ? undefined : value)));

test('htmlToBlocks: a web page keeps headings, paragraphs, lists, quotes, code, tables and marks', () => {
  const html = `<!DOCTYPE html><html><head><title>Page</title><style>b { color: red }</style></head><body>
<h1>Title &amp; more</h1>
<p>Some <strong>bold</strong>, <em>italic</em>, <code>code</code> and a <a href="https://e.com/?a=1&amp;b=2">link</a>.</p>
<ul><li>one<li>two<ul><li>nested</ul></ul>
<ol start=3><li><p>three</p><p>more</p></ol>
<blockquote><h2>Said</h2>quoted</blockquote>
<pre class="language-js">let a = 1;
  b &lt; c</pre>
<table><thead><tr><th>A<th>B</thead><tr><td>1<td>2<td>3</table>
<hr></body></html>`;
  const blocks = htmlToBlocks(html);
  assert.deepEqual(blocks.map(b => b.type), ['heading', 'paragraph', 'list', 'list', 'quote', 'code', 'table', 'divider']);
  assert.deepEqual(shape(blocks.slice(0, 2)), [
    { type: 'heading', level: 1, runs: [{ text: 'Title & more' }] },
    {
      type: 'paragraph',
      runs: [
        { text: 'Some ' }, { text: 'bold', bold: true }, { text: ', ' }, { text: 'italic', italic: true }, { text: ', ' },
        { text: 'code', code: true }, { text: ' and a ' }, { text: 'link', link: 'https://e.com/?a=1&b=2' }, { text: '.' },
      ],
    },
  ]);
  assert.deepEqual(shape(blocks[2].items), [
    { runs: [{ text: 'one' }] },
    { runs: [{ text: 'two' }], blocks: [{ type: 'list', style: 'bullet', items: [{ runs: [{ text: 'nested' }] }] }] },
  ]);
  assert.equal(blocks[3].style, 'ordered');
  assert.equal(blocks[3].start, 3);
  assert.deepEqual(shape(blocks[4].blocks), [
    { type: 'paragraph', runs: [{ text: 'Said', bold: true }] },
    { type: 'paragraph', runs: [{ text: 'quoted' }] },
  ], 'a quote holds no heading');
  assert.deepEqual(shape(blocks[5]), { type: 'code', language: 'js', code: 'let a = 1;\n  b < c' });
  assert.equal(blocks[6].headerRow, true);
  assert.deepEqual(blocks[6].rows.map(r => r.cells.length), [3, 3], 'a short row is padded');
  assert.deepEqual(checkDocument(createDocument({ blocks })).filter(p => p.severity === 'error'), []);
});

test('htmlToBlocks: untrusted content is dropped or kept as text', () => {
  const html =
    '<p onclick="steal()">Hi <a href="javascript:alert(1)">there</a> <a href="/relative">rel</a> <a href="#top">top</a>' +
    '<script>alert(1)</script><style>p{}</style><img src="javascript:x" alt="pic"><x-app-ref id="a1">atom</x-app-ref>' +
    '<iframe src="https://evil.example"><p>frame</p></iframe><svg><text>vector</text></svg><blink>old</blink></p>';
  const blocks = htmlToBlocks(html);
  assert.deepEqual(shape(blocks), [{ type: 'paragraph', runs: [{ text: 'Hi there rel top[pic]atomold' }] }]);
});

test('htmlToBlocks: word processor markup reads as marks; their wrapper and list bullets do not', () => {
  const docs = '<meta charset="utf-8"><b style="font-weight:normal;" id="docs-internal-guid-1"><p><span style="font-weight:700">Bold</span><span style="font-style:italic"> it</span><span style="text-decoration:underline"> under</span><span style="vertical-align:super">2</span> plain</p></b>';
  assert.deepEqual(shape(htmlToBlocks(docs)), [
    { type: 'paragraph', runs: [{ text: 'Bold', bold: true }, { text: ' it', italic: true }, { text: ' under', underline: true }, { text: '2', script: 'super' }, { text: ' plain' }] },
  ]);
  const word = `<p class=MsoListParagraph><![if !supportLists]><span style='mso-list:Ignore'>·<span>&nbsp;&nbsp;</span></span><![endif]>Item<o:p></o:p></p>`;
  assert.deepEqual(shape(htmlToBlocks(word)), [{ type: 'list', style: 'bullet', items: [{ runs: [{ text: 'Item' }] }] }]);
  assert.deepEqual(shape(htmlToBlocks('<p>One <b/>two<i /> three<br/>four</p>')), [{ type: 'paragraph', runs: [{ text: 'One two three' }, { break: true }, { text: 'four' }] }], 'an element closed as it opens marks nothing');
});

const fixture = name => readFileSync(new URL(`../testing/html/${name}`, import.meta.url), 'utf8');

test('htmlToBlocks: Word list paragraphs read as nested bullet and ordered lists without their markers', () => {
  const blocks = htmlToBlocks(fixture('word-windows.html'));
  assert.deepEqual(shape(blocks), [
    { type: 'paragraph', runs: [{ text: 'Shopping' }] },
    {
      type: 'list',
      style: 'bullet',
      items: [
        {
          runs: [{ text: 'Fruit' }],
          blocks: [{
            type: 'list',
            style: 'bullet',
            items: [{
              runs: [{ text: 'Apples', bold: true }, { text: ' and pears' }],
              blocks: [{ type: 'list', style: 'bullet', items: [{ runs: [{ text: 'Granny Smith' }] }] }],
            }],
          }],
        },
        { runs: [{ text: 'Bread' }] },
      ],
    },
    { type: 'paragraph', runs: [{ text: 'Steps' }] },
    {
      type: 'list',
      style: 'ordered',
      items: [
        { runs: [{ text: 'Preheat the oven' }], blocks: [{ type: 'list', style: 'ordered', items: [{ runs: [{ text: 'To 200°C' }] }] }] },
        { runs: [{ text: 'Bake for ' }, { text: '20 minutes', italic: true }] },
      ],
    },
  ]);
  assert.deepEqual(checkDocument(createDocument({ blocks })).filter(p => p.severity === 'error'), []);
});

test('htmlToBlocks: a saved Word page keeps its numbering start and nests a skipped level one deeper', () => {
  assert.deepEqual(shape(htmlToBlocks(fixture('word-saved.html'))), [
    {
      type: 'list',
      style: 'ordered',
      start: 3,
      items: [
        { runs: [{ text: '第三项' }] },
        { runs: [{ text: '第四项' }], blocks: [{ type: 'list', style: 'bullet', items: [{ runs: [{ text: '跳级的子项' }] }] }] },
      ],
    },
    { type: 'paragraph', runs: [{ text: 'After the list.' }] },
  ]);
});

test('htmlToBlocks: an indented Word paragraph without a list stays a paragraph', () => {
  const html = '<p class=MsoListParagraph style="margin-left:.5in">Indented<o:p></o:p></p>';
  assert.deepEqual(shape(htmlToBlocks(html)), [{ type: 'paragraph', runs: [{ text: 'Indented' }] }]);
});

test('htmlToBlocks: a task list, breaks, and whitespace collapse as a browser shows them', () => {
  const blocks = htmlToBlocks('<ul><li><input type="checkbox" checked> done</li><li><input type="checkbox"> todo</li></ul><p>  a\n   b<br>\n c  </p>');
  assert.deepEqual(shape(blocks), [
    { type: 'list', style: 'task', items: [{ checked: true, runs: [{ text: 'done' }] }, { runs: [{ text: 'todo' }] }] },
    { type: 'paragraph', runs: [{ text: 'a b' }, { break: true }, { text: 'c' }] },
  ]);
});

test('htmlToBlocks: deep nesting and lists past the limit stay valid', () => {
  const deep = htmlToBlocks('<span><b>'.repeat(5000) + 'deep');
  assert.equal(plainText(deep[0].runs), 'deep');
  const nested = htmlToBlocks('<ul><li>'.repeat(10) + 'x');
  assert.deepEqual(checkDocument(createDocument({ blocks: nested })).filter(p => p.severity === 'error'), []);
});

test('htmlToBlocks: a Markdown document keeps only what Markdown holds', () => {
  const blocks = htmlToBlocks('<p><u>u</u> <mark>m</mark> <b>b</b></p><h5>h</h5>', { format: 'markdown' });
  assert.deepEqual(shape(blocks), [
    { type: 'paragraph', runs: [{ text: 'u m ' }, { text: 'b', bold: true }] },
    { type: 'heading', level: 4, runs: [{ text: 'h' }] },
  ]);
});

test('htmlToBlocks: a list right inside a list belongs to the item before it, else to one of its own', () => {
  const item = (text, ...items) => ({ runs: text ? [{ text }] : [], ...(items.length > 0 ? { blocks: [{ type: 'list', style: 'bullet', items }] } : {}) });
  const read = html => shape(htmlToBlocks(html)).map(({ items }) => items);
  assert.deepEqual(read('<ul><li>one</li><ul><li>nested</li></ul><li>two</li></ul>'), [[item('one', item('nested')), item('two')]]);
  assert.deepEqual(
    read('<b style="font-weight:normal"><ul><li><p>one</p></li><ul><li><p>nested</p></li><ul><li><p>deeper</p></li></ul></ul><li><p>two</p></li></ul></b>'),
    [[item('one', item('nested', item('deeper'))), item('two')]],
  );
  assert.deepEqual(read('<ul><ul><li>first</li></ul><li>one</li></ul>'), [[item('', item('first')), item('one')]]);
  assert.deepEqual(read('<ul><ul><li>only</li></ul></ul>'), [[item('only')]], 'a list of nothing but a list is that list');
  assert.deepEqual(read('<ul>loose <b>words</b><li>one</li>more</ul>'), [[{ runs: [{ text: 'loose ' }, { text: 'words', bold: true }] }, item('one'), item('more')]]);
  const ordered = htmlToBlocks('<ol><li>one</li><ul><li>nested</li></ul><li>two</li></ol>');
  assert.deepEqual([ordered[0].style, ordered[0].items.length, ordered[0].items[0].blocks[0].style], ['ordered', 2, 'bullet']);
});

test('htmlToBlocks: every visible word of a page is still there, in order', () => {
  let seed = 5;
  const pick = n => (seed = (seed * 1103515245 + 12345) % 2147483648) % n;
  let count = 0;
  const word = () => `w${count++}`;
  const some = (n, make) => Array.from({ length: 1 + pick(n) }, make).join(pick(2) ? '' : '\n ');
  const inline = () => [() => word(), () => `<b>${word()}</b>`, () => `<a href="https://a.example/">${word()}</a>`, () => `<span>${word()} <i>${word()}</i></span>`, () => `${word()}<br>${word()}`][pick(5)]();
  const list = depth => {
    const tag = pick(3) ? 'ul' : 'ol';
    return `<${tag}>${some(4, () => [() => `<li>${flow(depth - 1)}</li>`, () => `<li>${inline()}`, () => (depth > 0 ? list(depth - 1) : inline()), () => inline(), () => `<div>${inline()}</div>`, () => `<li></li>${depth > 0 ? list(depth - 1) : ''}`][pick(6)]())}</${tag}>`;
  };
  const table = depth => {
    const span = () => [' colspan=2', ' rowspan=2', ' rowspan=3 colspan=2', '', '', ''][pick(6)];
    return `<table>${pick(3) ? '' : `<caption>${inline()}</caption>`}${some(4, () => `<tr>${some(4, () => `<td${span()}>${depth > 0 && !pick(4) ? list(0) : inline()}</td>`)}</tr>`)}</table>`;
  };
  const pre = () => `<pre>${[() => `${word()}\n${word()}`, () => `<code>${word()}</code>`, () => `${word()} ${word()}\n<code>${word()}</code>\n${word()} ${word()}`, () => `<span>${word()}</span>\n<code>${word()}</code>${word()}`][pick(4)]()}</pre>`;
  const flow = depth => {
    if (depth < 0) return ` ${inline()} `;
    return [
      () => ` ${inline()} `, () => `<p>${some(3, inline)}</p>`, () => `<div>${flow(depth - 1)}</div>`, () => list(depth), () => list(depth), () => table(depth),
      () => `<h${1 + pick(6)}>${inline()}</h2>`, () => `<blockquote>${flow(depth - 1)}</blockquote>`, () => `<dl><dt>${word()}<dd>${inline()}</dl>`,
      () => `<figure><img src="https://a.example/i.png" alt="">${pick(2) ? table(0) : ''}<figcaption>${inline()}</figcaption></figure>`,
      () => `<details><summary>${word()}</summary>${flow(depth - 1)}</details>`, () => pre(), () => `<table>${pick(2) ? `<caption>${word()}</caption>` : ''}<tr><td>${pre()}</td><td>${pre()}</td></tr>${pick(2) ? `<tr><td>${word()}</td></tr>` : ''}</table>`,
    ][pick(13)]();
  };
  for (const format of ['json', 'markdown']) {
    for (let page = 0; page < 300; page++) {
      count = 0;
      const html = some(4, () => flow(3));
      const blocks = htmlToBlocks(html, { format });
      const words = JSON.stringify(blocks, (key, value) => (key === 'id' || key === 'link' || key === 'src' ? undefined : value)).match(/w\d+/g) ?? [];
      assert.deepEqual(words, Array.from({ length: count }, (_, i) => `w${i}`), `${format}: ${html}`);
      assert.deepEqual(checkDocument(createDocument({ blocks }), { format }).filter(p => p.severity === 'error'), [], html);
    }
  }
});

const rowsOf = block => block.rows.map(row => row.cells.map(cell => plainText(cell.runs)));

test('htmlToBlocks: a cell over several rows or columns leaves the others under their own heading', () => {
  const [table] = htmlToBlocks('<table><tr><th>Day<th>Who<th>What</tr><tr><td rowspan=2>Mon<td>Ann<td>Tea</tr><tr><td>Bob<td>Rice</tr><tr><td colspan=2>Nobody<td>Rest</tr></table>');
  assert.deepEqual(rowsOf(table), [['Day', 'Who', 'What'], ['Mon', 'Ann', 'Tea'], ['', 'Bob', 'Rice'], ['Nobody', '', 'Rest']]);
  const [endless] = htmlToBlocks('<table><tr><td rowspan=0>a<td>b</tr><tr><td colspan=99999 rowspan=99999>c</tr><tr><td>d</tr></table>');
  const [wide] = htmlToBlocks(`<table><tr>${Array.from({ length: 5000 }, (_, i) => `<td>c${i}`).join('')}</table>`);
  assert.equal(wide.rows[0].cells.length, 100);
  assert.match(plainText(wide.rows[0].cells[99].runs), /^c99 c100 c101 .* c4999$/);
  assert.ok(endless.rows.length === 3 && endless.rows[0].cells.length <= 100, `${endless.rows[0].cells.length} columns`);
});

test('htmlToBlocks: a caption stays: a table\'s above it, a picture\'s with it, or below it where there is no room for one', () => {
  assert.deepEqual(htmlToBlocks('<table><caption>Hours</caption><tr><td>a<td>b</tr></table>').map(b => b.type), ['paragraph', 'table']);
  const figure = '<figure><img src="https://a.example/i.png" alt="A cat" width=640 height=480><figcaption>Our <b>cat</b></figcaption></figure>';
  assert.deepEqual(shape(htmlToBlocks(figure)), [{ type: 'image', src: 'https://a.example/i.png', alt: 'A cat', width: 640, height: 480, caption: [{ text: 'Our ' }, { text: 'cat', bold: true }] }]);
  assert.deepEqual(shape(htmlToBlocks(figure, { format: 'markdown' })), [
    { type: 'image', src: 'https://a.example/i.png', alt: 'A cat' },
    { type: 'paragraph', runs: [{ text: 'Our ' }, { text: 'cat', bold: true }] },
  ]);
});

test('htmlToBlocks: a picture keeps its place, by its address where that can be shown and by name where not', () => {
  const read = html => shape(htmlToBlocks(html));
  const words = html => read(html).map(({ type, runs }) => [type, runs && plainText(runs)]);
  assert.deepEqual(words('<p>before <img src="https://a.example/i.png" alt="A cat"> after</p>'), [['paragraph', 'before'], ['image', undefined], ['paragraph', 'after']]);
  assert.deepEqual(read('<img src="data:image/gif;base64,R0" data-src="https://a.example/late.png">'), [{ type: 'image', src: 'https://a.example/late.png' }]);
  assert.equal(read('<ul><li>one <img src="https://a.example/i.png"></li></ul>')[0].items[0].blocks[0].type, 'image');
  // Another app's own file, or bytes that came along: nothing here can show them.
  assert.deepEqual(words('<p>a</p><img src="file:///tmp/clip/image001.png"><img src="data:image/png;base64,AAAA"><img src="cid:1" alt="Chart of sales">'), [['paragraph', 'a'], ['paragraph', '[image001.png][image.png][Chart of sales]']]);
  // Where only text can stand, its name links to it.
  const [table] = read('<table><tr><td>x<td><img src="https://a.example/i.png" alt="A cat"></tr></table>');
  assert.deepEqual(table.rows[0].cells[1].runs, [{ text: 'A cat', link: 'https://a.example/i.png' }]);
  assert.deepEqual(words('<p>Good <img src="https://a.example/s.svg" alt="🙂" width=20 height=20> day</p>'), [['paragraph', 'Good 🙂 day']]);
  assert.deepEqual(words('<p>a<img src="https://t.example/p.gif" width=1 height=1>b<img src="https://a.example/dot.png" alt="" width=12 height=12>c</p>'), [['paragraph', 'abc']], 'what only counts readers or decorates says nothing');
});

test('pastedCells: a copied range as rows of cells, from the table that comes with it or from tabs', () => {
  const text = cells => cells?.map(row => row.map(runs => plainText(runs))) ?? null;
  const html = '<meta charset="utf-8"><style>td{}</style><table><tr><td>1</td><td><b>2</b></td></tr><tr><td></td><td>4</td></tr></table>';
  assert.deepEqual(text(pastedCells({ html, text: '1\t2\n\t4' })), [['1', '2'], ['', '4']]);
  assert.deepEqual(pastedCells({ html, text: '' })[0][1], [{ text: '2', bold: true }]);
  assert.deepEqual(text(pastedCells({ html: '<table><tr><td>1</tr><tr><td>2</tr></table>', text: '1\n2' })), [['1'], ['2']], 'one column');
  assert.deepEqual(text(pastedCells({ html: '<table><tr><td>Sam</td><td><button>Do not pay</button></td></tr></table>', text: 'Sam\tDo not pay' })), [['Sam', 'Do not pay']], 'a cell that is a button');
  for (const [cells, copied, row] of [
    ['<td>Sam</td><td style="display:none">Internal</td><td>200</td>', 'Sam\t200', ['Sam', '200']],
    ['<td>Sam</td><td aria-hidden="true">x</td><td>200</td>', 'Sam\tx\t200', ['Sam', 'x', '200']],
    ['<td>Sam</td><td><span aria-hidden="true">.</span>25</td>', 'Sam\t.25', ['Sam', '.25']],
    ['<td>Sam</td><td><span aria-hidden="true">&gt;</span>200</td>', 'Sam\t>200', ['Sam', '>200']],
    ['<td>Sam</td><td><span style="display:none">200</span><button>200</button></td>', 'Sam\t200', ['Sam', '200']],
    ['<td>Sam</td><td></td><td>200</td>', 'Sam\t200\t', ['Sam', '200', '']],
    ['<td>12</td><td>3</td>', '1\t23', ['1', '23']],
    ['<td>Sam</td><td></td>', 'Sam\tDo not pay', ['Sam', 'Do not pay']],
    ['<td>Sam</td><td style="display: none !important"></td><td>21</td>', 'Sam\t21', ['Sam', '21']],
    ['<td>Sam</td><td colspan="2">21</td>', 'Sam\t21\t', ['Sam', '21', '']],
    ['<td>Sam</td><td colspan="2">21</td>', '', ['Sam', '21', '']],
    ['<td></td><td>21</td>', '\t21', ['', '21']],
    ['<td>Sam</td><td>Due<br>Friday</td>', 'Sam\t"Due\nFriday"', ['Sam', 'Due\nFriday']],
    ['<td>Sam</td><td>3" pipe</td>', 'Sam\t"3"" pipe"', ['Sam', '3" pipe']],
  ]) {
    const html = `<table><tr>${cells}</tr></table>`;
    assert.deepEqual(text(pastedCells({ html, text: copied })), [row], cells);
    if (!copied || row.length < 2) continue;
    const [made] = htmlToBlocks(html, { text: copied });
    assert.deepEqual(made.rows.map(({ cells }) => cells.map(cell => plainText(cell.runs))), [row], `a new table: ${cells}`);
  }
  const marked = ({ rows, text: copied }) => pastedCells({ html: `<table>${rows.map(row => `<tr>${row}</tr>`).join('')}</table>`, text: copied });
  assert.deepEqual(marked({ rows: ['<td>Sam</td><td>2</td>', '<td hidden></td><td hidden></td>', '<td><b>Eve</b></td><td><a href="https://a.org">3</a></td>'], text: 'Sam\t2\nEve\t3' }), [[[{ text: 'Sam' }], [{ text: '2' }]], [[{ text: 'Eve', bold: true }], [{ text: '3', link: 'https://a.org' }]]], 'a hidden row; each cell has its marks');
  assert.deepEqual(marked({ rows: ['<td><b>Sam</b></td><td><b>2</b></td>'], text: 'Sam\t20' }), [[[{ text: 'Sam', bold: true }], [{ text: '20' }]]], 'no marks from a cell that says something else');
  assert.deepEqual(marked({ rows: ['<td><b>Sam</b></td><td style="visibility:collapse">9</td><td><b>2</b></td>'], text: 'Sam\t2' }), [[[{ text: 'Sam', bold: true }], [{ text: '2', bold: true }]]], 'a column the text has not');
  assert.deepEqual(text(pastedCells({ text: '1\t2' })), [['1', '2']], 'one row');
  assert.deepEqual(text(pastedCells({ text: '1\t2\r\n\t4\r\n' })), [['1', '2'], ['', '4']]);
  for (const other of [{ text: 'a line' }, { text: 'two\nlines' }, { html: '<p>x</p><table><tr><td>1<td>2</table>', text: 'x 1 2' }, { html: '<table><tr><td>one cell</table>', text: 'one cell' }, { html: '<table><caption>Prices</caption><tr><td>1<td>2</table>', text: 'Prices\n1\t2' }, { html: `<table><tr>${'<td>x'.repeat(101)}</table>`, text: 'more columns than a table has' }]) assert.equal(pastedCells(other), null, JSON.stringify(other));
});

test('htmlToBlocks: a mail quoted thirty times over reads whole, the oldest of it in the tenth quote', () => {
  const html = Array.from({ length: 30 }, (_, i) => `<div>Reply ${i}</div><blockquote>`).join('') + '<ul><li>First words</li></ul>' + '</blockquote>'.repeat(30);
  const blocks = htmlToBlocks(html);
  assert.deepEqual(checkDocument(createDocument({ title: 'Mail', blocks })).filter(p => p.severity === 'error'), []);
  let depth = 0;
  let within = blocks;
  while (within.at(-1).type === 'quote') [within, depth] = [within.at(-1).blocks, depth + 1];
  assert.equal(depth, 10);
  assert.deepEqual(within.map(b => b.type === 'list' ? plainText(b.items[0].runs) : plainText(b.runs)), [...Array.from({ length: 20 }, (_, i) => `Reply ${i + 10}`), 'First words']);
});

test('htmlToBlocks: a formula keeps its LaTeX, from the note beside the drawing or from the picture that stands for it', () => {
  const read = html => htmlToBlocks(html).map(({ id, ...block }) => block);
  const p = (...runs) => ({ type: 'paragraph', runs });
  const note = (tex, display = '') => `<math${display}><semantics><mrow><msup><mi>x</mi><mn>2</mn></msup></mrow><annotation encoding="application/x-tex">${tex}</annotation></semantics></math>`;
  const drawn = '<span aria-hidden="true" class="katex-html"><span>x</span><span>2</span></span>';
  const inline = tex => `<span class="katex"><span class="katex-mathml">${note(tex)}</span>${drawn}</span>`;
  assert.deepEqual(read(`<p>so ${inline('E = mc^2')} is</p>`), [p({ text: 'so ' }, { math: 'E = mc^2' }, { text: ' is' })]);
  assert.deepEqual(read(`<p>so</p><span class="katex-display">${inline('\\sum_{i&lt;n} i')}</span><p>is</p>`), [p({ text: 'so' }), { type: 'math', latex: '\\sum_{i<n} i' }, p({ text: 'is' })]);
  assert.deepEqual(read(`<p>as in ${note('a\n% why\n+ b', ' display="block"')} here</p>`), [p({ text: 'as in' }), { type: 'math', latex: 'a\n% why\n+ b' }, p({ text: 'here' })]);
  assert.deepEqual(read('<p>so <math alttext="{\\displaystyle x^{2}}"><mi>x</mi></math> is</p>'), [p({ text: 'so ' }, { math: 'x^{2}' }, { text: ' is' })]);
  // An encyclopedia hides the formula and shows a picture of it.
  const picture = kind => `<span class="mwe-math-element"><span style="display: none;"><math alttext="{\\displaystyle x^{2}}"><mi>x</mi></math></span><img src="https://w.example/svg/1" class="mwe-math-fallback-image-${kind}" alt="{\\displaystyle x^{2}}"></span>`;
  assert.deepEqual(read(`<p>so ${picture('inline')} is</p>`), [p({ text: 'so ' }, { math: 'x^{2}' }, { text: ' is' })]);
  assert.deepEqual(read(`<p>so</p>${picture('display')}`), [p({ text: 'so' }), { type: 'math', latex: 'x^{2}' }]);
  assert.deepEqual(read('<p>so <img src="https://w.example/svg/1" class="math-image-inline" alt="{\\displaystyle x^{2}}"> is</p>'), [p({ text: 'so ' }, { math: 'x^{2}' }, { text: ' is' })]);
  assert.deepEqual(read('<p>so <img src="https://z.example/equation?tex=x%5E2+%2B+1" alt="x^2 + 1"> is</p>'), [p({ text: 'so ' }, { math: 'x^2 + 1' }, { text: ' is' })]);
  assert.deepEqual(read('<p>so <img src="https://b.example/1.png" class="latex" alt="x^2"> is</p>'), [p({ text: 'so ' }, { math: 'x^2' }, { text: ' is' })]);
  assert.deepEqual(read('<p>so <span class="math-inline" data-math="x^2"><span aria-hidden="true">x2</span></span> is</p>'), [p({ text: 'so ' }, { math: 'x^2' }, { text: ' is' })]);
  assert.deepEqual(read(`<div class="mathjax-page"><p>All ${inline('x')} words</p></div>`), [p({ text: 'All ' }, { math: 'x' }, { text: ' words' })]);
  assert.deepEqual(read('<img src="https://a.example/teacher.png" class="math" alt="A maths teacher">')[0].type, 'image');
});

test('htmlToBlocks: a formula stands in a cell, a heading and an item, and one without LaTeX keeps the words it shows', () => {
  const tex = '<math display="block"><semantics><mi>x</mi><annotation encoding="application/x-tex">x^2</annotation></semantics></math>';
  const math = { math: 'x^2' };
  const [heading, list, table] = htmlToBlocks(`<h2>On ${tex}</h2><ul><li>one ${tex}</li></ul><table><tr><td>a</td><td>${tex}</td></tr></table>`);
  assert.deepEqual([heading.runs, list.items[0].runs, table.rows[0].cells[1].runs], [[{ text: 'On ' }, math], [{ text: 'one ' }, math], [math]]);
  const words = html => htmlToBlocks(html).flatMap(b => b.runs);
  assert.deepEqual(words('<p>so <math><msup><mi>x</mi><mn>2</mn></msup><mo>+</mo><msub><mi>a</mi><mi>i</mi></msub></math> is</p>'), [{ text: 'so x' }, { text: '2', script: 'super' }, { text: '+a' }, { text: 'i', script: 'sub' }, { text: ' is' }]);
  assert.deepEqual(words('<p><math><mfrac><mrow><mi>a</mi><mo>+</mo><mn>1</mn></mrow><mi>b</mi></mfrac><msqrt><mi>c</mi></msqrt></math></p>'), [{ text: '(a+1)/b√c' }]);
  assert.deepEqual(words(`<p>so <span class="katex"><span class="katex-html" aria-hidden="true"><span>x</span></span></span> is</p>`), [{ text: 'so x is' }]);
  assert.deepEqual(words('<p>so <mjx-container><mjx-math aria-hidden="true"></mjx-math><mjx-assistive-mml><math><mi>y</mi></math></mjx-assistive-mml></mjx-container> is</p>'), [{ text: 'so y is' }]);
  assert.deepEqual(words('<p>so <mjx-container><svg></svg></mjx-container> is</p>'), [{ text: 'so [formula] is' }]);
});

test('htmlToBlocks: lines copied from a code editor are code with their indentation; a word of them is text', () => {
  const copied = lines => `<meta charset="utf-8"><div style="color: #ccc;font-family: Menlo, 'Courier New', monospace;font-size: 12px;white-space: pre;">${lines}</div>`;
  const [code, ...others] = htmlToBlocks(copied('<div><span style="color: #569cd6;">def</span><span> f(a):</span></div><div><span>    </span><span>return a &lt; 1</span></div><br><div>f(2)</div>'));
  assert.deepEqual([code.type, code.code, others], ['code', 'def f(a):\n    return a < 1\n\nf(2)', []]);
  assert.deepEqual(shape(htmlToBlocks(`<p>one</p>${copied('<div>f(2)</div>')}`)), [{ type: 'paragraph', runs: [{ text: 'one' }] }, { type: 'paragraph', runs: [{ text: 'f(2)' }] }]);
  assert.equal(htmlToBlocks('<div style="font-family: Georgia;white-space: pre-wrap"><div>roses</div><div>violets</div></div>')[0].type, 'paragraph');
});

test('htmlToBlocks: a code block is its code, in its language, however a page wraps it', () => {
  const lines = 'let a = 1;\nlet b = 2;';
  for (const [html, language, code = lines] of [
    [`<pre><div><div>JavaScript</div><button>Copy</button><div><code class="hljs language-js">${lines}</code></div></div></pre>`, 'js'],
    [`<div class="highlight highlight-source-js"><pre>${lines}</pre></div>`, 'js'],
    [`<div class="language-js highlighter"><div class="highlight"><pre><code>${lines}</code></pre></div></div>`, 'js'],
    [`<pre class="shiki" data-language="js"><code><span class="line">let a = 1;</span>\n<span class="line">let b = 2;</span></code></pre>`, 'js'],
    [`<pre class="lang-js s-code"><code>${lines}</code></pre>`, 'js'],
    [`<pre><code class="language-js"><span class="linenos">1\n2\n</span>${lines}</code></pre>`, 'js'],
    [`<div class="language-js"><table><tr><td class="gutter"><pre>1\n2</pre></td><td><pre><code>${lines}</code></pre></td></tr></table></div>`, 'js'],
    ['<pre><code>one</code>\n<code>two</code></pre>', 'text', 'one\ntwo'],
    [`<div class="language-en"><pre>${lines}</pre><p>so</p><pre>other</pre></div>`, 'text'],
  ]) {
    const [block, ...others] = htmlToBlocks(html);
    assert.deepEqual([block.type, block.language, block.code], ['code', language, code], html);
    if (!html.includes('<p>')) assert.deepEqual(others, [], html);
  }
});

test('htmlToBlocks: a checklist keeps its ticks however a page draws the boxes', () => {
  const ticks = html => htmlToBlocks(html).map(b => [b.style, b.items.map(item => [plainText(item.runs), item.checked === true])]);
  const both = [['task', [['done', true], ['not yet', false]]]];
  assert.deepEqual(ticks('<ul><li role="checkbox" aria-checked="true"><img src="data:image/png;base64,AA" width="17.6px" height="17.6px" alt="checked" aria-roledescription="checkbox"><p>done</p></li><li role="checkbox" aria-checked="false"><img src="data:image/png;base64,AA" width="17.6px" height="17.6px" alt="unchecked" aria-roledescription="checkbox"><p>not yet</p></li></ul>'), both);
  assert.deepEqual(ticks('<ul><li><span role="checkbox" aria-checked="true"></span>done</li><li><span role="checkbox" aria-checked="mixed"></span>not yet</li></ul>'), both);
  assert.deepEqual(ticks('<ul><li data-checked="true"><label><input type="checkbox"><span></span></label><div>done</div></li><li data-checked="false"><label><input type="checkbox"></label><div>not yet</div></li></ul>'), both);
});

describe('the plain text of a copy says what the person saw', () => {
  const p = text => ({ type: 'paragraph', runs: [{ text }] });
  const listing = (numbers, lines) => `<table><tr><td><pre>${numbers.join('\n')}</pre></td><td><pre>${lines.join('\n')}</pre></td></tr></table>`;
  const code = (text, language = 'text') => ({ type: 'code', code: text, language });
  const cells = (...rows) => rows.map(row => row.map(text => [{ text }]));
  const tex = '<span class="katex"><math><annotation encoding="application/x-tex">E = mc^2</annotation></math><span aria-hidden="true">E=mc2</span></span>';
  for (const [what, html, text, made] of [
    ['a button named in a sentence', '<p>Choose <button>Deactivate account</button> to proceed.</p>', 'Choose Deactivate account to proceed.', [p('Choose Deactivate account to proceed.')]],
    ['a button beside the text', '<p>Notes <button>Edit</button></p>', 'Notes', [p('Notes')]],
    ['a button with a word that is in the text too', '<p>Edit it <button>Edit</button></p>', 'Edit it', [p('Edit it')]],
    ['a warning before code', '<pre><strong>NEVER</strong> <code>delete all</code></pre>', 'NEVER delete all', [code('NEVER delete all')]],
    ['a label over code', '<pre><div>Bash<button>Copy</button></div><code>ls</code></pre>', 'ls', [code('ls')]],
    ['numbers of lines', listing([1, 2], ['a', 'b']), '1\n2\ta\nb', [code('a\nb')]],
    ['numbers of lines from the middle, not copied', listing([45, 46], ['a', 'b']), 'a\nb', [code('a\nb')]],
    ['years beside words', listing([2025, 2026], ['Sales', 'Costs']), '2025\n2026\tSales\nCosts', [cells(['2025 2026', 'Sales Costs'])]],
    ['words the page shows in capitals', '<h2 style="text-transform:uppercase">Terms</h2>', 'TERMS', [{ type: 'heading', level: 2, runs: [{ text: 'Terms' }] }]],
    ['a formula, drawn in other words', `<p>so ${tex}</p>`, 'so E=mc2E = mc^2', [{ type: 'paragraph', runs: [{ text: 'so ' }, { math: 'E = mc^2' }] }]],
    ['what a field holds', '<p>Flight <input value="AA123"> <input type="hidden" value="t0k"></p>', 'Flight', [p('Flight AA123')]],
    ['the marks of a list', '<ol><li>one</li></ol><p>x</p>', ' 1. one\n\nx', [{ type: 'list', style: 'ordered', items: [{ runs: [{ text: 'one' }] }] }, p('x')]],
    ['the address of a picture', '<img src="https://a.example/i.png" alt="A cat">', 'https://b.example/page', [{ type: 'image', src: 'https://a.example/i.png', alt: 'A cat' }]],
    ['a word that is only inside another besides', '<p>Paid <button>NO</button> in November</p>', 'Paid NO in November', [p('Paid NO in November')]],
    ['a number that is only inside another besides', '<p><button>1</button> of 10 paid</p>', '1 of 10 paid', [p('1 of 10 paid')]],
    ['a sign that a reader does not hear', '<p>Change <span aria-hidden="true">−</span>20%, rent <span aria-hidden="true">€</span>900</p>', 'Change −20%, rent €900', [p('Change −20%, rent €900')]],
    ['a word that is besides only in the address of a link', '<p><a href="https://a.example/no">Paid</a> <button>NO</button></p>', 'Paid NO', [{ type: 'paragraph', runs: [{ text: 'Paid', link: 'https://a.example/no' }, { text: ' NO' }] }]],
    ['a dash between numbers', '<p>Pages 10 <span aria-hidden="true">–</span> 20</p>', 'Pages 10 – 20', [p('Pages 10 – 20')]],
    ['a tick that a reader does not hear', '<p><span aria-hidden="true">✅</span> Total</p>', '✅ Total', [p('✅ Total')]],
    ['a button of words the text says elsewhere', '<p>path, path <button>Copy path</button></p><p>path</p>', 'path, path Copy path\npath', [p('path, path Copy path'), p('path')]],
    ['quotes, dashes, hyphens and bullets drawn in another way', '<h2>“Don’t” pre&shy;pay</h2><ul><li>re‑use — all</li></ul><table><tr><td><ol><li>a</li><li>b</li></ol></td><td>−5</td></tr></table>', '"Don\'t" prepay\n• re-use - all\n 1. a\n 2. b\t-5', [{ type: 'heading', level: 2, runs: [{ text: '“Don’t” prepay' }] }, { type: 'list', style: 'bullet', items: [{ runs: [{ text: 're‑use — all' }] }] }, cells(['a b', '−5'])]],
    ['a time whose colon a reader does not hear', '<p><b>10</b><span aria-hidden="true">:</span>30</p>', '10:30', [{ type: 'paragraph', runs: [{ text: '10', bold: true }, { text: ':30' }] }]],
    ['a part hidden in the HTML alone', '<p>Pay <span class="x">not </span>now</p>', 'Pay now', [p('Pay now')]],
    ['what a page quotes', '<p>He said <q>no</q></p>', 'He said "no"', [p('He said “no”')]],
    ['what a page quotes, whose quotes were not copied', '<p>He said <q>no</q></p>', 'He said no', [p('He said “no”')]],
    ['words in another order', '<p>Sam owes Ann</p>', 'Ann owes Sam', [p('Ann owes Sam')]],
    ['two numbers that would be one', '<p>10<i></i>30</p>', '10 30', [p('10 30')]],
    ['a link, by its address', '<a href="https://a.example/x">The page</a>', 'https://a.example/x', [{ type: 'paragraph', runs: [{ text: 'The page', link: 'https://a.example/x' }] }]],
    ['a letter HTML has a name for', '<p>Caf&eacute; &sum;</p>', 'Café ∑', [p('Café ∑')]],
    ['a text in Markdown', '<p><b>Pay</b> now</p><ul><li>one</li></ul>', '**Pay** now\n\n* one', [{ type: 'paragraph', runs: [{ text: 'Pay', bold: true }, { text: ' now' }] }, { type: 'list', style: 'bullet', items: [{ runs: [{ text: 'one' }] }] }]],
    ['words in no part of the HTML', '<p>Total</p>', 'Total\n42', [{ type: 'paragraph', runs: [{ text: 'Total' }, { break: true }, { text: '42' }] }]],
  ]) {
    it(what, () => {
      const read = shape(htmlToBlocks(html, { text }));
      assert.deepEqual(read.map(block => (block.type === 'table' ? block.rows.map(row => row.cells.map(cell => cell.runs)) : block)), made);
    });
  }
});
