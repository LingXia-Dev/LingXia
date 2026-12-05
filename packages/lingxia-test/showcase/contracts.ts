// The page contracts the shared specs drive; each showcase implements them.
import type { PageDefinition } from '@lingxia/logic/page';

export interface Todo {
  id: string;
  text: string;
  completed: boolean;
}

export type TodoFilter = 'all' | 'active' | 'completed';

export type TodoPage = PageDefinition<
  { todos: Todo[]; currentFilter: TodoFilter; loading: boolean; loadFailed: boolean; saveFailed: boolean },
  {
    addTodo(params: { text: string }): void;
    toggleTodo(params: { id: string }): void;
    deleteTodo(params: { id: string }): void;
    clearCompleted(): void;
    setFilter(params: { filter: TodoFilter }): void;
  }
>;

/** A stream page chat message, as the specs read it. */
export interface Message {
  id: string;
  role: 'user' | 'assistant';
  content: string;
}
