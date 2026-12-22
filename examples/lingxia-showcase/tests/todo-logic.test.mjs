import { test } from 'node:test';
import assert from 'node:assert/strict';
import { bundlePage, mountPage } from './page-harness.mjs';

const source = bundlePage('../lxapp/pages/todo/index.ts');
const settle = () => new Promise(resolve => setTimeout(resolve, 0));

function fixture(seed = {}) {
  const saved = new Map(Object.entries(seed));
  const f = { saved, writes: 0, readFailure: false, writeFailure: false };
  const storage = {
    async get(key, options) {
      if (f.readFailure) throw Error('read unavailable');
      const value = f.page.inRealm(saved.get(key));
      return value !== undefined && options?.decode ? options.decode(value) : value;
    },
    async set(key, value) {
      if (f.writeFailure) throw Error('disk full');
      f.writes++;
      saved.set(key, structuredClone(value));
    },
  };
  f.page = mountPage(source, { lx: { storage }, console: { warn() {}, error() {} } });
  return f;
}

test('saved tasks load, and the first change saves them as one value', async () => {
  const f = fixture({ 'todo:state': { todos: [{ id: 'old', text: 'Saved', completed: false }], currentFilter: 'completed' } });
  await f.page.onLoad();
  await settle();
  assert.equal(f.page.data.loading, false);
  assert.equal(f.page.data.currentFilter, 'completed');
  assert.deepEqual(f.page.data.todos.map(todo => todo.id), ['old']);
  f.page.setFilter({ filter: 'active' });
  await settle();
  assert.equal(f.writes, 1);
  assert.deepEqual(f.saved.get('todo:state'), { todos: [{ id: 'old', text: 'Saved', completed: false }], currentFilter: 'active' });
});

test('a change shows at once; a failed save is reported and the next save clears it', async () => {
  const f = fixture();
  await f.page.onLoad();
  await settle();
  f.writeFailure = true;
  f.page.addTodo({ text: '  Keep me  ' });
  assert.deepEqual(f.page.data.todos.map(todo => todo.text), ['Keep me']);
  await settle();
  assert.equal(f.page.data.saveFailed, true);
  f.writeFailure = false;
  f.page.toggleAll();
  await settle();
  assert.equal(f.page.data.saveFailed, false);
  assert.equal(f.saved.get('todo:state').todos[0].completed, true);
});

test('a failed load is reported and a reload restores the saved tasks', async () => {
  const f = fixture({ 'todo:state': { todos: [{ id: 'kept', text: 'Saved', completed: true }], currentFilter: 'all' } });
  f.readFailure = true;
  await f.page.onLoad();
  await settle();
  assert.equal(f.page.data.loadFailed, true);
  assert.equal(f.page.data.todos.length, 0);
  f.readFailure = false;
  await f.page.reload();
  assert.equal(f.page.data.loadFailed, false);
  assert.deepEqual(f.page.data.todos.map(todo => todo.id), ['kept']);
  assert.equal(f.writes, 0);
});

test('a saved value of the wrong shape counts as a failed load', async () => {
  const f = fixture({ 'todo:state': { todos: [{ id: 1 }] } });
  await f.page.onLoad();
  await settle();
  assert.equal(f.page.data.loadFailed, true);
});

test('edits made while a save is in flight land as one later save of the newest value', async () => {
  const f = fixture();
  await f.page.onLoad();
  await settle();
  f.page.addTodo({ text: 'One' });
  f.page.addTodo({ text: 'Two' });
  const id = f.page.data.todos[0].id;
  f.page.toggleTodo({ id });
  f.page.deleteTodo({ id: f.page.data.todos[1].id });
  await settle();
  await settle();
  assert.ok(f.writes <= 2);
  assert.deepEqual(f.saved.get('todo:state').todos.map(todo => [todo.text, todo.completed]), [['One', true]]);
  f.page.clearCompleted();
  await settle();
  assert.deepEqual(f.saved.get('todo:state').todos, []);
});
