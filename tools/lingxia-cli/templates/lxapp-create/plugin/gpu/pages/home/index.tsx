import { t, useAction, useLocal } from '@lingxia/view';
import type { View } from './$types';
import type { PageConfig } from '@lingxia/view';

export const config = { navigationBar: 'none' } satisfies PageConfig;

export function render({ data, actions }: View) {
  const note = useLocal('');
  const confirm = useAction(actions.confirm);
  const cancel = useAction(actions.cancel);
  const busy = confirm.pending || cancel.pending;

  return (
    <page className="p-6 gap-4">
      <text data-testid="plugin-title" translate="no" className="text-2xl font-semibold">{{APP_DISPLAY_NAME}}</text>
      <text data-testid="plugin-prompt" className="text-sm text-muted">{data.prompt || t('flow.prompt')}</text>
      <input
        data-testid="plugin-note"
        aria-label={t('flow.note')}
        placeholder={t('flow.notePlaceholder')}
        bind={note}
        className="min-h-11 px-4 rounded-lg border border-line-strong bg-surface-sunken"
      />
      <button
        data-testid="plugin-confirm"
        onClick={() => confirm.run({ note: note.value })}
        disabled={busy}
        className="min-h-11 rounded-lg bg-accent items-center justify-center"
      >
        <text className="text-on-accent font-medium">{t('flow.confirm')}</text>
      </button>
      <button
        data-testid="plugin-cancel"
        onClick={() => cancel.run()}
        disabled={busy}
        className="min-h-11 rounded-lg bg-surface-sunken items-center justify-center"
      >
        <text className="text-muted">{t('flow.cancel')}</text>
      </button>
    </page>
  );
}
