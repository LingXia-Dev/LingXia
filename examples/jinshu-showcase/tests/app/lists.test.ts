import { expect, test } from '@lingxia/test';
import { isPhone, openFile } from './editor';

test.configure({ app: 'jinshu-showcase', timeout: 90_000, pageHealth: { blank: false, frameGap: false } });

const LIST = '- 甲\n- 乙\n- 丙\n';

test('Enter adds an item, on an empty one it leaves the list', async t => {
  const doc = await openFile(t, LIST);
  await doc.edit('丙', 'end');
  await doc.key('Enter');
  await doc.type('丁');
  await doc.is('- 甲\n- 乙\n- 丙\n- 丁\n');
  await doc.key('Enter', 'Enter');
  await doc.type('出来');
  await doc.done();
  await doc.is('- 甲\n- 乙\n- 丙\n- 丁\n\n出来\n');
});

test('an item goes under the one above and back, by Tab and by the buttons of a phone', async t => {
  const doc = await openFile(t, LIST);
  await doc.edit('乙');
  await doc.key('Tab');
  await doc.is('- 甲\n  - 乙\n- 丙\n');
  await doc.key('Shift+Tab');
  await doc.is(LIST);
  if (!(await isPhone(t))) return;
  await doc.press('增加缩进');
  await doc.is('- 甲\n  - 乙\n- 丙\n');
  await doc.press('减少缩进');
  await doc.is(LIST);
});

test('an item moves, is copied and deleted from its menu', async t => {
  const doc = await openFile(t, LIST);
  await doc.edit('乙');
  await doc.menu('上移');
  await doc.is('- 乙\n- 甲\n- 丙\n');
  await doc.menu('下移');
  await doc.is(LIST);
  await doc.menu('创建副本');
  await doc.is('- 甲\n- 乙\n- 乙\n- 丙\n');
  await doc.menu('删除列表项');
  await doc.is(LIST);
});

test('a to-do is ticked by its box, and only its own line changes', async t => {
  const doc = await openFile(t, '* [ ] 买菜\n* [ ]  做饭\n');
  const box = t.app.view.getByRole('checkbox', { name: '买菜' });
  await box.click();
  await doc.is('* [x] 买菜\n* [ ]  做饭\n');
  await expect(box).toBeChecked();
  await box.click();
  await doc.is('* [ ] 买菜\n* [ ]  做饭\n');
});

test('several items are picked and deleted together, one undo brings them back', async t => {
  const doc = await openFile(t, '- 甲\n- 乙\n- 丙\n');
  await doc.edit('乙');
  await doc.menu('选择多个列表项');
  await expect(t.app.view.css('[aria-label^="已选中 1 "]').first()).toBeAttached();
  const keys = t.app.view.getByRole('textbox', { name: /^已选中 1 / });
  if (!(await keys.count())) {
    const last = await t.app.view.getByRole('button', { name: /：丙$/ }).boundingBox();
    await t.app.view.tap([last.x + last.width / 2, last.y + last.height / 2]);
  } else await keys.press('Shift+ArrowDown');
  await expect(t.app.view.css('[aria-label^="已选中 2 "]').first()).toBeAttached();
  await doc.press('删除');
  await doc.is('- 甲\n');
  await doc.press('撤销');
  await doc.is('- 甲\n- 乙\n- 丙\n');
});
