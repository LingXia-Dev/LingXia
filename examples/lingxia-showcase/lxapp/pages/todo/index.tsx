import { cx, t, List, useEnv, useLocal } from '@lingxia/view';
import { Banner } from '@liulidesign/core/Banner';
import { Button } from '@liulidesign/core/Button';
import { EmptyState } from '@liulidesign/core/EmptyState';
import { Icon } from '@liulidesign/core/Icon';
import { SegmentedControl } from '@liulidesign/core/SegmentedControl';
import type { View } from './$types';
import type { PageConfig } from '@lingxia/view';

export const config = { navigationBar: 'none' } satisfies PageConfig;

type Todo = View['data']['todos'][number];

const filters = [
  { value: 'all', label: 'todo.filter.all' },
  { value: 'active', label: 'todo.filter.active' },
  { value: 'completed', label: 'todo.filter.completed' },
] as const;

function TodoRow({ todo, blocked, onToggle, onDelete }: { todo: Todo; blocked: boolean; onToggle: () => unknown; onDelete: () => unknown }) {
  return (
    <view data-testid={`todo-item-${todo.id}`} className="flex-row items-center min-h-12 px-3 gap-2 border-t border-line">
      <checkbox
        data-testid={`todo-toggle-${todo.id}`}
        value={todo.completed}
        disabled={blocked}
        onChange={onToggle}
        className="grow basis-0 min-w-0 py-3.5 bg-transparent"
      >
        <view className="flex-row items-center gap-3.5">
          <Icon name={todo.completed ? 'success' : 'circle'} size="lg" className={todo.completed ? 'text-accent' : 'text-faint'} />
          <text data-testid={`todo-label-${todo.id}`} className={cx('grow basis-0 min-w-0 text-base', { 'line-through text-muted': todo.completed })}>
            {todo.text}
          </text>
        </view>
      </checkbox>
      <button
        data-testid={`todo-delete-${todo.id}`}
        aria-label={t('todo.delete', { text: todo.text })}
        disabled={blocked}
        onClick={onDelete}
        className="w-11 h-11 p-3 rounded-full bg-transparent active:bg-danger-soft disabled:opacity-40"
      >
        <Icon name="close" size="md" className="text-danger" />
      </button>
    </view>
  );
}

export function render({ data, actions }: View) {
  const env = useEnv();
  const draft = useLocal('');
  const blocked = data.loading || data.loadFailed;
  const { todos, currentFilter: filter } = data;
  const completed = todos.filter(todo => todo.completed).length;
  const active = todos.length - completed;
  const visible = todos.filter(todo => filter === 'all' || (filter === 'completed' ? todo.completed : !todo.completed));
  // The footer packs count, a 3-way SegmentedControl, and Clear completed in one row; keep it
  // stacked until >768px rather than `env.sizeClass === 'regular'` (600px) so longer locales do not crowd.
  const wide = env.viewport.width > 768;
  const submit = () => {
    const text = draft.value.trim();
    if (!text || blocked) return;
    actions.addTodo({ text });
    draft.set('');
  };
  return (
    <page title={t('title.todo')} data-testid="todo-page" className="bg-canvas text-text items-center px-3 py-6 gap-4">
      <text className="text-7xl font-thin tracking-tighter text-accent">{t('todo.todos')}</text>
      <view
        data-testid="todo-panel"
        className="w-full max-w-xl grow basis-0 min-h-0 rounded-2xl bg-surface/90 backdrop-blur-xl shadow-lg border border-line"
      >
        <view className="flex-row items-center">
          {todos.length > 0 ? (
            <button
              data-testid="todo-toggle-all"
              aria-label={active ? t('todo.markAllComplete') : t('todo.markAllActive')}
              disabled={blocked}
              onClick={actions.toggleAll}
              className="w-12 h-12 p-3 bg-transparent"
            >
              <Icon name="chevron-down" size="lg" className={active ? 'text-faint' : 'text-accent'} />
            </button>
          ) : (
            <view className="w-12" />
          )}
          <input
            data-testid="todo-input"
            aria-label={t('todo.newTask')}
            bind={draft}
            disabled={blocked}
            placeholder={t('todo.whatNeedsToBe')}
            onSubmit={submit}
            className="grow basis-0 min-w-0 min-h-14 py-4 pr-4 bg-transparent text-base placeholder:text-muted focus:bg-surface-sunken/40"
          />
        </view>
        {data.loading && (
          <text data-testid="todo-loading" className="p-4 text-sm text-muted">
            {t('todo.loadingSavedTasks')}
          </text>
        )}
        {(data.loadFailed || data.saveFailed) && (
          <view className="px-4 pb-3 gap-2">
            {data.loadFailed ? (
              <Banner tone="danger" data-testid="todo-load-error" title={t('todo.loadFailed')} action={{ label: t('common.retry'), onClick: actions.reload }} />
            ) : null}
            {data.saveFailed ? <Banner tone="danger" data-testid="todo-error" title={t('todo.saveFailed')} /> : null}
          </view>
        )}
        {!todos.length && !blocked ? (
          <EmptyState data-testid="todo-empty" media={<Icon name="note" size="lg" className="text-muted" />} title={t('todo.noTasksYet')} description={t('todo.addATaskAbove')} />
        ) : (
          <List
            data-testid="todo-list"
            className="grow basis-0 min-h-0"
            items={visible}
            getKey={todo => todo.id}
            renderItem={todo => (
              <TodoRow
                todo={todo}
                blocked={blocked}
                onToggle={() => actions.toggleTodo({ id: todo.id })}
                onDelete={() => actions.deleteTodo({ id: todo.id })}
              />
            )}
          />
        )}
        {todos.length > 0 && (
          <view className={cx('border-t border-line', wide ? 'flex-row items-center justify-between gap-3 px-5 py-4' : 'items-stretch gap-2.5 px-4 py-3.5')}>
            <text data-testid="todo-count" className="text-sm text-muted">{t('todo.itemsLeft', { count: active })}</text>
            <SegmentedControl
              data-testid="todo-filter"
              label={t('todo.filter')}
              size="sm"
              value={filter}
              items={filters.map(filter => ({ ...filter, label: t(filter.label), disabled: blocked }))}
              onChange={value => actions.setFilter({ filter: value })}
            />
            {completed > 0 && (
              <Button variant="ghost" data-testid="todo-clear-completed" label={t('todo.clearCompleted')} disabled={blocked} onClick={actions.clearCompleted} />
            )}
          </view>
        )}
      </view>
    </page>
  );
}
