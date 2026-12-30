import { expect, test } from '@lingxia/test';
import { openFile } from './editor';

test.configure({ app: 'jinshu-showcase', timeout: 120_000, pageHealth: { blank: false, frameGap: false } });

test('an edit touches its own line only: marks, spaces and line ends of the rest stay as they were', async t => {
  const rest = '\n\n*  星号项\n*  另一项\n\nSetext\n======\n\n尾行没有换行';
  const doc = await openFile(t, `一段字${rest}`);
  await doc.edit('一段字', 'end');
  await doc.type('改');
  await doc.is(`一段字改${rest}`);
});

test('leaving at once with words just typed loses none of them', async t => {
  const doc = await openFile(t, '一段正文\n');
  await doc.edit('一段正文', 'end');
  await doc.type('，刚写的字');
  await t.app.view.testId('doc-back').click();
  await expect(t.app.view.testId('open-local-file')).toBeVisible();
  await doc.is('一段正文，刚写的字\n');
});

test('what another app wrote meanwhile is there on coming back, and an edit after it keeps both', async t => {
  const doc = await openFile(t, '第一段\n\n第二段\n');
  await t.app.view.testId('doc-back').click();
  await expect(t.app.view.testId('open-local-file')).toBeVisible();
  await doc.write('第一段\n\n第二段\n\n别处写的\n');
  await doc.openAgain();
  await expect(t.app.view.getByRole('button', { name: /：别处写的$/ })).toBeAttached();
  await doc.edit('第一段', 'end');
  await doc.type('改');
  await doc.is('第一段改\n\n第二段\n\n别处写的\n');
});

test('another app writing over a paragraph being edited: neither text is lost, and the person chooses', async t => {
  const doc = await openFile(t, '第一段\n\n第二段\n');
  await doc.edit('第一段', 'end');
  await doc.write('第一段别处改\n\n第二段\n\n别处写的\n');
  await doc.type('正在写');
  const theirs = t.app.view.getByRole('button', { name: '采用已保存的版本' });
  await expect(theirs).toBeVisible({ timeout: 15_000 });
  expect(await doc.text()).toBe('第一段别处改\n\n第二段\n\n别处写的\n');
  expect(await doc.field.inputValue()).toBe('第一段正在写');
  await theirs.click();
  await expect(t.app.view.getByRole('button', { name: /：别处写的$/ })).toBeAttached();
  await doc.press('撤销');
  await doc.is('第一段正在写\n\n第二段\n');
});

test('the Markdown of the whole document is edited, and one undo takes that back', async t => {
  const doc = await openFile(t, '# 甲\n\n一段字\n');
  await doc.press(/以 Markdown 编辑/);
  await doc.field.fill('# 甲\n\n一段**新**字\n\n- 项\n');
  await doc.press(/返回块编辑/);
  await doc.is('# 甲\n\n一段**新**字\n\n- 项\n');
  await doc.press('撤销');
  await doc.is('# 甲\n\n一段字\n');
});
