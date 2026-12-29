import { expect, test } from '@lingxia/test';
import { isTouch, openFile } from './editor';

test.configure({ app: 'jinshu-showcase', timeout: 90_000, pageHealth: { blank: false, frameGap: false } });

const FOUR = '甲段\n\n乙段\n\n丙段\n\n丁段\n';

test('a block moves, is copied and deleted from its menu, and typing goes on in it', async t => {
  const doc = await openFile(t, FOUR);
  await doc.edit('乙段', 'end');
  await doc.menu('下移');
  await doc.is('甲段\n\n丙段\n\n乙段\n\n丁段\n');
  await doc.type('接着写');
  await doc.is('甲段\n\n丙段\n\n乙段接着写\n\n丁段\n');
  await doc.menu('创建副本');
  await doc.is('甲段\n\n丙段\n\n乙段接着写\n\n乙段接着写\n\n丁段\n');
  await doc.menu('删除块');
  await doc.is('甲段\n\n丙段\n\n乙段接着写\n\n丁段\n');
});

test('a paragraph turns into each kind of block and back by undo', async t => {
  const doc = await openFile(t, '一段字\n');
  for (const [name, want] of [['标题 1', '# 一段字\n'], ['标题 3', '### 一段字\n'], ['无序列表', '- 一段字\n'], ['有序列表', '1. 一段字\n'], ['任务列表', '- [ ] 一段字\n'], ['引用', '> 一段字\n'], ['代码块', '```\n一段字\n```\n']] as const) {
    await t.step(name, async () => {
      await doc.edit('一段字');
      await doc.menu(name);
      await doc.is(want);
      await doc.done();
      await doc.press('撤销');
      await doc.is('一段字\n');
    });
  }
});

test('the "/" menu finds a block by its name and makes it at the caret', async t => {
  const doc = await openFile(t, '开头\n');
  await doc.writeOn();
  await doc.type('/');
  await doc.type('biaoti');
  await expect(t.app.view.css('[role="option"], [role^="menuitem"]').filter({ hasText: '标题 2' }).first()).toBeVisible();
  await doc.key('ArrowDown', 'Enter');
  await doc.type('节');
  await doc.done();
  await doc.is('开头\n\n## 节\n');
});

test('several blocks are picked, moved and deleted together, every command in reach', async t => {
  const doc = await openFile(t, FOUR);
  await doc.edit('乙段');
  await doc.menu('选择多个块');
  const picked = (count: number) => t.app.view.css(`[aria-label="已选中 ${count} 个块"]`).first();
  await expect(picked(1)).toBeAttached();
  // Without a keyboard there is no field for its keys: a finger picks up to the block it taps.
  const keys = t.app.view.getByRole('textbox', { name: '已选中 1 个块' });
  if (!(await keys.count())) {
    const third = await t.app.view.getByRole('button', { name: /：丙段$/ }).boundingBox();
    await t.app.view.tap([third.x + third.width / 2, third.y + third.height / 2]);
  } else await keys.press('Shift+ArrowDown');
  await expect(picked(2)).toBeAttached();
  for (const name of ['剪切', '复制', '创建副本', '下移', '删除']) await expect(t.app.view.getByRole('button', { name }).first()).toBeInViewport();
  await doc.press('下移');
  await doc.is('甲段\n\n丁段\n\n乙段\n\n丙段\n');
  await doc.press('删除');
  await doc.is('甲段\n\n丁段\n');
  await doc.press('撤销');
  await doc.press('撤销');
  await doc.is(FOUR);
});

test('a block is held and dragged past the next one, or moved by the keys of its handle', async t => {
  const doc = await openFile(t, '第一段\n\n第二段\n\n第三段\n');
  const row = t.app.view.getByRole('button', { name: /^编辑正文.*第一段$/ }).first();
  if (await isTouch(t)) {
    const { x, y, height } = await row.boundingBox();
    const finger = await t.app.view.touch([x + 20, y + height / 2]);
    await finger.hold(800);
    await finger.moveTo([x + 20, y + height / 2 + 45], { durationMs: 500 });
    await finger.up();
  } else {
    const grip = t.app.view.css('[aria-label="移动第 1 个块"]').first();
    // A first move over a page that just opened can go unheard.
    await t.waitFor(async () => { await row.hover(); return grip.isVisible(); });
    await grip.press('ArrowDown');
  }
  await doc.is('第二段\n\n第一段\n\n第三段\n');
  await doc.press('撤销');
  await doc.is('第一段\n\n第二段\n\n第三段\n');
});
