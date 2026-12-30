import assert from 'node:assert/strict';
import { test } from 'node:test';
import { plainBlocks, pastedTextToBlocks } from './pastedText.ts';
import { visibleText, wordsMissing, writtenText } from './pastedWords.ts';
import { documentToMarkdown, markdownToBlocks, markdownToDocument } from './index.ts';

/** Each block as a line: its type, then its text with breaks as `⏎` and math between dollars. */
const words = runs => runs.map(r => ('break' in r ? '⏎' : 'math' in r ? `$${r.math}$` : r.bold ? `**${r.text}**` : r.link ? `<${r.link}>` : r.text)).join('');
const seen = blocks =>
  blocks.map(b => {
    if (b.type === 'list') return `${b.style}: ${b.items.map(item => (item.checked ? '[x]' : '') + words(item.runs)).join(' / ')}`;
    if (b.type === 'code') return `code ${b.language}: ${b.code}`;
    if (b.type === 'math') return `math: ${b.latex}`;
    if (b.type === 'table') return `table: ${b.rows.map(row => row.cells.map(cell => words(cell.runs)).join('|')).join(' / ')}`;
    return b.type === 'paragraph' ? words(b.runs) : `${b.type}: ${words(b.runs ?? [])}`;
  });

test('pasted text keeps every line break and indent unless it is clearly Markdown', () => {
  const cases = [
    ['a letter', 'Dear Ann,\nthanks for the note.\n\nBest,\nBob\n12 Main St', ['Dear Ann,⏎thanks for the note.', 'Best,⏎Bob⏎12 Main St']],
    ['a chat', '张三：你好\n李四：在吗\n\n张三：明天见', ['张三：你好⏎李四：在吗', '张三：明天见']],
    ['code', 'def f(**kw):\n    return 1\n\n\nx = a[i](b) * 2', ['def f(**kw):⏎    return 1', 'x = a[i](b) * 2']],
    ['a script with comments', '# install\nnpm ci\n\n# run\nnpm start', ['# install⏎npm ci', '# run⏎npm start']],
    ['a signature line and stars', 'Total: 2 * 3 * 4\n-----\nsnake_case_name', ['Total: 2 * 3 * 4⏎-----⏎snake_case_name']],
    ['an address', 'See https://x.example/a_b_c.\nBye', ['See <https://x.example/a_b_c>.⏎Bye']],
  ];
  for (const [name, text, expected] of cases) assert.deepEqual(seen(pastedTextToBlocks(text)), expected, name);
});

test('pasted Markdown is read as it, lines filled to a width joined and short ones kept', () => {
  const wrapped = 'The harbor opened in 1932 and closed soon after the war,\nwhen the last of the boats had **left** for the north and\nnobody came back.';
  const cases = [
    ['headings and wrapped lines', `# Harbor\n\n${wrapped}\n\n- one that is long enough to be wrapped at the width of\n  the others\n- two`, ['heading: Harbor', wrapped.replaceAll('\n', ' '), 'bullet: one that is long enough to be wrapped at the width of the others / two']],
    ['wrapped lines in Chinese', `## 港口\n\n${'港口在战前开放供渔船停靠使用'.repeat(3)}\n${'战后随着最后一批船离开而关闭'.repeat(3)}\n北方。`, ['heading: 港口', `${'港口在战前开放供渔船停靠使用'.repeat(3)}${'战后随着最后一批船离开而关闭'.repeat(3)}北方。`]],
    ['a list in a letter', 'Please bring:\n- milk\n- eggs\n\nBest,\nBob', ['Please bring:', 'bullet: milk / eggs', 'Best,⏎Bob']],
    ['titles with space below them', '# One\n\nBody\n\n# Two\n\nEnd', ['heading: One', 'Body', 'heading: Two', 'End']],
    ['tasks', '- [x] a\n- [ ] b', ['task: [x]a / b']],
    ['a formula beside a price', '# Sum\n\nso $x+5$ is **$5**', ['heading: Sum', 'so $x+5$ is **$5**']],
    ['a table', 'a | b\n--|--\n1 | 2', ['table: a|b / 1|2']],
    ['code between fences', '```sh\n# not a heading\nnpm ci\n```', ['code sh: # not a heading\nnpm ci']],
    ['front matter', '---\ntitle: Harbor\ntags: [a]\n---\n\n# Harbor', ['code yaml: title: Harbor\ntags: [a]', 'heading: Harbor']],
  ];
  for (const [name, text, expected] of cases) assert.deepEqual(seen(pastedTextToBlocks(text)), expected, name);
  assert.deepEqual(seen(plainBlocks('# Title\n- **a**\n\nEnd')), ['# Title⏎- **a**', 'End'], 'as plain text');
});

test('math in LaTeX\'s own delimiters is math in Markdown; code and escaped brackets stay', () => {
  const cases = [
    ['so \\(x^2\\) and \\( n \\) are', ['so $x^2$ and $n$ are']],
    ['Then\n\\[\n\\frac{1}{2}\n\\]\nholds', ['Then', 'math: \\frac{1}{2}', 'holds']],
    ['as \\[a = b\\] here', ['as $a = b$ here']],
    ['`\\(x^2\\)`\n\n```\n\\(x^2\\)\n```', ['\\(x^2\\)', 'code text: \\(x^2\\)']],
    ['a \\(see below\\) \\[1\\]', ['a (see below) [1]']],
  ];
  for (const [text, expected] of cases) assert.deepEqual(seen(markdownToBlocks(text)), expected);
});

test('names and captions belong to a paste, and a file keeps its own spelling', () => {
  for (const [text, expected] of [
    ['~~~js:log.js\nrun\n~~~', { filename: 'log.js' }],
    ['~~~filename="Sea chart"\nrun\n~~~', { filename: 'Sea chart' }],
    ['![](chart.png "Sea chart")', { caption: [{ text: 'Sea chart' }] }],
  ]) {
    const [block] = pastedTextToBlocks(text);
    for (const [name, value] of Object.entries(expected)) assert.deepEqual(block[name], value);
    const file = text.replaceAll('\n', '\r\n') + '\r\n';
    const { doc, original } = markdownToDocument(file);
    assert.equal(documentToMarkdown(doc, { original }).text, file);
  }
});

// Read over from each opening, one of these would take most of an hour; there is no limit here but that of the run.
test('what is pasted is read once, however many tags, quotes and comments in it never end', () => {
  const [times, long] = [150_000, 'x'.repeat(300_000)];
  for (const part of ["<a href='", '<a b="', '<br ', '<!--', '<![CDATA[', '<pre ', '<!--[if !supportLists]-->', ' ']) {
    assert.ok(visibleText(`<p>first</p>${part.repeat(times)}`).startsWith('first'), part);
  }
  assert.equal(writtenText('!['.repeat(times)), '!['.repeat(times));
  assert.deepEqual(wordsMissing(`${long} ${']('.repeat(times)} end`, long), ['end']);
});

test('a tag ends at the first bracket outside quotes, and one that never ends is text', () => {
  assert.equal(visibleText('<p title="a > b">one</p><p title=\'"\'>two</p>'), 'one\ntwo');
  assert.equal(visibleText('<p>1 < 2</p><p title="open>three</p>'), '1 < 2\n<p title="open>three');
  assert.equal(visibleText('<p>a<!-- <b hidden> -->b<!-- c</p>'), 'ab');
});
