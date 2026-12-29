import { expect, test, type Fixture } from '@lingxia/test';
import { openFile } from './editor';

test.configure({ app: 'jinshu-showcase', timeout: 120_000, pageHealth: { blank: false, frameGap: false } });

const TEXT = 'Alpha beta alpha\n\n苹果 alpha 12 和 345\n';
const said = (t: Fixture, words: string) => expect(t.app.view.css('[role="status"]').filter({ hasText: words })).toHaveCount(1);

test('every place found is counted, stepped through, and replaced one by one or all at once', async t => {
  const doc = await openFile(t, TEXT);
  await doc.press(/查找与替换/);
  const field = t.app.view.css('input[aria-label^="查找"], textarea[aria-label^="查找"]').first();
  await field.fill('alpha');
  await said(t, '第 1 处，共 3 处');
  await doc.press('下一处');
  await said(t, '第 2 处，共 3 处');
  await doc.press('上一处');
  const to = t.app.view.css('[aria-label="替换为"]').first();
  if (!(await to.count())) await doc.press('替换栏');
  await to.fill('甲');
  await doc.press('替换');
  await doc.is('甲 beta alpha\n\n苹果 alpha 12 和 345\n');
  await doc.press('全部替换');
  await doc.is('甲 beta 甲\n\n苹果 甲 12 和 345\n');
  await doc.press('撤销');
  await doc.is('甲 beta alpha\n\n苹果 alpha 12 和 345\n');
});

test('capitals are told apart and a pattern is taken, when asked', async t => {
  const doc = await openFile(t, TEXT);
  await doc.press(/查找与替换/);
  const field = t.app.view.css('input[aria-label^="查找"], textarea[aria-label^="查找"]').first();
  // Beside the field where there is room, else behind one button.
  const option = async (name: string) => {
    const beside = t.app.view.getByRole('button', { name }).first();
    if (await beside.count()) return beside.click();
    await doc.press('查找选项');
    await doc.item(name);
    // The menu stays for another choice, until a tap beside it.
    const { width, height } = await t.app.view.viewport();
    await t.app.view.tap([width / 2, height * 0.7]);
    await expect(t.app.view.css('[role="menu"]')).toHaveCount(0);
  };
  await field.fill('alpha');
  await said(t, '共 3 处');
  await option('区分大小写');
  await said(t, '共 2 处');
  await option('正则表达式');
  await field.fill('(');
  await said(t, '不是有效的正则表达式');
  await field.fill('[0-9]+');
  await said(t, '共 2 处');
});
