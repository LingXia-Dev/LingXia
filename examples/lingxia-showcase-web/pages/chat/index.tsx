import React, { useState, useRef, useEffect } from 'react';
import * as echarts from 'echarts';
import { useEnv, useAction, useView, type DeepReadonly } from '@lingxia/webview/react';
import type page from './index.ts';
import type { ChartData, Message } from './index.ts';
import {
  chartAxisColors,
  getResolvedTheme,
  subscribeTheme,
  type ChartAxisColors,
  type ResolvedTheme,
} from '../../shared/lib/theme';
import '../../tailwind.css';
import type { PageConfig } from '@lingxia/webview';

export const config = { title: 'AI Chat', homeButton: 'hidden' } satisfies PageConfig;

const PALETTE = ['#3b82f6', '#8b5cf6', '#10b981', '#f59e0b', '#ef4444', '#06b6d4'];

// ECharts paints into SVG it owns, so the theme is passed in as resolved values.
function buildOption(data: DeepReadonly<ChartData>, axis: ChartAxisColors): echarts.EChartsOption {
  const labels = data.series.map((s) => s.label);
  const values = data.series.map((s) => s.value);

  if (data.kind === 'pie') {
    return {
      color: PALETTE,
      tooltip: { trigger: 'item', formatter: '{b}: {d}%' },
      legend: {
        bottom: 0,
        textStyle: { fontSize: 11, color: axis.label },
        icon: 'circle',
        itemWidth: 8,
        itemHeight: 8,
        itemGap: 12,
      },
      series: [
        {
          type: 'pie',
          radius: ['40%', '68%'],
          center: ['50%', '44%'],
          data: data.series.map((s) => ({ name: s.label, value: s.value })),
          label: { show: false },
          emphasis: {
            label: { show: true, fontSize: 13, fontWeight: 'bold' as const },
            scale: true,
            scaleSize: 5,
          },
          animationType: 'scale',
          animationEasing: 'elasticOut' as const,
        },
      ],
    };
  }

  const isLine = data.kind === 'line';
  return {
    color: PALETTE,
    grid: { top: 10, right: 10, bottom: 24, left: 10, containLabel: true },
    tooltip: { trigger: 'axis', axisPointer: { type: 'shadow' } },
    xAxis: {
      type: 'category',
      data: labels,
      axisLine: { lineStyle: { color: axis.line } },
      axisTick: { show: false },
      axisLabel: { fontSize: 11, color: axis.label },
    },
    yAxis: {
      type: 'value',
      splitLine: { lineStyle: { color: axis.split, type: 'dashed' } },
      axisLabel: { fontSize: 11, color: axis.label },
      axisLine: { show: false },
      axisTick: { show: false },
    },
    series: [
      {
        type: isLine ? 'line' : 'bar',
        data: values,
        smooth: isLine ? 0.4 : false,
        symbolSize: isLine ? 6 : undefined,
        areaStyle: isLine
          ? {
              color: new echarts.graphic.LinearGradient(0, 0, 0, 1, [
                { offset: 0, color: 'rgba(59,130,246,0.22)' },
                { offset: 1, color: 'rgba(59,130,246,0)' },
              ]),
            }
          : undefined,
        lineStyle: isLine ? { width: 2.5 } : undefined,
        itemStyle: { borderRadius: isLine ? undefined : [4, 4, 0, 0] },
        barMaxWidth: 36,
      },
    ],
  };
}

function ChartCard({ data }: { data: DeepReadonly<ChartData> }) {
  const containerRef = useRef<HTMLDivElement>(null);
  const [theme, setTheme] = useState<ResolvedTheme>(getResolvedTheme);

  useEffect(() => subscribeTheme(setTheme), []);

  useEffect(() => {
    if (!containerRef.current) return;
    const chart = echarts.init(containerRef.current, null, { renderer: 'svg' });
    chart.setOption(buildOption(data, chartAxisColors()));
    return () => chart.dispose();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [theme]);

  const height = data.kind === 'pie' ? 210 : 180;

  return (
    <div className="mt-3 rounded-2xl overflow-hidden bg-surface-sunken border border-line shadow-sm animate-chart-in">
      <p className="text-[10px] font-semibold tracking-widest uppercase text-faint px-3.5 pt-3 pb-0.5">
        {data.title}
      </p>
      <div ref={containerRef} style={{ width: '100%', height }} />
    </div>
  );
}

interface StreamState {
  text: string;
  chart?: DeepReadonly<ChartData>;
}

const HINTS = [
  'Tell me about LingXia streaming',
  'Show me some data',
  'How does the bridge protocol work?',
];

function EmptyState() {
  return (
    <div className="flex-1 flex flex-col items-center justify-center gap-3 px-8 text-center">
      <div className="w-16 h-16 rounded-2xl bg-surface shadow flex items-center justify-center">
        <svg viewBox="0 0 24 24" fill="none" className="w-8 h-8 text-accent" stroke="currentColor" strokeWidth="1.5">
          <path
            strokeLinecap="round"
            strokeLinejoin="round"
            d="M8.625 12a.375.375 0 11-.75 0 .375.375 0 01.75 0zm0 0H8.25m4.125 0a.375.375 0 11-.75 0 .375.375 0 01.75 0zm0 0H12m4.125 0a.375.375 0 11-.75 0 .375.375 0 01.75 0zm0 0h-.375M21 12c0 4.556-4.03 8.25-9 8.25a9.764 9.764 0 01-2.555-.337A5.972 5.972 0 015.41 20.97a5.969 5.969 0 01-.474-.065 4.48 4.48 0 00.978-2.025c.09-.457-.133-.901-.467-1.226C3.93 16.178 3 14.189 3 12c0-4.556 4.03-8.25 9-8.25s9 3.694 9 8.25z"
          />
        </svg>
      </div>
      <div>
        <p className="text-base font-semibold text-text">AI Chat</p>
        <p className="text-sm text-muted mt-1">
          Streaming demo &mdash; text &amp; chart artifacts via LingXia bridge.
        </p>
      </div>
      <div className="flex flex-col gap-2 w-full mt-2">
        {HINTS.map((hint) => (
          <div
            key={hint}
            className="text-sm text-accent bg-accent-soft rounded-xl px-4 py-2.5 text-left"
          >
            {hint}
          </div>
        ))}
      </div>
    </div>
  );
}

function AIAvatar() {
  return (
    <div className="w-7 h-7 rounded-full bg-linear-to-br from-violet-500 to-blue-600 shrink-0 flex items-center justify-center mt-0.5">
      <svg viewBox="0 0 24 24" fill="white" className="w-3.5 h-3.5">
        <path d="M12 2a10 10 0 110 20A10 10 0 0112 2zm0 2a8 8 0 100 16A8 8 0 0012 4zm-1 5h2v2h-2V9zm0 4h2v6h-2v-6z" />
      </svg>
    </div>
  );
}

function MessageBubble({ message }: { message: DeepReadonly<Message> }) {
  if (message.role === 'user') {
    return (
      <div className="flex justify-end" data-testid="stream-message" data-role="user">
        <div
          className="max-w-[78%] px-4 py-2.5 rounded-3xl rounded-br-md bg-accent-solid text-on-accent-solid text-sm leading-relaxed"
          style={{ wordBreak: 'break-word' }}
        >
          {message.content}
        </div>
      </div>
    );
  }

  return (
    <div className="flex justify-start" data-testid="stream-message" data-role="assistant">
      <div className="flex items-start gap-2 max-w-[90%]">
        <AIAvatar />
        <div
          className="px-4 py-2.5 rounded-3xl rounded-bl-md bg-surface border border-line text-text text-sm leading-relaxed shadow-sm"
          style={{ wordBreak: 'break-word' }}
        >
          {message.content || <span className="text-faint italic">...</span>}
          {message.chart && <ChartCard data={message.chart} />}
        </div>
      </div>
    </div>
  );
}

function StreamingBubble({ state }: { state: StreamState }) {
  const showCursor = !state.chart;

  return (
    <div className="flex justify-start" data-testid="stream-live">
      <div className="flex items-start gap-2 max-w-[90%]">
        <AIAvatar />
        <div
          className="px-4 py-2.5 rounded-3xl rounded-bl-md bg-surface border border-line text-text text-sm leading-relaxed shadow-sm"
          style={{ wordBreak: 'break-word' }}
        >
          {state.text ? (
            <>
              {state.text}
              {showCursor && (
                <span className="inline-block w-0.5 h-[1.1em] bg-accent ml-0.5 align-middle animate-blink" />
              )}
            </>
          ) : (
            <span className="text-faint italic">
              ...
              <span className="inline-block w-0.5 h-[1.1em] bg-accent ml-0.5 align-middle animate-blink" />
            </span>
          )}
          {state.chart && <ChartCard data={state.chart} />}
        </div>
      </div>
    </div>
  );
}

function InputBar({
  value,
  onChange,
  onSend,
  onStop,
  streaming,
}: {
  value: string;
  onChange: (v: string) => void;
  onSend: () => void;
  onStop: () => void;
  streaming: boolean;
}) {
  const textareaRef = useRef<HTMLTextAreaElement>(null);

  const autoResize = () => {
    const el = textareaRef.current;
    if (!el) return;
    el.style.height = 'auto';
    el.style.height = Math.min(el.scrollHeight, 120) + 'px';
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      onSend();
    }
  };

  return (
    <div
      className="bg-surface border-t border-line px-3 py-3 flex items-end gap-2"
      // The page's tab bar inset already covers the system area.
      style={{ paddingBottom: 'max(12px, calc(env(safe-area-inset-bottom) - var(--lx-page-chrome-bottom-inset)))' }}
    >
      <div className="flex-1 bg-neutral-soft rounded-2xl px-3.5 py-2.5 flex items-end gap-2">
        <textarea
          data-testid="stream-input"
          data-controlled-value={value}
          ref={textareaRef}
          value={value}
          onChange={(e) => { onChange(e.target.value); autoResize(); }}
          onKeyDown={handleKeyDown}
          placeholder="Message..."
          rows={1}
          disabled={streaming}
          className="flex-1 bg-transparent text-sm text-text placeholder:text-faint outline-hidden resize-none leading-relaxed"
          style={{ maxHeight: '120px', minHeight: '22px' }}
        />
      </div>

      {streaming ? (
        <button
          data-testid="stream-stop"
          onClick={onStop}
          className="w-9 h-9 shrink-0 rounded-full bg-text flex items-center justify-center active:opacity-70"
        >
          <div className="w-3 h-3 bg-surface rounded-sm" />
        </button>
      ) : (
        <button
          data-testid="stream-send"
          onClick={onSend}
          disabled={!value.trim()}
          className="w-9 h-9 shrink-0 rounded-full bg-accent-solid flex items-center justify-center active:opacity-70 disabled:opacity-30 disabled:cursor-not-allowed"
        >
          <svg viewBox="0 0 24 24" fill="white" className="w-4 h-4" style={{ marginBottom: '1px' }}>
            <path d="M12 4l8 8H14v8h-4v-8H4l8-8z" />
          </svg>
        </button>
      )}
    </div>
  );
}

// SVG path for a menu row icon.
function MenuIcon({ d }: { d: string }) {
  return (
    <svg viewBox="0 0 24 24" fill="none" className="w-3.5 h-3.5 text-muted" stroke="currentColor" strokeWidth="2">
      <path strokeLinecap="round" strokeLinejoin="round" d={d} />
    </svg>
  );
}

const TERMINAL_ICON = 'M4 5h16v14H4zM7 9l3 3-3 3M12 15h5';
const BROWSER_ICON = 'M12 3a9 9 0 100 18 9 9 0 000-18zM3.6 9h16.8M3.6 15h16.8M12 3c2.5 2.4 3.75 5.4 3.75 9S14.5 18.6 12 21c-2.5-2.4-3.75-5.4-3.75-9S9.5 5.4 12 3z';

// The terminal is a surface the host declares; the Runner declares none.
function ToolsMenu({
  showTerminal,
  onOpenBrowser,
  onOpenTerminal,
}: {
  showTerminal: boolean;
  onOpenBrowser: () => void;
  onOpenTerminal: () => void;
}) {
  const [open, setOpen] = useState(false);

  return (
    <div className="relative">
      <button
        onClick={() => setOpen((v) => !v)}
        title="Tools"
        className="w-7 h-7 bg-surface rounded-full shadow-sm flex items-center justify-center active:opacity-70"
      >
        <svg viewBox="0 0 24 24" fill="none" className="w-4 h-4 text-text" stroke="currentColor" strokeWidth="1.8">
          <path strokeLinecap="round" strokeLinejoin="round" d="M14.7 6.3a4 4 0 00-5.2 5.2L3 18l3 3 6.5-6.5a4 4 0 005.2-5.2l-2.6 2.6-2.5-.6-.6-2.5 2.6-2.6z" />
        </svg>
      </button>
      {open && (
        <>
          <div className="fixed inset-0 z-10" onClick={() => setOpen(false)} />
          <div className="absolute right-0 top-9 z-20 bg-surface rounded-xl shadow-lg border border-line py-1 w-44">
            <button
              onClick={() => {
                setOpen(false);
                onOpenBrowser();
              }}
              className="w-full flex items-center gap-2 px-3 py-2 text-sm text-text hover:bg-surface-sunken active:bg-neutral-soft"
            >
              <MenuIcon d={BROWSER_ICON} />
              New browser tab
            </button>
            {showTerminal && (
              <>
                <div className="my-1 border-t border-line" />
                <button
                  onClick={() => {
                    setOpen(false);
                    onOpenTerminal();
                  }}
                  className="w-full flex items-center gap-2 px-3 py-2 text-sm text-text hover:bg-surface-sunken active:bg-neutral-soft"
                >
                  <MenuIcon d={TERMINAL_ICON} />
                  Terminal
                </button>
              </>
            )}
          </div>
        </>
      )}
    </div>
  );
}

export default function ChatPage() {
  // The Tools menu is for desktop hosts; its dockable terminal is a
  // host-declared surface the LingXia Runner does not provide.
  const { runner } = useEnv();
  const { data, actions } = useView<typeof page>();
  const { desktopHost } = data;

  const { messages } = data;
  const [inputText, setInputText] = useState('');
  const scrollRef = useRef<HTMLDivElement>(null);

  const [streamState, setStreamState] = useState<StreamState>({ text: '' });
  const chat = useAction(actions.onSend, {
    onData: (chunk) =>
      setStreamState((acc) => {
        if (chunk.type === 'token')    return { ...acc, text: acc.text + chunk.token };
        if (chunk.type === 'artifact') return { ...acc, chart: chunk.chart };
        return acc;
      }),
  });
  const streaming = chat.pending;

  useEffect(() => {
    const el = scrollRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [messages, streamState]);

  const handleSend = () => {
    const text = inputText.trim();
    if (!text || streaming) return;
    setInputText('');
    setStreamState({ text: '' });
    chat.run({ text });
  };


  return (
    <div
      className="flex flex-col bg-neutral-soft"
      style={{ height: '100vh', paddingBottom: 'var(--lx-page-chrome-bottom-inset)' }}
      data-testid="stream-page"
    >
      <div className="absolute top-3 right-4 z-10 flex items-center gap-2">
        <button
          onClick={() => actions.onOpenAbout()}
          className="text-xs text-accent px-3 py-1 bg-surface rounded-full shadow-sm active:opacity-70"
        >
          About
        </button>
        {messages.length > 0 && !streaming && (
          <button
            onClick={() => actions.onClear()}
            className="text-xs text-accent px-3 py-1 bg-surface rounded-full shadow-sm active:opacity-70"
          >
            Clear
          </button>
        )}
        {desktopHost && (
          <ToolsMenu
            showTerminal={!runner}
            onOpenBrowser={() => actions.onOpenBrowser()}
            onOpenTerminal={() => actions.onOpenTerminal()}
          />
        )}
      </div>

      <div ref={scrollRef} className="flex-1 overflow-y-auto px-4 py-4">
        {messages.length === 0 && !streaming ? (
          <EmptyState />
        ) : (
          <div className="flex flex-col gap-3">
            {messages.map((msg) => (
              <MessageBubble key={msg.id} message={msg} />
            ))}
            {streaming && <StreamingBubble state={streamState} />}
          </div>
        )}
      </div>

      <InputBar
        value={inputText}
        onChange={setInputText}
        onSend={handleSend}
        onStop={() => chat.cancel()}
        streaming={streaming}
      />
    </div>
  );
}
