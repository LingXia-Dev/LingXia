import { useState } from 'react';
import { useChannel, useView } from '@lingxia/webview/react';
import type page from './index.ts';
import '../../tailwind.css';
import type { PageConfig } from '@lingxia/webview';

export const config = { title: { message: 'title.channel' } } satisfies PageConfig;

interface TickerSnapshot {
  symbol: string;
  price: number;
  change: number;
  timestamp: number;
}

export default function ChannelPage() {
  const { actions } = useView<typeof page>();

  const [symbols, setSymbols] = useState<string[]>([]);
  const [active, setActive] = useState('');
  const [history, setHistory] = useState<TickerSnapshot[]>([]);
  const [latest, setLatest] = useState<TickerSnapshot | null>(null);

  const session = useChannel(actions.tickerSession, {
    onData: (msg) => {
      if (msg.type === 'init') {
        setSymbols([...msg.symbols]);
        setActive(msg.active);
        setHistory([]);
        setLatest(null);
      }
      if (msg.type === 'tick') {
        const snap: TickerSnapshot = {
          symbol: msg.symbol,
          price: msg.price,
          change: msg.change,
          timestamp: msg.timestamp,
        };
        setLatest(snap);
        setHistory((prev) => [...prev.slice(-29), snap]);
      }
    },
  });

  const switchSymbol = (symbol: string) => {
    if (symbol === active || session.status !== 'connected') return;
    setActive(symbol);
    setHistory([]);
    setLatest(null);
    session.send({ type: 'subscribe', symbol });
  };

  const changeColor = latest
    ? latest.change > 0
      ? 'text-success'
      : latest.change < 0
        ? 'text-danger'
        : 'text-muted'
    : 'text-muted';

  const changePrefix = latest && latest.change > 0 ? '+' : '';

  return (
    <div className="min-h-screen bg-canvas px-4 py-6" data-testid="channel-page">
      {/* Connection status */}
      <div className="flex items-center gap-2 mb-4">
        <div
          className={`w-2 h-2 rounded-full ${
            session.status === 'connected' ? 'bg-success' : session.status === 'connecting' ? 'bg-warning' : 'bg-text-faint'
          }`}
        />
        <span className="text-xs text-muted" data-testid="channel-status">
          {session.status === 'connected' ? 'Connected' : session.status === 'connecting' ? 'Connecting...' : 'Disconnected'}
        </span>
      </div>

      {/* Symbol tabs */}
      <div className="flex gap-2 mb-6 overflow-x-auto">
        {symbols.map((sym) => (
          <button
            key={sym}
            data-testid="channel-symbol"
            data-symbol={sym}
            onClick={() => switchSymbol(sym)}
            className={`px-4 py-2 rounded-full text-sm font-medium transition-colors ${
              sym === active
                ? 'bg-accent-solid text-on-accent-solid'
                : 'bg-surface text-text border border-line'
            }`}
          >
            {sym}
          </button>
        ))}
      </div>

      {/* Price card */}
      <div className="bg-surface rounded-2xl shadow-sm border border-line p-6 mb-6">
        <p className="text-xs font-medium text-faint uppercase tracking-wider mb-1" data-testid="channel-active">{active || '---'}</p>
        <div className="flex items-baseline gap-3">
          <span className="text-4xl font-bold text-text" data-testid="channel-price">
            {latest ? `$${latest.price.toFixed(2)}` : '---'}
          </span>
          {latest && (
            <span className={`text-lg font-semibold ${changeColor}`}>
              {changePrefix}{latest.change.toFixed(2)}
            </span>
          )}
        </div>
        {latest && (
          <p className="text-xs text-faint mt-1">
            {new Date(latest.timestamp).toLocaleTimeString()}
          </p>
        )}
      </div>

      {/* Tick history */}
      <div className="bg-surface rounded-2xl shadow-sm border border-line overflow-hidden">
        <div className="px-4 py-3 border-b border-line">
          <p className="text-xs font-semibold text-muted uppercase tracking-wider">Recent Ticks</p>
        </div>
        <div className="max-h-64 overflow-y-auto">
          {history.length === 0 ? (
            <p className="px-4 py-6 text-sm text-faint text-center">Waiting for data...</p>
          ) : (
            <div className="divide-y divide-line">
              {[...history].reverse().map((tick, i) => {
                const color =
                  tick.change > 0 ? 'text-success' : tick.change < 0 ? 'text-danger' : 'text-muted';
                const prefix = tick.change > 0 ? '+' : '';
                return (
                  <div key={i} className="px-4 py-2.5 flex items-center justify-between">
                    <span className="text-sm text-text font-mono">${tick.price.toFixed(2)}</span>
                    <div className="flex items-center gap-3">
                      <span className={`text-sm font-medium ${color}`}>
                        {prefix}{tick.change.toFixed(2)}
                      </span>
                      <span className="text-xs text-faint">
                        {new Date(tick.timestamp).toLocaleTimeString()}
                      </span>
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      </div>

      {/* Actions */}
      <div className="mt-6 flex gap-3">
        <button
          data-testid="channel-disconnect"
          onClick={() => session.close()}
          disabled={session.status !== 'connected'}
          className="flex-1 py-3 rounded-xl text-sm font-medium bg-neutral-soft text-text disabled:opacity-40"
        >
          Disconnect
        </button>
        <button
          data-testid="channel-reconnect"
          onClick={() => void session.connect()}
          disabled={session.status === 'connected' || session.status === 'connecting'}
          className="flex-1 py-3 rounded-xl text-sm font-medium bg-accent-solid text-on-accent-solid disabled:opacity-40"
        >
          Reconnect
        </button>
      </div>

      {session.error && (
        <p className="mt-3 text-xs text-danger text-center">
          Error: {session.error.code} {session.error.message && `\u2014 ${session.error.message}`}
        </p>
      )}
    </div>
  );
}
