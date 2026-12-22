import React from 'react';
import { useText, useView } from '@lingxia/webview/react';
import '../../app.css';
import type page from './index.ts';
import type { PageConfig } from '@lingxia/webview';

export const config = { navigationBar: 'none' } satisfies PageConfig;

export default function PluginPage() {
  const { data, actions } = useView<typeof page>();
  const t = useText();
  const [note, setNote] = React.useState('');

  return (
    <main className="page">
      <section className="card">
        <h1 data-testid="plugin-title">{{APP_DISPLAY_NAME}}</h1>
        <p data-testid="plugin-prompt">{data.prompt || t('flow.prompt')}</p>
        <div className="form">
          <input
            className="input"
            data-testid="plugin-note"
            aria-label={t('flow.note')}
            value={note}
            placeholder={t('flow.notePlaceholder')}
            onChange={e => setNote(e.target.value)}
          />
          <button className="btn" data-testid="plugin-confirm" onClick={() => actions.confirm({ note })}>
            {t('flow.confirm')}
          </button>
          <button className="link" data-testid="plugin-cancel" onClick={() => actions.cancel()}>
            {t('flow.cancel')}
          </button>
        </div>
      </section>
    </main>
  );
}
