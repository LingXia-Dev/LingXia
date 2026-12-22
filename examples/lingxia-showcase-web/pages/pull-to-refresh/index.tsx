import { useView } from '@lingxia/webview/react';
import type page from './index.ts';
import '../../tailwind.css';
import type { PageConfig } from '@lingxia/webview';

export const config = {
  title: { message: 'title.pulltorefresh' },
  pullToRefresh: true,
} satisfies PageConfig;

// Enough rows to scroll on a phone, so a pull below the top scrolls instead.
const ROWS = Array.from({ length: 24 }, (_, i) => i + 1);

export default function PullDownRefreshPage() {
  const { data, actions } = useView<typeof page>();
  const { startRefresh, stopRefresh } = actions;
  const { refreshCount, lastRefreshTime, isRefreshing } = data;

  return (
    <div className="min-h-screen bg-canvas" data-testid="pull-refresh-page">
      <div className="px-4 py-6 pb-12 space-y-4">

        {/* Header Info Card */}
        <div className="bg-surface rounded-xl shadow-sm border border-line overflow-hidden">
          <div className="px-4 py-5 text-center">
            <div className="w-12 h-12 mx-auto mb-3 text-accent">
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5">
                <path d="M4 4v5h.582m15.356 2A8.001 8.001 0 004.582 9m0 0H9m11 11v-5h-.581m0 0a8.003 8.003 0 01-15.357-2m15.357 2H15"/>
              </svg>
            </div>
            <div className="text-base text-text font-medium mb-2">
              Pull Down Refresh Demo
            </div>
            <div className="text-sm text-muted">
              Pull down on this page to trigger refresh, or use the buttons below to control it programmatically.
            </div>
          </div>
        </div>

        {/* Status Card */}
        <div className="bg-surface rounded-xl shadow-sm border border-line overflow-hidden">
          <div className="px-4 py-3 border-b border-line">
            <h3 className="text-base font-medium text-text">Refresh Status</h3>
          </div>
          <div className="px-4 py-4 space-y-3">
            <div className="flex items-center justify-between">
              <span className="text-sm text-muted">Status</span>
              <span data-testid="pull-refresh-status" className={`text-sm font-medium ${isRefreshing ? 'text-accent' : 'text-success'}`}>
                {isRefreshing ? 'Refreshing...' : 'Idle'}
              </span>
            </div>
            <div className="flex items-center justify-between">
              <span className="text-sm text-muted">Refresh Count</span>
              <span data-testid="pull-refresh-count" className="text-sm font-medium text-text">{refreshCount}</span>
            </div>
            <div className="flex items-center justify-between">
              <span className="text-sm text-muted">Last Refresh</span>
              <span className="text-sm font-medium text-text">
                {lastRefreshTime || 'Never'}
              </span>
            </div>
          </div>
        </div>

        {/* API Controls */}
        <div className="bg-surface rounded-xl shadow-sm border border-line overflow-hidden">
          <div className="px-4 py-3 border-b border-line">
            <h3 className="text-base font-medium text-text">API Controls</h3>
            <p className="text-sm text-muted mt-1">Control refresh programmatically</p>
          </div>
          <div className="p-4 space-y-3">
            <button
              data-testid="pull-refresh-start"
              onClick={() => startRefresh()}
              disabled={isRefreshing}
              className={`w-full py-3 px-4 rounded-lg text-sm font-medium transition-colors ${
                isRefreshing
                  ? 'bg-neutral-soft text-faint cursor-not-allowed'
                  : 'bg-accent-solid hover:bg-accent-solid-hover text-on-accent-solid'
              }`}
            >
              page.refresh()
            </button>
            <button
              data-testid="pull-refresh-stop"
              onClick={() => stopRefresh()}
              className="w-full bg-neutral-soft text-text py-3 px-4 rounded-lg text-sm font-medium transition-colors"
            >
              Finish refresh
            </button>
          </div>
        </div>

        {/* Sample rows */}
        <div className="bg-surface rounded-xl shadow-sm border border-line overflow-hidden">
          <div className="px-4 py-3 border-b border-line">
            <h3 className="text-base font-medium text-text">Sample Rows</h3>
            <p className="text-sm text-muted mt-1">Scroll the page: a pull refreshes only from the top</p>
          </div>
          {ROWS.map((row) => (
            <div key={row} data-testid="pull-refresh-row" className="px-4 py-3 border-b border-line text-sm text-text">
              Row {row}
            </div>
          ))}
        </div>

      </div>
    </div>
  );
}
