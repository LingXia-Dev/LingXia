import { expect, test } from '@lingxia/test';
import { reveal, tap } from './finger.js';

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
