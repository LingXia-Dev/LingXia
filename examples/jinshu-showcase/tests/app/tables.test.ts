import { expect, test, type Fixture } from '@lingxia/test';
import { inTable, openFile } from './editor';

test.configure({ app: 'jinshu-showcase', timeout: 120_000, pageHealth: { blank: false, frameGap: false } });

const table = (...rows: string[]) => `表格前\n\n${rows.join('\n')}\n\n表格后\n`;
const TABLE = table('| 周次 | 主题 |', '| --- | --- |', '| 3 | 极限 |', '| 4 | 连续 |');

test('cells are filled one after another by Tab, and only their rows change in the file', async t => {
  const doc = await openFile(t, TABLE);
  await inTable(t, /编辑第 1 行第 2 列/);
  await doc.place('end');
  await doc.type('改');
  await doc.key('Tab');
  await expect.poll(() => doc.field.inputValue()).toBe('4');
  await doc.place('end');
  await doc.type('周');
  await doc.done();
  await doc.is(table('| 周次 | 主题 |', '| --- | --- |', '| 3 | 极限改 |', '| 4周 | 连续 |'));
});

test('Enter in the last row adds a row, the caret in it', async t => {
  const doc = await openFile(t, TABLE);
  await inTable(t, /编辑第 2 行第 1 列/);
  await doc.key('Enter');
  await doc.type('新');
  await doc.done();
  await doc.is(table('| 周次 | 主题 |', '| --- | --- |', '| 3 | 极限 |', '| 4 | 连续 |', '| 新 |  |'));
});

test('a row picked by its handle is added to, moved and deleted, one undo each', async t => {
  const doc = await openFile(t, TABLE);
  for (const [name, rows] of [
    ['在上方插入', ['|  |  |', '| 3 | 极限 |', '| 4 | 连续 |']],
    ['在下方插入', ['| 3 | 极限 |', '|  |  |', '| 4 | 连续 |']],
    ['下移', ['| 4 | 连续 |', '| 3 | 极限 |']],
    ['删除行', ['| 4 | 连续 |']],
  ] as const) {
    await t.step(name, async () => {
      await inTable(t, /选中第 1 行/);
      await doc.press(name);
      await doc.is(table('| 周次 | 主题 |', '| --- | --- |', ...rows));
      await doc.press('撤销');
      await doc.is(TABLE);
    });
  }
});

test('a column picked by its handle moves, is aligned and deleted, one undo each', async t => {
  const doc = await openFile(t, TABLE);
  for (const [name, want] of [
    ['左移', /\| 主题 \| 周次 \|\n.*\n\| 极限 \| 3 \|\n\| 连续 \| 4 \|/],
    ['居中', /\| 周次 \| 主题 \|\n\|[^|]*\| *:-+: *\|/],
    ['删除列', /表格前\n\n\| 周次 \|\n\| *-+ *\|\n\| 3 \|\n\| 4 \|\n\n表格后/],
  ] as const) {
    await t.step(name, async () => {
      await inTable(t, /选中第 2 列/);
      await doc.press(name);
      await expect.poll(doc.text, { timeout: 12_000 }).toMatch(want);
      await doc.press('撤销');
      await doc.is(TABLE);
    });
  }
});

test('a table is put in from the toolbar, and written in at once', async t => {
  const doc = await openFile(t, '表格前\n');
  await doc.edit('表格前', 'end');
  await doc.press('插入表格');
  // A mouse picks the size and puts it in at once; a finger picks, then confirms.
  await t.app.view.getByRole('button', { name: /^(插入|选择) 3 行 2 列/ }).first().click();
  const confirm = t.app.view.getByRole('dialog').getByRole('button', { name: /^插入$/ });
  if (await confirm.count()) await confirm.click();
  await doc.field.waitFor();
  await doc.type('甲');
  await doc.done();
  // What a new table's first header says is the editor's own; the rest is empty.
  const lines = await t.waitFor(async () => (await doc.text()).split('\n'), { timeout: 12_000, until: all => all.some(line => line.includes('甲')) });
  expect(lines).toHaveLength(7);
  expect(lines[0]).toBe('表格前');
  expect(lines[2]).toMatch(/^\| [^|甲]*甲[^|甲]* \| [^|甲]* \|$/);
  expect(lines[3]).toBe('| --- | --- |');
  expect(lines.slice(4).join('').replace(/[| ]/g, '')).toBe('');
});
