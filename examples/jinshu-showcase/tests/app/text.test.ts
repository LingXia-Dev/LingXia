import { expect, test } from '@lingxia/test';
import { openFile } from './editor';

test.configure({ app: 'jinshu-showcase', timeout: 90_000, pageHealth: { blank: false, frameGap: false } });

const TWO = '第一段文字\n\n第二段文字\n';

test('words typed are in the file before the field is closed', async t => {
  const doc = await openFile(t, TWO);
  await doc.edit('第一段文字', 'end');
  await doc.type('，你好 world 😀');
  await doc.is('第一段文字，你好 world 😀\n\n第二段文字\n');
});

test('Enter divides a paragraph, Backspace at its start joins it again', async t => {
  const doc = await openFile(t, TWO);
  await doc.edit('第一段文字', 'end');
  await doc.key('Enter');
  await doc.type('新的一段');
  await doc.is('第一段文字\n\n新的一段\n\n第二段文字\n');
  await doc.edit('第二段文字', 'start');
  await doc.key('Backspace');
  await doc.is('第一段文字\n\n新的一段第二段文字\n');
  await doc.press('撤销');
  await doc.is('第一段文字\n\n新的一段\n\n第二段文字\n');
});

test('undo and redo step through edits of several paragraphs, to the first byte', async t => {
  const doc = await openFile(t, TWO);
  await doc.edit('第一段文字', 'end');
  await doc.type('甲');
  await doc.done();
  await doc.edit('第二段文字', 'end');
  await doc.type('乙');
  await doc.done();
  await doc.is('第一段文字甲\n\n第二段文字乙\n');
  await doc.press('撤销');
  await doc.press('撤销');
  await doc.is(TWO);
  await doc.press('重做');
  await doc.press('重做');
  await doc.is('第一段文字甲\n\n第二段文字乙\n');
});

test('the line after the last block writes on; left empty it adds nothing', async t => {
  const doc = await openFile(t, TWO);
  const paragraphs = t.app.view.getByRole('button', { name: /^编辑正文/ });
  await doc.writeOn();
  await doc.done();
  await expect(paragraphs).toHaveCount(2);
  await doc.writeOn();
  await doc.type('最后一行');
  await doc.key('Enter');
  await doc.type('再一行');
  await doc.done();
  await doc.is(`${TWO}\n最后一行\n\n再一行\n`);
});

test('what is typed at the start of a line makes the block', async t => {
  const doc = await openFile(t, '开头\n');
  let want = '开头\n';
  for (const [typed, written] of [['# ', '# 字'], ['- ', '- 字'], ['## ', '## 字'], ['1. ', '1. 字'], ['### ', '### 字'], ['[] ', '- [ ] 字'], ['> ', '> 字']] as const) {
    await doc.writeOn();
    await doc.rule(typed);
    await doc.type('字');
    await doc.done();
    want += `\n${written}\n`;
    await doc.is(want);
  }
});

test('each mark of the toolbar marks the word picked, and undo takes it off', async t => {
  const words = 'one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen twenty';
  const doc = await openFile(t, `${words}\n`);
  for (const [name, open, close] of [['粗体', '**', '**'], ['斜体', '*', '*'], ['删除线', '~~', '~~'], ['行内代码', '`', '`']] as const) {
    await t.step(name, async () => {
      await doc.edit('one two');
      const [start, end] = await doc.pickWord();
      await doc.press(name);
      await doc.done();
      await doc.is(`${words.slice(0, start)}${open}${words.slice(start, end)}${close}${words.slice(end)}\n`);
      await doc.press('撤销');
      await doc.is(`${words}\n`);
    });
  }
});

test('a paragraph becomes a heading from the toolbar, and typing goes on in it', async t => {
  const doc = await openFile(t, TWO);
  await doc.edit('第一段文字', 'end');
  await doc.press('正文');
  await doc.item('标题 2');
  await doc.type('接着写');
  await doc.is('## 第一段文字接着写\n\n第二段文字\n');
  expect(await doc.field.count()).toBe(1);
});

test('a link is put on the words picked, and a dangerous address is refused', async t => {
  const words = 'one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen twenty';
  const doc = await openFile(t, `${words}\n`);
  await doc.edit('one two');
  const [start, end] = await doc.pickWord();
  await doc.press('链接');
  const address = t.app.view.css('[aria-label="链接地址"]').first();
  await address.fill('javascript:alert(1)');
  await doc.press(/^(插入|更新)$/);
  await expect(t.app.view.css('[role="alert"]').filter({ hasText: '链接不能打开' })).toHaveCount(1);
  await doc.is(`${words}\n`);
  await address.fill('https://example.com/a');
  await doc.press(/^(插入|更新)$/);
  await doc.done();
  await doc.is(`${words.slice(0, start)}[${words.slice(start, end)}](https://example.com/a)${words.slice(end)}\n`);
});

test('a formula goes into a line of text at the caret', async t => {
  const doc = await openFile(t, '第一段文字\n');
  await doc.edit('第一段文字', 'end');
  await doc.press('公式');
  await t.app.view.css('[aria-label="LaTeX 公式"]').first().fill('a+b');
  await doc.press('行内');
  await expect.poll(doc.text, { timeout: 12_000 }).toMatch(/^第一段文字 ?\$a\+b\$ ?\n$/);
  expect(await doc.field.count()).toBe(1);
});
