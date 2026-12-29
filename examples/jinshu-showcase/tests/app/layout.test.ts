import { expect, test, type Fixture, type Locator } from '@lingxia/test';
import { inTable, openDoc, openFile } from './editor';

test.configure({ app: 'jinshu-showcase', timeout: 120_000, pageHealth: { blank: false, frameGap: false } });

/** Where `below` stands now; the check it returns watches for half a second that it does not leave. */
async function stays(t: Fixture, below: Locator) {
  const top = async () => (await below.boundingBox()).y;
  const before = await top();
  return async () => {
    let furthest = 0;
    const from = Date.now();
    await t.waitFor(async () => { furthest = Math.max(furthest, Math.abs((await top()) - before)); return Date.now() - from; }, { timeout: 5000, until: spent => spent > 500 });
    expect(furthest).toBeLessThan(0.6);
  };
}

// A formula's field opens under what it draws.
test('opening text of any kind to edit moves nothing below it', async t => {
  // Each in a short file of its own: a phone's keyboard scrolls nothing there.
  for (const [kind, markdown, opener] of [
    ['heading', '# 这些字', /：这些字$/],
    ['paragraph', '这些字', /：这些字$/],
    ['item', '- 这些字', /：这些字$/],
    ['quote', '> 这些字', /：这些字$/],
    ['callout', '> [!TIP]\n> 这些字', /：这些字$/],
    ['code', '```js\nlet 这些字;\n```', /^编辑代码/],
  ] as const) {
    await t.step(kind, async () => {
      const doc = await openFile(t, `${markdown}\n\n下面\n`);
      const below = t.app.view.getByRole('button', { name: /：下面$/ });
      await expect(below).toBeAttached();
      const still = await stays(t, below);
      await t.app.view.getByRole('button', { name: opener }).first().click();
      await expect(doc.field).toBeFocused();
      await still();
      await doc.done();
      await still();
    });
  }
});

test('opening the title or a table cell to edit moves nothing below it', async t => {
  const doc = await openDoc(t, 'weekly-notes');
  const below = t.app.view.getByRole('button', { name: /^编辑正文：参会/ });
  const still = await stays(t, below);
  await doc.press('编辑文档标题');
  await expect(t.app.view.css('[aria-label="文档标题"]')).toBeFocused();
  await still();
  const file = await openFile(t, '| 甲 | 乙 |\n| --- | --- |\n| 一 | 二 |\n\n表格下面\n');
  const under = await stays(t, t.app.view.getByRole('button', { name: /：表格下面$/ }));
  await inTable(t, /编辑第 1 行第 2 列/);
  await file.place('end');
  await under();
});

test('the link panel takes the focus, and closed without a word gives it back to the text', async t => {
  const doc = await openFile(t, '一段正文\n');
  await doc.edit('一段正文', 'end');
  await doc.press('链接');
  const words = t.app.view.css('[aria-label="链接文字"]');
  await expect(words).toBeFocused();
  await words.press('Escape');
  await expect(words).toHaveCount(0);
  await expect(doc.field).toBeFocused();
  await doc.type('接着写');
  await doc.is('一段正文接着写\n');
});

test('back from a document goes to the library, at the first press', async t => {
  await openFile(t, '一段正文\n');
  await t.app.view.testId('doc-back').click();
  await expect(t.app.view.testId('open-local-file')).toBeVisible();
});

test('a tap outside the link panel closes it and changes nothing', async t => {
  const doc = await openFile(t, '一段正文\n\n另一段\n');
  await doc.edit('一段正文', 'end');
  await doc.press('链接');
  const panel = t.app.view.css('[aria-label="链接文字"]');
  await expect(panel).toBeVisible();
  const { width } = await t.app.view.viewport();
  await t.app.view.tap([width / 2, 90]);
  await expect(panel).toHaveCount(0);
  await doc.edit('另一段', 'end');
  await doc.type('改');
  await doc.is('一段正文\n\n另一段改\n');
});
