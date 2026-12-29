import { useView } from '@lingxia/webview/react';
import type page from './index.ts';
import type { DemoPage } from './index.ts';
import '../../tailwind.css';
import type { PageConfig } from '@lingxia/webview';

export const config = { title: { message: 'title.home' } } satisfies PageConfig;

interface Demo {
  page: DemoPage;
  title: string;
  detail: string;
}

const GROUPS: { title: string; demos: Demo[] }[] = [
  {
    title: 'Media',
    demos: [
      { page: 'video', title: 'Video', detail: 'The WebView’s own <video> element' },
      { page: 'canvas', title: 'Canvas', detail: 'The View’s canvas: paint, paintFrame and a ref' },
    ],
  },
  {
    title: 'Bridge',
    demos: [
      { page: 'actions', title: 'Actions', detail: 'Call page Logic: values, state, pending, errors, a stream' },
      { page: 'chat', title: 'Chat', detail: 'A stream: an async generator action, cancellable' },
      { page: 'channel', title: 'Channel', detail: 'A two-way session: live ticks and commands' },
      { page: 'bridge-repro', title: 'Bridge under load', detail: 'Bootstrap, echo and a gap-free tick stream' },
    ],
  },
  {
    title: 'Page',
    demos: [
      { page: 'pull-to-refresh', title: 'Pull to Refresh', detail: 'Native pull over a web page' },
    ],
  },
];

export default function HomePage() {
  const { actions } = useView<typeof page>();
  return (
    <div
      className="min-h-screen bg-canvas"
      style={{ paddingBottom: 'var(--lx-page-chrome-bottom-inset)' }}
      data-testid="home-page"
    >
      <div className="px-4 py-5 pb-12 space-y-5">
        <div>
          <div className="text-xl font-semibold text-text">LingXia Showcase (WebView)</div>
          <div className="text-sm text-muted mt-1">What a WebView page can show: the bridge, media, page chrome.</div>
        </div>
        {GROUPS.map((group) => (
          <section key={group.title} className="space-y-2">
            <h2 className="px-1 text-xs font-semibold uppercase tracking-wider text-muted">{group.title}</h2>
            <div className="bg-surface rounded-xl shadow-sm border border-line overflow-hidden divide-y divide-line">
              {group.demos.map((demo) => (
                <button
                  key={demo.page}
                  type="button"
                  onClick={() => actions.open({ page: demo.page })}
                  data-testid={`home-${demo.page}`}
                  className="w-full text-left px-4 py-3.5 flex items-center justify-between active:bg-surface-sunken"
                >
                  <div>
                    <div className="text-sm font-medium text-text">{demo.title}</div>
                    <div className="text-xs text-muted">{demo.detail}</div>
                  </div>
                  <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" className="w-5 h-5 text-faint">
                    <path d="M9 18l6-6-6-6" />
                  </svg>
                </button>
              ))}
            </div>
          </section>
        ))}
      </div>
    </div>
  );
}
