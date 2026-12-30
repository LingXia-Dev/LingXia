import { expect, test } from '@lingxia/test';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';
import { eventually } from '@lingxia/test/showcase/helpers/poll.js';

test('a completed multilingual task and its active filter survive an lxapp restart', {
  id: 'TODO-RESTART-001', app: SHOWCASE_APP_ID, start: { page: 'todo' },
  restoreProfile: true, timeout: 90_000, covers: ['lx.storage.get', 'view:input', 'view:checkbox'],
}, async t => {
  const text = 'QA 中文 🧪 ' + Date.now();
  const saved = () => t.app.logic.eval(async ({ lx }, wanted) => {
    const state = await lx.storage.get('todo:state') as {
      currentFilter: string;
      todos: { id: string; text: string; completed: boolean }[];
    } | undefined;
    const row = state?.todos.find(item => item.text === wanted);
    return row && state ? { ...row, filter: state.currentFilter } : null;
  }, text);

  const view = t.app.view;
  const input = view.testId('todo-input');
  await expect(input).toBeEnabled();
  await input.fill(text);
  await input.press('Enter');
  const added = await eventually(saved, row => !!row, { describe: 'new task written to storage' });
  expect(added?.completed).toBe(false);
  const id = added!.id;
  await view.testId('todo-toggle-' + id).click();
  await view.testId('todo-filter-active').click();
  const expected = { id, text, completed: true, filter: 'active' };
  await expect.poll(saved).toEqual(expected);

  await t.automation.lxapps.restart({ app: SHOWCASE_APP_ID });
  // Restart returns before the replacement instance can serve navigation.
  await eventually(() => t.automation.lxapp(SHOWCASE_APP_ID).nav.current(),
    page => page.name === 'home' && page.ready,
    { describe: 'new home instance', timeoutMs: 30_000, retryIf: () => true });
  await t.app.nav.reset({ page: 'todo' });
  const reopened = t.app.view;
  await expect(reopened.testId('todo-filter-active')).toBeChecked();
  await expect(reopened.testId('todo-label-' + id)).toHaveCount(0);
  expect(await saved()).toEqual(expected);
  await reopened.testId('todo-filter-completed').click();
  await expect(reopened.testId('todo-label-' + id)).toContainText(text);
  await expect(reopened.testId('todo-toggle-' + id)).toBeChecked();
  await reopened.testId('todo-delete-' + id).click();
  await expect.poll(saved).toBe(null);
});
