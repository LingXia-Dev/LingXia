import React from 'react';
import { useView } from '@lingxia/webview/react';
import '../../app.css';
import type page from './index.ts';
import type { PageConfig } from '@lingxia/webview';

export const config = { navigationBar: 'none' } satisfies PageConfig;

export default function HomePage() {
  const { data, actions } = useView<typeof page>();
  const [name, setName] = React.useState('');
  const submit = () => name.trim() && actions.greet({ name: name.trim() });

  return (
    <main className="page">
      <section className="card">
        <h1>Hello, LingXia</h1>
        <div className="form">
          <input
            className="input"
            data-testid="home-name"
            value={name}
            placeholder="Enter your name"
            onChange={e => setName(e.target.value)}
            onKeyDown={e => e.key === 'Enter' && submit()}
          />
          <button className="btn" data-testid="home-greet" onClick={submit} disabled={!name.trim()}>
            Say Hello
          </button>
        </div>
        {data.greeting && <p className="greeting" data-testid="home-greeting">{data.greeting}</p>}
        <button className="link" onClick={() => actions.openSite()}>
          lingxia.app →
        </button>
      </section>
    </main>
  );
}
