import React from 'react';
import { useView } from '@lingxia/webview/react';
import '../../app.css';
import type page from './index.ts';
import type { PageConfig } from '@lingxia/logic';

export const config = { navigationBar: 'none' } satisfies PageConfig;

export default function PluginPage() {
  const { data, actions } = useView<typeof page>();
  const [note, setNote] = React.useState('');

  return (
    <main className="page">
      <section className="card">
        <h1 data-testid="plugin-title">{{APP_DISPLAY_NAME}}</h1>
        <p data-testid="plugin-prompt">{data.prompt}</p>
        <div className="form">
          <input
            className="input"
            data-testid="plugin-note"
            aria-label="Note"
            value={note}
            placeholder="Optional note to return"
            onChange={e => setNote(e.target.value)}
          />
          <button className="btn" data-testid="plugin-confirm" onClick={() => actions.confirm({ note })}>
            Confirm
          </button>
          <button className="link" data-testid="plugin-cancel" onClick={() => actions.cancel()}>
            Cancel
          </button>
        </div>
      </section>
    </main>
  );
}
