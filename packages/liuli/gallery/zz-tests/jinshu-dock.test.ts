import { expect, test } from '@lingxia/test';
import { drag, isDesktop, reveal, tap } from './finger.js';

// Several editors on a page float one dock: the first editor's until another is worked in; the rest keep only their status.
test('jinshu editor: one dock floats on a page of editors, and it moves to the editor worked in', { id: 'JINSHU-DOCK-001', start: { page: 'jinshu-editor' }, timeout: 90_000 }, async (t) => {
  const view = t.app.view;
  const tools = (editor: string) => view.testId(`${editor}-toolbar-add`);
  await expect(tools('draft')).toHaveCount(1);
  await expect(tools('ask-agent')).toHaveCount(0);
  const blocks = await reveal(view, view.testId('ask-agent-blocks'));
  await tap(view, [blocks.x + blocks.width / 2, blocks.y + 12]);
  await expect(tools('ask-agent')).toHaveCount(1);
  await expect(tools('draft')).toHaveCount(0);
  await t.attach('jinshu-dock.png', await view.screenshot());
});

// Mobile regression: touch drag over the editor scrolls the page, the formula block draws, tapping a block edits after Done, and the idle dock stays pinned at the viewport foot.
test('jinshu editor: touch drag scrolls over the editor, formula draws, and the phone dock stays at the bottom after Done', { id: 'JINSHU-MOBILE-002', start: { page: 'jinshu-editor' }, timeout: 90_000 }, async (t) => {
  if (await isDesktop(t)) return t.skip('phone touch scroll and fixed bottom dock spec');
  const view = t.app.view;

  // Formula block in Draft is visible on initial load.
  const mathBlock = view.getByRole('button', { name: 'Edit block m1' });
  await expect(mathBlock).toBeVisible();
  await expect(mathBlock).toContainText('lim');

  // Idle dock '+' sits near the bottom of the phone viewport, not mid-page above Meeting notes.
  const safeBottom = await view.testId('safe-area-bottom').boundingBox();
  const viewportBottom = safeBottom.y + safeBottom.height;
  const idleAdd = await view.testId('draft-toolbar-add').boundingBox();
  expect(idleAdd.y + idleAdd.height).toBeGreaterThan(viewportBottom - 120);

  // Real finger vertical drag starting inside draft-blocks scrolls the page instead of getting trapped by onPointer.
  const draftBoxBefore = await view.testId('draft-blocks').boundingBox();
  const cx = draftBoxBefore.x + draftBoxBefore.width / 2;
  const startY = Math.min(viewportBottom - 180, draftBoxBefore.y + 180);
  await drag(view, [cx, startY], [cx, Math.max(80, startY - 220)], 260);
  await view.settled();
  const draftBoxAfter = await view.testId('draft-blocks').boundingBox();
  expect(draftBoxAfter.y).toBeLessThan(draftBoxBefore.y - 20);

  // Scroll back to top, tap a paragraph to enter editing, exit via Done, and tap again to re-enter editing.
  await reveal(view, view.testId('page-start'));
  const para = await view.getByRole('button', { name: 'Edit block p1' }).boundingBox();
  await tap(view, [para.x + 24, para.y + para.height / 2]);
  await expect(view.testId('draft-done')).toHaveCount(1);
  const doneBox = await view.testId('draft-done').boundingBox();
  await tap(view, [doneBox.x + doneBox.width / 2, doneBox.y + doneBox.height / 2]);
  await expect(view.testId('draft-done')).toHaveCount(0);

  const afterDoneAdd = await view.testId('draft-toolbar-add').boundingBox();
  expect(afterDoneAdd.y + afterDoneAdd.height).toBeGreaterThan(viewportBottom - 120);

  // Re-tapping the paragraph after Done re-enters editing cleanly.
  const paraAgain = await view.getByRole('button', { name: 'Edit block p1' }).boundingBox();
  await tap(view, [paraAgain.x + 24, paraAgain.y + paraAgain.height / 2]);
  await expect(view.testId('draft-done')).toHaveCount(1);
});
