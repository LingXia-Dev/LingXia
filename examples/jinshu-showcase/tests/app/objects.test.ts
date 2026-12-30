import { expect, test, type Fixture } from '@lingxia/test';
import { isPhone, openDoc, openFile, type Editor } from './editor';

test.configure({ app: 'jinshu-showcase', timeout: 120_000, pageHealth: { blank: false, frameGap: false } });

test('code keeps its lines and indents, and what is typed stays in the block', async t => {
  const doc = await openFile(t, '```js\nif (a) {\n  b();\n}\n```\n\n结尾\n');
  await doc.press(/^编辑代码/);
  await doc.field.fill('if (a) {\n  b();\n  c();\n}');
  await doc.done();
  await doc.is('```js\nif (a) {\n  b();\n  c();\n}\n```\n\n结尾\n');
});

test('a new line of code starts under the one above, and Tab moves it in', async t => {
  const doc = await openFile(t, '```js\nif (a) {\n  b();\n```\n');
  await doc.press(/^编辑代码/);
  await doc.place('end');
  await doc.key('Enter');
  await doc.type('c();');
  await doc.key('Enter', 'Tab');
  await doc.type('d();');
  await doc.done();
  await doc.is('```js\nif (a) {\n  b();\n  c();\n    d();\n```\n');
});

test('a formula is edited in its own field and drawn again', async t => {
  const doc = await openFile(t, '$$\nx^2\n$$\n\n结尾\n');
  await doc.press(/^编辑公式/);
  await doc.field.fill('x^3 + 1');
  await doc.done();
  await doc.is('$$\nx^3 + 1\n$$\n\n结尾\n');
});

test('a callout is written in as any text, and its tone changes from the toolbar', async t => {
  const doc = await openFile(t, '> [!TIP]\n> 提示内容\n\n结尾\n');
  await doc.edit('提示内容', 'end');
  await doc.key('Enter');
  await doc.type('第二行');
  await doc.done();
  await doc.is('> [!TIP]\n> 提示内容\n>\n> 第二行\n\n结尾\n');
  await doc.edit('提示内容');
  await doc.press('技巧');
  await doc.item('警告');
  await doc.is('> [!CAUTION]\n> 提示内容\n>\n> 第二行\n\n结尾\n');
});

test('Enter on an empty line leaves a quote', async t => {
  const doc = await openFile(t, '> 引用内容\n\n结尾\n');
  await doc.edit('引用内容', 'end');
  await doc.key('Enter');
  await doc.type('第二句');
  await doc.key('Enter', 'Enter');
  await doc.type('外面');
  await doc.done();
  await doc.is('> 引用内容\n>\n> 第二句\n\n外面\n\n结尾\n');
});

test('a divider goes and comes back', async t => {
  const doc = await openFile(t, '开头\n\n---\n\n结尾\n');
  if (await isPhone(t)) {
    await doc.press('分割线');
    await doc.press('删除');
  } else {
    await doc.edit('结尾');
    await doc.key('Escape');
    const picked = t.app.view.getByRole('textbox', { name: '已选中 1 个块' });
    await picked.press('ArrowUp');
    await picked.press('Backspace');
  }
  await doc.is('开头\n\n结尾\n');
  await doc.press('撤销');
  await doc.is('开头\n\n---\n\n结尾\n');
});

/** Opens the meeting notes as they were saved: a run that was cut short leaves its draft. */
async function openNotes(t: Fixture) {
  const doc = await openDoc(t, 'weekly-notes');
  const saved = t.app.view.getByRole('button', { name: '恢复已保存的版本' });
  const undo = t.app.view.getByRole('button', { name: '撤销' }).first();
  // The notice is there after a start of the app; within one, the steps still are.
  const restore = async () => {
    for (let steps = 0; steps < 80 && (await undo.isEnabled()); steps++) await undo.click();
    await t.waitFor(() => saved.count(), { timeout: 2000, until: count => count > 0 }).then(() => saved.click(), () => {});
  };
  await restore();
  t.defer(async () => { await openDoc(t, 'weekly-notes'); await restore(); });
  return doc;
}

const written = (t: Fixture, words: string) => t.app.view.getByRole('button', { name: new RegExp(`：${words}$`) });

/** Writes `words` in a new block below the notes' first paragraph, made with the "/" menu. */
async function make(t: Fixture, doc: Pick<Editor, 'edit' | 'place' | 'key' | 'type'>, query: string, name: string, words: string) {
  await doc.edit('参会');
  await doc.place('end');
  await doc.key('Enter');
  await doc.type('/');
  await doc.type(query);
  await expect(t.app.view.css('[role="option"], [role^="menuitem"]').filter({ hasText: name }).first()).toBeVisible();
  await doc.key('Enter');
  await doc.type(words);
}

test('a fold and columns are written in, stay while the document is left, and undo takes them out', async t => {
  const doc = await openNotes(t);
  for (const [query, name, words] of [['zd', '折叠块', '折起来的字'], ['fl', '分栏', '分栏里的字']] as const) {
    await t.step(name, async () => {
      await make(t, doc, query, name, words);
      await doc.done();
    });
  }
  await openDoc(t, 'weekly-notes');
  await expect(written(t, '分栏里的字')).toHaveCount(1);
  await expect(written(t, '折起来的字')).toHaveCount(1);
  for (let steps = 0; steps < 12 && (await written(t, '折起来的字').count()); steps++) await doc.press('撤销');
  await expect(written(t, '分栏里的字')).toHaveCount(0);
  await expect(written(t, '折起来的字')).toHaveCount(0);
});

test('two columns become three, and one is made wider', async t => {
  const doc = await openNotes(t);
  // A run that was cut short may have left its own.
  const words = `左栏${Date.now().toString(36)}`;
  await make(t, doc, 'fl', '分栏', words);
  await doc.menu(...((await isPhone(t)) ? ['整个分栏', '选中'] : ['选中']));
  // Side by side where there is room; behind one button each on a phone.
  const choose = async (now: string, name: string) => {
    const choice = t.app.view.getByRole('radio', { name }).first();
    if (await choice.count()) return choice.click();
    await doc.press(now);
    await doc.item(name);
  };
  await choose('2 栏', '3 栏');
  await expect(t.app.view.css('[role="radio"][aria-checked="true"][aria-label="3 栏"], [role="button"][aria-label="3 栏"]').first()).toBeAttached();
  const width = async () => (await written(t, words).boundingBox()).width;
  const before = await width();
  await choose('等宽', '加宽第 1 栏');
  if (!(await isPhone(t))) await expect.poll(width).toBeGreaterThan(before + 20);
  for (let steps = 0; steps < 12 && (await written(t, words).count()); steps++) await doc.press('撤销');
  await expect(written(t, words)).toHaveCount(0);
});

test('the page of changes shows what was added', async t => {
  const doc = await openNotes(t);
  const words = `新句${Date.now().toString(36)}`;
  await doc.writeOn();
  await doc.type(words);
  await doc.done();
  await t.app.view.getByRole('radio', { name: '改动' }).first().click();
  // Only the page of changes counts them.
  await expect(t.app.view.css('[role="status"]').filter({ hasText: /^1 \/ \d+$/ })).toHaveCount(1);
  await expect(t.app.view.css('[aria-label]').filter({ hasText: words }).first()).toBeVisible();
  await t.app.view.getByRole('radio', { name: '编辑' }).first().click();
  await expect(written(t, words)).toHaveCount(1);
  for (let steps = 0; steps < 12 && (await written(t, words).count()); steps++) await doc.press('撤销');
  await expect(written(t, words)).toHaveCount(0);
});
