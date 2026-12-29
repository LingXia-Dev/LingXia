import { expect, test } from '@lingxia/test';
import { isTouch, openFile } from './editor';

test.configure({ app: 'jinshu-showcase', timeout: 90_000, pageHealth: { blank: false, frameGap: false } });

test('the keys of a desktop do what their buttons do', async t => {
  if (await isTouch(t)) t.skip('needs a hardware keyboard');
  const doc = await openFile(t, '第一段\n\n第二段\n');
  await t.step('a line break', async () => {
    await doc.edit('第一段', 'end');
    await doc.key('Shift+Enter');
    await doc.type('下一行');
    await doc.is('第一段\\\n下一行\n\n第二段\n');
    await doc.done();
    await doc.press('撤销');
    await doc.is('第一段\n\n第二段\n');
  });
  await t.step('kinds of block', async () => {
    await doc.edit('第一段');
    await doc.key('Mod+2');
    await doc.is('## 第一段\n\n第二段\n');
    await doc.key('Mod+0');
    await doc.is('第一段\n\n第二段\n');
  });
  await t.step('a copy of the block', async () => {
    await doc.key('Mod+D');
    await doc.is('第一段\n\n第一段\n\n第二段\n');
    await doc.press('撤销');
    await doc.is('第一段\n\n第二段\n');
    await doc.done();
  });
  await t.step('the link panel', async () => {
    await doc.edit('第二段', 'end');
    await doc.key('Mod+K');
    const words = t.app.view.css('[aria-label="链接文字"]');
    await expect(words).toBeFocused();
    await words.press('Escape');
    await expect(doc.field).toBeFocused();
    await doc.done();
  });
  await t.step('find, step and close', async () => {
    await doc.edit('第一段');
    await doc.key('Mod+F');
    const field = t.app.view.css('input[aria-label^="查找"], textarea[aria-label^="查找"]').first();
    await expect(field).toBeFocused();
    await field.fill('段');
    await field.press('Mod+G');
    await expect(t.app.view.css('[role="status"]').filter({ hasText: '第 2 处，共 2 处' })).toHaveCount(1);
    await field.press('Escape');
    await expect(field).toHaveCount(0);
  });
  await t.step('a mark, on and off', async () => {
    const words = 'one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen';
    const line = await openFile(t, `${words}\n`);
    await line.edit('one');
    const [from, to] = await line.pickWord();
    await line.key('Mod+B');
    await line.is(`${words.slice(0, from)}**${words.slice(from, to)}**${words.slice(to)}\n`);
    await line.key('Mod+B');
    await line.is(`${words}\n`);
  });
});
