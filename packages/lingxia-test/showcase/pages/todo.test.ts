import { keyedElement } from '../helpers/keyed.js';
import { test, type TestApp, expect } from '@lingxia/test';
import type { Todo, TodoPage } from '../contracts.js';
import { attachShot, bindFixture } from '../helpers/poll.js';
import { SHOWCASE_APP_ID } from '../helpers/app.js';

/** The persisted todo with `text`, or `null`; tasks and filter are saved together as `todo:state`. */
function storedTodo(app: TestApp, text: string): Promise<{ completed: boolean } | null> {
  return app.logic.eval(async ({ lx }, wanted) => {
    const storage = lx.storage;
    const todos = ((await storage.get('todo:state')) as { todos?: Todo[] } | undefined)?.todos;
    const todo = Array.isArray(todos) ? todos.find((item) => item.text === wanted) : undefined;
    return todo ? { completed: todo.completed } : null;
  }, text);
}

/** Deletes the todo with `text` through the page, so the page's store and storage agree. */
async function cleanupStoredTodo(app: TestApp, text: string): Promise<void> {
  const todo = await app.page<TodoPage>({ name: 'todo' });
  const found = (await todo.data()).todos.find((item) => item.text === text);
  if (found) await todo.actions.deleteTodo({ id: found.id });
}

let pendingTodo: string | undefined;

test.reset(async t => {
  await t.app.nav.reset({ page: 'todo' });
  if (pendingTodo) await cleanupStoredTodo(t.app, pendingTodo);
});

test("persist todo edits made through the rendered page", { id: "TODO-001", covers: ['lx.storage', 'lx.storage.get', 'lx.storage.set', 'view:checkbox'], app: SHOWCASE_APP_ID }, async (t) => {
  const { app } = bindFixture(t, "TODO-001");
  const todo = await app.page<TodoPage>({ name: 'todo' });
  const view = todo.view;

  await expect(view.testId('todo-page')).toBeVisible();

  const text = `automation todo ${Date.now()}`;
  pendingTodo = text;
  t.defer(async () => {
    await cleanupStoredTodo(app, text);
    pendingTodo = undefined;
  });
  try {
    const input = view.testId('todo-input');
    await input.fill(text);
    await expect(input).toHaveValue(text);
    await input.press('Enter');

    const added = await t.waitFor(async () => (await todo.data()).todos.find((item) => item.text === text));
    const label = keyedElement(view, 'todo-label', added!.id, view.testId('todo-label').filter({ hasText: text }));
    await expect(label).toBeVisible();
    await expect.poll(() => storedTodo(app, text), { timeout: 30_000 }).toEqual({ completed: false });

    await label.click();
    await expect.poll(() => storedTodo(app, text), { timeout: 30_000 }).toEqual({ completed: true });

    await view.testId('todo-filter-completed').click();
    await expect(label).toBeVisible();
    await view.testId('todo-filter-active').click();
    await expect(label).toHaveCount(0);
    await view.testId('todo-filter-all').click();

    await label.click();
    await expect.poll(() => storedTodo(app, text), { timeout: 30_000 }).toEqual({ completed: false });

    const screenshot = await view.screenshot();
    await attachShot(t, 'todo-page.png', {
      mimeType: 'image/png',
      base64: screenshot.base64,
    });

    // Rows render in data order; the delete button sits beside the label.
    const row = (await todo.data()).todos.findIndex((item) => item.id === added!.id);
    await keyedElement(view, 'todo-delete', added!.id, view.testId('todo-delete').nth(row)).click();
    await expect(label).toHaveCount(0);
    await expect.poll(() => storedTodo(app, text), { timeout: 30_000 }).toBe(null);
  } catch (error) {
    try {
      const screenshot = await view.screenshot();
      await attachShot(t, 'todo-page-failure.png', {
        mimeType: 'image/png',
        base64: screenshot.base64,
      });
    } catch {
      // Preserve the todo failure when screenshot capture also fails.
    }
    throw error;
  }
});

test("add and delete a todo through the page's Logic methods", { id: "TODO-002", app: SHOWCASE_APP_ID }, async (t) => {
  const { app } = bindFixture(t, "TODO-002");
  const todo = await app.page<TodoPage>({ name: 'todo' });
  await expect(todo.view.testId('todo-page')).toBeVisible();

  const text = `logic todo ${Date.now()}`;
  pendingTodo = text;
  t.defer(async () => {
    await cleanupStoredTodo(app, text);
    pendingTodo = undefined;
  });

  await todo.actions.addTodo({ text });
  // The action resolved after Logic changed the store, so `data()` already holds the todo.
  const { todos } = await todo.data();
  const id = todos.find((item) => item.text === text)!.id;
  const label = keyedElement(todo.view, 'todo-label', id, todo.view.testId('todo-label').filter({ hasText: text }));
  await expect(label).toBeVisible();
  await todo.actions.deleteTodo({ id });
  await expect(label).toHaveCount(0);
  await expect.poll(() => storedTodo(app, text), { timeout: 30_000 }).toBe(null);
});
