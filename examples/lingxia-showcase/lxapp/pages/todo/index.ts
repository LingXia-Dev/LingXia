import { definePage, defineStore, derive, lx } from '@lingxia/logic';

interface Todo { id: string; text: string; completed: boolean }
type Filter = 'all' | 'active' | 'completed';
interface Tasks { todos: Todo[]; currentFilter: Filter }

const isTodo = (value: unknown): value is Todo => {
  const todo = value as Partial<Todo> | null;
  return !!todo && typeof todo.id === 'string' && typeof todo.text === 'string' && typeof todo.completed === 'boolean';
};

function decode(value: unknown): Tasks {
  const { todos, currentFilter } = (value ?? {}) as { todos?: unknown; currentFilter?: unknown };
  if (!Array.isArray(todos) || !todos.every(isTodo)) throw new Error('Invalid saved tasks');
  return { todos, currentFilter: currentFilter === 'active' || currentFilter === 'completed' ? currentFilter : 'all' };
}

const tasks = defineStore<Tasks>({ todos: [], currentFilter: 'all' }, {
  persist: {
    load: () => lx.storage.get('todo:state', { decode }),
    save: value => lx.storage.set('todo:state', value),
  },
});

// The Rong Logic profile has no `crypto`, so there is no `randomUUID`.
const newId = () => `todo_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 8)}`;
const editTodos = (change: (todos: Todo[]) => Todo[]) => tasks.update(d => { d.todos = change(d.todos); });

export default definePage({
  data: { loading: true, loadFailed: false },
  follow: {
    todos: tasks.pick(s => s.todos),
    currentFilter: tasks.pick(s => s.currentFilter),
    saveFailed: derive([tasks.saved], saved => !saved.ok),
  },
  setup: page => ({
    async onLoad() {
      const { ok } = await tasks.ready;
      page.set({ loading: false, loadFailed: !ok });
    },
    actions: {
      async reload() {
        page.set({ loading: true });
        const { ok } = await tasks.reload();
        page.set({ loading: false, loadFailed: !ok });
      },
      addTodo({ text }: { text: string }) {
        editTodos(todos => [...todos, { id: newId(), text: text.trim(), completed: false }]);
      },
      toggleTodo({ id }: { id: string }) {
        editTodos(todos => todos.map(todo => (todo.id === id ? { ...todo, completed: !todo.completed } : todo)));
      },
      toggleAll() {
        const completed = !page.data.todos.every(todo => todo.completed);
        editTodos(todos => todos.map(todo => ({ ...todo, completed })));
      },
      deleteTodo({ id }: { id: string }) {
        editTodos(todos => todos.filter(todo => todo.id !== id));
      },
      clearCompleted() {
        editTodos(todos => todos.filter(todo => !todo.completed));
      },
      setFilter({ filter }: { filter: Filter }) {
        tasks.update(d => { d.currentFilter = filter; });
      },
    },
  }),
});
