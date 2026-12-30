import { t, useLocal } from '@lingxia/view';
import type { View } from './$types';

export function render({ data, actions }: View) {
  const draft = useLocal('');
  const add = () => {
    actions.add({ text: draft.value });
    draft.set('');
  };
  return (
    <page title={t('packing.title')} className="p-4 gap-3 bg-canvas">
      {data.items.map(item => (
        <button key={item.id} onClick={() => actions.toggle({ id: item.id })}
          className="flex-row justify-between p-4 rounded-xl bg-surface active:opacity-80">
          <text className={item.done ? 'text-muted line-through' : 'font-medium'}>
            {item.text}
          </text>
          <text className="text-accent">{item.done ? '✓' : ''}</text>
        </button>
      ))}
      <view className="flex-row gap-2">
        <input bind={draft} onSubmit={add} aria-label={t('packing.new')} placeholder={t('packing.hint')}
          className="flex-1 px-3 py-2 rounded-lg border border-line-strong placeholder:text-muted" />
        <button onClick={add} disabled={!draft.value}
          className="px-4 py-2 rounded-lg bg-accent-solid text-on-accent-solid">
          {t('packing.add')}
        </button>
      </view>
    </page>
  );
}
