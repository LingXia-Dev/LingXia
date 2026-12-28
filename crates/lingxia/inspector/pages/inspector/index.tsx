// LingXia Runner Inspector — shared GPU page for macOS & Windows.
// Unified Network (View + Logic) and Console (View + Logic + Native) DevTools.
import {
  List,
  cx,
  keyCaps,
  useEditor,
  useEnv,
  useKeyCommand,
  useList,
  useLocal,
} from '@lingxia/view';
import { MockPanel, type MockActions, type MockData } from './mock';

type HeaderPair = { name: string; value: string };

type NetSortCol = 'status' | 'method' | 'source' | 'name' | 'size' | 'duration';

type NetRow = {
  id: string;
  source: 'view' | 'logic';
  origin: string;
  answer?: string;
  answeredBy?: string;
  kind: string;
  owner?: string | null;
  method: string;
  host: string;
  path: string;
  url: string;
  status: number | null;
  statusLabel: string;
  statusClass: 'ok' | 'redirect' | 'warn' | 'err' | 'pending' | 'neutral';
  outcome: string;
  durationMs: number | null;
  durationLabel: string;
  sizeBytes: number;
  sizeLabel: string;
  timeLabel: string;
  isError: boolean;
  isCached?: boolean;
  isImage?: boolean;
  startPct: number;
  setupPct?: number;
  sendPct?: number;
  ttfbPct: number;
  downloadPct: number;
};

type NetDetail = {
  id: string;
  source: 'view' | 'logic';
  origin: string;
  answer?: string;
  answeredBy?: string;
  kind: string;
  owner: string | null;
  pagePath: string | null;
  method: string;
  url: string;
  host: string;
  path: string;
  status: number | null;
  statusLabel: string;
  statusClass: 'ok' | 'redirect' | 'warn' | 'err' | 'pending' | 'neutral';
  httpVersion: string | null;
  remoteAddr?: string | null;
  connectionReused?: boolean;
  outcome: string;
  error: string | null;
  timeLabel: string;
  dnsMs?: number | null;
  connectMs?: number | null;
  tlsMs?: number | null;
  requestSentMs?: number | null;
  waitingMs?: number | null;
  ttfbMs: number | null;
  downloadMs: number | null;
  durationMs: number | null;
  durationLabel: string;
  requestBytes: number;
  requestSizeLabel: string;
  responseBytes: number;
  responseSizeLabel: string;
  contentType: string | null;
  responseDecoded: string | null;
  canReplay?: boolean;
  imagePreviewUrl?: string | null;
  imageMime?: string | null;
  requestHeaders: HeaderPair[];
  responseHeaders: HeaderPair[];
  queryParams: HeaderPair[];
  requestBody: unknown;
  requestBodyPretty: string | null;
  requestBodyRaw: string | null;
  requestBodyIsJson: boolean;
  requestBodyCopyable?: boolean;
  requestBodyTruncated: boolean;
  responseBody: unknown;
  responseBodyPretty: string | null;
  responseBodyRaw: string | null;
  responseBodyIsJson: boolean;
  responseBodyCopyable?: boolean;
  responseBodyTruncated: boolean;
  bodyNote: string | null;
  events: unknown[];
  eventCount: number;
};

type LogRow = {
  id: number;
  timeLabel: string;
  source: 'view' | 'logic' | 'native';
  level: 'error' | 'warn' | 'info' | 'debug' | 'verbose';
  tag: string;
  appid: string | null;
  path: string | null;
  target: string | null;
  message: string;
  repeat: number;
  headline?: string;
  stack?: string;
  stackLines?: number;
  topFrame?: string;
  json?: unknown;
  jsonPrefix?: string | null;
  jsonSummary?: string;
};

type InspectorData = {
  tab: 'network' | 'console' | 'mock';
  preserveLog: boolean;
  autoScroll: boolean;
  detailTab: 'headers' | 'payload' | 'response' | 'timing' | 'events';
  payloadMode: 'pretty' | 'raw';
  responseMode: 'pretty' | 'raw';
  splitRatio: number;
  selectedRequestId: string | null;
  netFilter: {
    source: string;
    status: string;
    query: string;
    searchBodies?: boolean;
    sortBy?: string;
    sortDir?: string;
  };
  logFilter: {
    source: string;
    app?: string;
    levels: string[];
    query: string;
    regex: boolean;
    collapseDups: boolean;
  };
  toast: { text: string; seq: number } | null;
  network: {
    total: number;
    filtered: number;
    errorCount: number;
    rows: NetRow[];
    selected: NetDetail | null;
  };
  console: {
    total: number;
    filtered: number;
    errorCount: number;
    warnCount: number;
    matched: number;
    levelCounts: Partial<Record<LogRow['level'], number>>;
    apps?: string[];
    regexError: string | null;
    rows: LogRow[];
  };
  /** Null when the host has no dev session to ask. */
  mock: MockData | null;
};

type Actions = {
  setTab: (p: { tab: string }) => Promise<unknown>;
  setNetFilter: (p: {
    source?: string;
    status?: string;
    query?: string;
    searchBodies?: boolean;
    sortBy?: string;
    sortDir?: string;
    toggleSort?: string;
    reset?: boolean;
  }) => Promise<unknown>;
  setLogFilter: (p: {
    source?: string;
    app?: string;
    query?: string;
    regex?: boolean;
    collapseDups?: boolean;
    toggleLevel?: string;
    levels?: string[];
    reset?: boolean;
  }) => Promise<unknown>;
  selectRequest: (p: { id: string | null }) => Promise<unknown>;
  setDetailTab: (p: { tab: string }) => Promise<unknown>;
  setPayloadMode: (p: { mode: string }) => Promise<unknown>;
  setResponseMode: (p: { mode: string }) => Promise<unknown>;
  setSplitRatio: (p: { ratio: number }) => Promise<unknown>;
  setPreserveLog: (p: { preserve: boolean }) => Promise<unknown>;
  toggleAutoScroll: (p: { enabled?: boolean }) => Promise<unknown>;
  clearNetwork: () => Promise<unknown>;
  clearLogs: () => Promise<unknown>;
  clearActive: () => Promise<unknown>;
  copyText: (p: { text: string; label?: string }) => Promise<unknown>;
  copyUrl: (p: { id: string }) => Promise<unknown>;
  copyCurl: (p: { id: string }) => Promise<unknown>;
  copyPayload: (p: { id: string }) => Promise<unknown>;
  copyResponse: (p: { id: string }) => Promise<unknown>;
  replayRequest: (p: { id: string }) => Promise<unknown>;
} & MockActions;

type View = { data: InspectorData; actions: Actions };

const NET_SOURCES = [
  { id: 'all', label: 'All' },
  { id: 'view', label: 'View' },
  { id: 'logic', label: 'Logic' },
] as const;

const NET_STATUSES = [
  { id: 'all', label: 'All' },
  { id: '2xx', label: '2xx' },
  { id: '3xx', label: '3xx' },
  { id: '4xx', label: '4xx' },
  { id: '5xx', label: '5xx' },
  { id: 'err', label: 'Err' },
  { id: 'pending', label: 'Pending' },
] as const;

const LOG_SOURCES = [
  { id: 'all', label: 'All' },
  { id: 'view', label: 'View' },
  { id: 'logic', label: 'Logic' },
  { id: 'native', label: 'Native' },
] as const;

const LOG_LEVELS = [
  { id: 'error', label: 'Error' },
  { id: 'warn', label: 'Warn' },
  { id: 'info', label: 'Info' },
  { id: 'debug', label: 'Debug' },
  { id: 'verbose', label: 'Verbose' },
] as const;

const SORT_LABELS: Record<string, string> = {
  status: 'Status',
  method: 'Method',
  source: 'Source',
  name: 'Name',
  size: 'Size',
  duration: 'Time',
};

const NET_QUICK_CHIPS = [
  { id: 'err', label: 'Errors', token: 'is:error' },
  { id: 'slow', label: 'Slow >500ms', token: 'slower-than:500ms' },
  { id: 'mock', label: 'Mock', token: 'is:mock' },
  { id: 'cache', label: 'Cache', token: 'is:cached' },
  { id: 'sse', label: 'SSE', token: 'is:sse' },
  { id: 'img', label: 'Image', token: 'is:image' },
] as const;

const NET_FILTER_SYNTAX = [
  { token: 'method:POST', desc: 'HTTP method' },
  { token: 'status:err', desc: 'Status / 2xx / 4xx / 5xx' },
  { token: 'domain:', desc: 'Host / domain' },
  { token: 'app:', desc: 'App / owner' },
  { token: 'slower-than:500ms', desc: 'Min duration' },
  { token: 'larger-than:100kb', desc: 'Min payload size' },
  { token: 'type:json', desc: 'MIME (json, image, sse)' },
  { token: 'has:payload', desc: 'Has request body' },
  { token: '-domain:cdn', desc: 'Exclude with -' },
] as const;

const LOG_FILTER_SYNTAX = [
  { token: 'app:', desc: 'Filter by app id' },
  { token: 'path:', desc: 'Filter by page path' },
  { token: 'target:', desc: 'Filter by native target' },
  { token: 'tag:', desc: 'Filter by log tag' },
  { token: '-heartbeat', desc: 'Exclude with -' },
] as const;

function hasQueryToken(query: string, token: string): boolean {
  const target = token.toLowerCase();
  return query
    .trim()
    .split(/\s+/)
    .some((part) => part.toLowerCase() === target);
}

function toggleQueryToken(query: string, token: string): string {
  const parts = query
    .trim()
    .split(/\s+/)
    .filter(Boolean);
  const target = token.toLowerCase();
  const idx = parts.findIndex((p) => p.toLowerCase() === target);
  if (idx >= 0) {
    parts.splice(idx, 1);
  } else {
    parts.push(token);
  }
  return parts.join(' ');
}

function insertQueryToken(query: string, token: string): string {
  if (!token.endsWith(':')) {
    return toggleQueryToken(query, token);
  }
  const trimmed = query.trim();
  return trimmed ? `${trimmed} ${token}` : token;
}

function statusPillTone(statusClass: string): string {
  switch (statusClass) {
    case 'ok':
      return 'bg-success-soft text-success';
    case 'redirect':
      return 'bg-info-soft text-info';
    case 'warn':
      return 'bg-warning-soft text-warning';
    case 'err':
      return 'bg-danger-soft text-danger';
    case 'pending':
      return 'bg-accent-soft text-accent';
    default:
      return 'bg-neutral-soft text-muted';
  }
}

function sourceBadgeTone(source: string): string {
  switch (source) {
    case 'view':
      return 'bg-info-soft text-info';
    case 'logic':
      return 'bg-accent-soft text-accent';
    default:
      return 'bg-neutral-soft text-muted';
  }
}

function levelBadgeTone(level: string): string {
  switch (level) {
    case 'error':
      return 'bg-danger-soft text-danger';
    case 'warn':
      return 'bg-warning-soft text-warning';
    case 'info':
      return 'bg-info-soft text-info';
    default:
      return 'bg-neutral-soft text-muted';
  }
}

function levelShortLabel(level: string): string {
  switch (level) {
    case 'error':
      return 'ERROR';
    case 'warn':
      return 'WARN';
    case 'info':
      return 'INFO';
    case 'debug':
      return 'DEBUG';
    case 'verbose':
      return 'VERB';
    default:
      return level.toUpperCase();
  }
}

function logRowTone(level: string): string {
  switch (level) {
    case 'error':
      return 'bg-danger-soft/35';
    case 'warn':
      return 'bg-warning-soft/30';
    default:
      return '';
  }
}

function logAccentBar(level: string): string {
  switch (level) {
    case 'error':
      return 'bg-danger';
    case 'warn':
      return 'bg-warning';
    default:
      return 'bg-transparent';
  }
}

function originTag(row: { origin: string; kind: string; answer?: string }): string | null {
  if (row.answer === 'scenario') return 'MOCK · SCENARIO';
  if (row.answer === 'unhandled') return 'MOCK · UNHANDLED';
  if (row.answer === 'route') return 'MOCK · ROUTE';
  if (row.origin === 'mock') return 'MOCK';
  if (row.origin === 'local') return 'LOCAL';
  if (row.kind === 'sse') return 'SSE';
  if (row.kind === 'upload') return 'UP';
  if (row.kind === 'download') return 'DL';
  return null;
}

function isDetailCached(detail: NetDetail): boolean {
  return detail.responseHeaders.some(
    (h) => h.name.toLowerCase() === 'x-lingxia-cache' && h.value.startsWith('HIT'),
  );
}

function formatMs(val: number | null): string {
  if (val === null || val === undefined) return '-';
  if (val < 1) return `${val.toFixed(1)} ms`;
  if (val < 1000) return `${Math.round(val)} ms`;
  return `${(val / 1000).toFixed(2)} s`;
}

function formatChord(caps: { readonly keys: readonly string[] }): string {
  return caps.keys.some((k) => k.length > 1) ? caps.keys.join('+') : caps.keys.join('');
}

function SortHeaderButton({
  col,
  label,
  sortBy,
  sortDir,
  alignRight,
  className,
  onToggle,
}: {
  col: NetSortCol;
  label: string;
  sortBy: string;
  sortDir: string;
  alignRight?: boolean;
  className: string;
  onToggle: (col: NetSortCol) => void;
}) {
  const active = sortBy === col;
  const arrow = active ? (sortDir === 'desc' ? '▼' : '▲') : null;
  return (
    <button
      aria-label={
        active
          ? `Sort by ${label}, ${sortDir === 'desc' ? 'descending' : 'ascending'}`
          : `Sort by ${label}`
      }
      onClick={() => onToggle(col)}
      className={cx(
        'flex-row items-center gap-0.5 py-0.5 rounded hover:bg-surface-raised',
        alignRight ? 'justify-end' : 'text-left',
        className,
      )}
    >
      <text className={cx('text-xs font-semibold', active ? 'text-accent' : 'text-faint')}>
        {label}
      </text>
      {arrow && <text className="font-mono text-xs text-accent">{arrow}</text>}
    </button>
  );
}

// Collapsible, syntax-colored JSON tree for desktop readability.
const JSON_PAGE_STEP = 80;

function JsonNode({
  name,
  value,
  path,
  depth,
  collapsed,
  onToggle,
  expandedLimits,
  onExpandLimit,
}: {
  name: string | null;
  value: unknown;
  path: string;
  depth: number;
  collapsed: Record<string, boolean>;
  onToggle: (p: string, collapsed: boolean) => void;
  expandedLimits: Record<string, number>;
  onExpandLimit: (p: string, next: number) => void;
}) {
  const indent = depth * 12;

  if (value === null || value === undefined) {
    return (
      <view className="flex-row items-baseline gap-1 py-0.5" style={{ paddingLeft: indent }}>
        {name !== null && <text className="font-mono text-xs text-muted select-text">{name}:</text>}
        <text className="font-mono text-xs text-faint select-text">null</text>
      </view>
    );
  }

  if (typeof value === 'string') {
    return (
      <view className="flex-row items-baseline gap-1 py-0.5" style={{ paddingLeft: indent }}>
        {name !== null && <text className="font-mono text-xs text-muted select-text">{name}:</text>}
        <text className="font-mono text-xs text-success select-text break-all">"{value}"</text>
      </view>
    );
  }

  if (typeof value === 'number') {
    return (
      <view className="flex-row items-baseline gap-1 py-0.5" style={{ paddingLeft: indent }}>
        {name !== null && <text className="font-mono text-xs text-muted select-text">{name}:</text>}
        <text className="font-mono text-xs text-info tabular-nums select-text">{String(value)}</text>
      </view>
    );
  }

  if (typeof value === 'boolean') {
    return (
      <view className="flex-row items-baseline gap-1 py-0.5" style={{ paddingLeft: indent }}>
        {name !== null && <text className="font-mono text-xs text-muted select-text">{name}:</text>}
        <text className="font-mono text-xs text-warning select-text">{String(value)}</text>
      </view>
    );
  }

  const isArray = Array.isArray(value);
  const entries: Array<[string, unknown]> = isArray
    ? (value as unknown[]).map((v, i) => [String(i), v])
    : Object.entries((value ?? {}) as Record<string, unknown>);
  const count = entries.length;
  if (count === 0) {
    return (
      <view className="flex-row items-baseline gap-1 py-0.5" style={{ paddingLeft: indent }}>
        {name !== null && <text className="font-mono text-xs text-muted select-text">{name}:</text>}
        <text className="font-mono text-xs text-faint select-text">{isArray ? '[]' : '{}'}</text>
      </view>
    );
  }
  // Auto-collapse wide child objects/arrays at depth >= 1 so arrays of large records stay instant.
  const defaultCollapsed = (depth >= 2 && count > 4) || (depth === 1 && count > 10) || depth >= 5;
  const isCollapsed = collapsed[path] !== undefined ? collapsed[path] : defaultCollapsed;
  const preview = isArray ? `[${count}]` : `{${count}}`;
  const limit = expandedLimits[path] ?? JSON_PAGE_STEP;
  const remaining = Math.max(0, count - limit);

  return (
    <view className="flex-col">
      <button
        onClick={() => onToggle(path, !isCollapsed)}
        className="flex-row items-center gap-1 py-0.5 rounded hover:bg-surface-raised text-left"
        style={{ paddingLeft: indent }}
      >
        <text className="font-mono text-xs text-faint w-3">{isCollapsed ? '▸' : '▾'}</text>
        {name !== null && <text className="font-mono text-xs text-text font-medium">{name}:</text>}
        <text className="font-mono text-xs text-faint">
          {isCollapsed ? preview : isArray ? '[' : '{'}
        </text>
      </button>
      {!isCollapsed && (
        <view className="flex-col">
          {entries.slice(0, limit).map(([k, v]) => (
            <JsonNode
              key={`${path}.${k}`}
              name={k}
              value={v}
              path={`${path}.${k}`}
              depth={depth + 1}
              collapsed={collapsed}
              onToggle={onToggle}
              expandedLimits={expandedLimits}
              onExpandLimit={onExpandLimit}
            />
          ))}
          {remaining > 0 && (
            <button
              onClick={() => onExpandLimit(path, limit + JSON_PAGE_STEP * 2)}
              className="flex-row items-center gap-1 py-0.5 rounded hover:bg-surface-raised text-left"
              style={{ paddingLeft: (depth + 1) * 12 }}
            >
              <text className="font-mono text-xs text-accent">
                ▸ Show {Math.min(remaining, JSON_PAGE_STEP * 2)} more ({remaining} remaining)
              </text>
            </button>
          )}
          <text
            className="font-mono text-xs text-faint py-0.5"
            style={{ paddingLeft: indent + 12 }}
          >
            {isArray ? ']' : '}'}
          </text>
        </view>
      )}
    </view>
  );
}

function KeyValueSection({
  title,
  items,
  emptyLabel,
}: {
  title: string;
  items: HeaderPair[];
  emptyLabel: string;
}) {
  return (
    <view className="flex-col gap-1.5 mb-4">
      <view className="flex-row items-center justify-between border-b border-line pb-1">
        <text className="text-xs font-semibold text-muted uppercase tracking-wide">
          {title}
        </text>
        <text className="text-xs text-faint tabular-nums">{items.length}</text>
      </view>
      {items.length === 0 ? (
        <text className="text-xs text-faint py-1">{emptyLabel}</text>
      ) : (
        <view className="flex-col gap-1">
          {items.map((pair, idx) => (
            <view
              key={`${pair.name}-${idx}`}
              className="flex-row items-start gap-3 py-0.5 border-b border-line/40"
            >
              <text className="w-40 shrink-0 font-mono text-xs text-muted select-text break-all">
                {pair.name}
              </text>
              <text className="flex-1 font-mono text-xs text-text select-text break-all">
                {pair.value}
              </text>
            </view>
          ))}
        </view>
      )}
    </view>
  );
}

function DetailDrawer({
  detail,
  detailTab,
  payloadMode,
  responseMode,
  actions,
  collapsed,
  onToggleNode,
  expandedLimits,
  onExpandLimit,
  failedImages,
  onImageError,
  onToggleFilterToken,
}: {
  detail: NetDetail;
  detailTab: InspectorData['detailTab'];
  payloadMode: InspectorData['payloadMode'];
  responseMode: InspectorData['responseMode'];
  actions: Actions;
  collapsed: Record<string, boolean>;
  onToggleNode: (p: string, collapsed: boolean) => void;
  expandedLimits: Record<string, number>;
  onExpandLimit: (p: string, next: number) => void;
  failedImages: Record<string, boolean>;
  onImageError: (src: string) => void;
  onToggleFilterToken: (token: string) => void;
}) {
  const isSse = detail.eventCount > 0 || detail.kind === 'sse';
  const tabs: Array<{ id: InspectorData['detailTab']; label: string }> = [
    { id: 'headers', label: 'Headers' },
    { id: 'payload', label: 'Payload' },
    { id: 'response', label: 'Response' },
    { id: 'timing', label: 'Timing' },
  ];
  if (isSse) {
    tabs.push({ id: 'events', label: `Events (${detail.eventCount})` });
  }

  const activeTab = detailTab === 'events' && !isSse ? 'headers' : detailTab;

  const isInFlight = detail.outcome === 'inFlight';
  const dnsMs = detail.dnsMs ?? null;
  const connectMs = detail.connectMs ?? null;
  const tlsMs = detail.tlsMs ?? null;
  const hasSetup = dnsMs !== null || connectMs !== null || tlsMs !== null;
  const reqSent = detail.requestSentMs ?? null;
  const waiting = detail.waitingMs ?? detail.ttfbMs ?? 0;
  const dl = detail.downloadMs ?? 0;
  const setupSum = (dnsMs ?? 0) + (connectMs ?? 0) + (tlsMs ?? 0);
  const total = Math.max(detail.durationMs ?? setupSum + (reqSent ?? 0) + waiting + dl, 0.1);
  const phasePct = (ms: number | null, minVisible: number, rem: number) => {
    if (isInFlight || ms === null || ms <= 0 || rem <= 0) return 0;
    return Math.min(rem, Math.max(minVisible, (ms / total) * 100));
  };
  const dnsWidth = phasePct(dnsMs, 1.5, 100);
  const connStart = dnsWidth;
  const connWidth = phasePct(connectMs, 1.5, 100 - connStart);
  const tlsStart = connStart + connWidth;
  const tlsWidth = phasePct(tlsMs, 1.5, 100 - tlsStart);
  const sendStart = tlsStart + tlsWidth;
  const sendWidth = phasePct(reqSent, 1.5, 100 - sendStart);
  const waitStart = Math.min(100, sendStart + sendWidth);
  const waitWidth = isInFlight
    ? Math.max(0, 100 - waitStart)
    : Math.min(
        Math.max(0, 100 - waitStart),
        Math.max(waiting > 0 || (waitStart === 0 && dl === 0) ? 2 : 0, (waiting / total) * 100),
      );
  const dlStart = Math.min(100, waitStart + waitWidth);
  const dlWidth = phasePct(dl, 1.5, 100 - dlStart);
  const hasRequestBody =
    detail.requestBodyIsJson ||
    detail.requestBodyPretty !== null ||
    detail.requestBodyRaw !== null;
  const hasResponseBody =
    detail.responseBodyIsJson ||
    detail.responseBodyPretty !== null ||
    detail.responseBodyRaw !== null;
  const hasCopyablePayload = detail.requestBodyCopyable ?? hasRequestBody;
  const hasCopyableBody =
    detail.responseBodyCopyable ?? (Boolean(detail.responseBodyPretty) || detail.eventCount > 0);
  const cached = isDetailCached(detail);
  const previewUrl = detail.imagePreviewUrl ?? null;
  const imageFailed = previewUrl ? Boolean(failedImages[previewUrl]) : false;

  return (
    <view className="flex-1 flex-col bg-surface border-l border-line overflow-hidden">
      {/* Detail header */}
      <view className="flex-col gap-1.5 px-3 py-2 bg-surface-raised border-b border-line">
        <view className="flex-row items-center justify-between gap-2 flex-wrap">
          <view className="flex-row items-center gap-1.5 min-w-0">
            <text className="font-mono text-xs font-semibold text-text shrink-0">
              {detail.method}
            </text>
            <view className={cx('px-1.5 py-0.5 rounded text-xs shrink-0', statusPillTone(detail.statusClass))}>
              <text className="font-mono text-xs font-semibold tabular-nums">
                {detail.statusLabel}
              </text>
            </view>
            <button
              onClick={() => onToggleFilterToken(`source:${detail.source}`)}
              aria-label={`Filter by source ${detail.source}`}
              className={cx('px-1.5 py-0.5 rounded shrink-0 hover:opacity-80', sourceBadgeTone(detail.source))}
            >
              <text className="text-xs font-medium uppercase">{detail.source}</text>
            </button>
            {originTag(detail) && (
              <button
                onClick={() => onToggleFilterToken(
                    detail.answer && detail.answer !== 'handler' ? `answer:${detail.answer}` : detail.origin === 'network' ? `kind:${detail.kind}` : `is:${detail.origin}`,
                  )}
                aria-label={`Filter by ${originTag(detail)}`}
                className="px-1.5 py-0.5 rounded bg-warning-soft shrink-0 hover:opacity-80"
              >
                <text className="text-xs font-semibold text-warning">{originTag(detail)}</text>
              </button>
            )}
            {cached && (
              <button
                onClick={() => onToggleFilterToken('is:cached')}
                aria-label="Filter by cached"
                className="px-1.5 py-0.5 rounded bg-success-soft shrink-0 hover:opacity-80"
              >
                <text className="text-xs font-semibold text-success">CACHE</text>
              </button>
            )}
            {isSse && (
              <button
                onClick={() => onToggleFilterToken('is:sse')}
                aria-label="Filter by SSE"
                className="px-1.5 py-0.5 rounded bg-info-soft shrink-0 hover:opacity-80"
              >
                <text className="text-xs font-semibold text-info">SSE</text>
              </button>
            )}
          </view>
          <view className="flex-row items-center gap-1 flex-wrap">
            {detail.canReplay && (
              <button
                onClick={() => void actions.replayRequest({ id: detail.id })}
                aria-label="Replay request"
                className="px-2 py-1 rounded bg-surface border border-line hover:bg-neutral-soft"
              >
                <text className="text-xs font-medium text-text">Replay</text>
              </button>
            )}
            <button
              onClick={() => void actions.copyUrl({ id: detail.id })}
              className="px-2 py-1 rounded bg-surface border border-line hover:bg-neutral-soft"
            >
              <text className="text-xs text-text">Copy URL</text>
            </button>
            <button
              onClick={() => void actions.copyCurl({ id: detail.id })}
              className="px-2 py-1 rounded bg-surface border border-line hover:bg-neutral-soft"
            >
              <text className="text-xs text-text">cURL</text>
            </button>
            {hasCopyableBody && (
              <button
                onClick={() => void actions.copyResponse({ id: detail.id })}
                className="px-2 py-1 rounded bg-surface border border-line hover:bg-neutral-soft"
              >
                <text className="text-xs text-text">Copy Body</text>
              </button>
            )}
            <button
              onClick={() => void actions.selectRequest({ id: null })}
              aria-label="Close detail"
              className="px-2 py-1 rounded hover:bg-neutral-soft"
            >
              <text className="text-xs text-muted font-semibold">×</text>
            </button>
          </view>
        </view>
        <text className="font-mono text-xs text-muted select-text break-all">
          {detail.url}
        </text>
        {(detail.host || detail.owner) && (
          <view className="flex-row items-center gap-1.5 flex-wrap">
            {detail.host && (
              <button
                onClick={() => onToggleFilterToken(`domain:${detail.host}`)}
                className="px-1.5 py-0.5 rounded bg-surface border border-line hover:bg-neutral-soft"
              >
                <text className="font-mono text-xs text-muted">domain:{detail.host}</text>
              </button>
            )}
            {detail.owner && (
              <button
                onClick={() => onToggleFilterToken(`app:${detail.owner}`)}
                className="px-1.5 py-0.5 rounded bg-surface border border-line hover:bg-neutral-soft"
              >
                <text className="font-mono text-xs text-muted">app:{detail.owner}</text>
              </button>
            )}
          </view>
        )}
      </view>

      {/* Sub-tabs */}
      <view className="flex-row items-center gap-1 px-3 py-1.5 border-b border-line bg-surface">
        {tabs.map((t) => {
          const isActive = activeTab === t.id;
          return (
            <button
              key={t.id}
              onClick={() => void actions.setDetailTab({ tab: t.id })}
              className={cx(
                'px-2.5 py-1 rounded-md',
                isActive ? 'bg-accent-soft text-accent' : 'hover:bg-neutral-soft text-muted',
              )}
            >
              <text className={cx('text-xs font-medium', isActive ? 'text-accent' : 'text-muted')}>
                {t.label}
              </text>
            </button>
          );
        })}
      </view>

      {/* Sub-tab body */}
      <scroll className="flex-1 px-3 py-2.5">
        {detail.error && (
          <view className="mb-3 px-3 py-2 rounded-md bg-danger-soft border border-danger/30">
            <text className="text-xs font-semibold text-danger">Request Error</text>
            <text className="font-mono text-xs text-danger select-text break-all mt-0.5">
              {detail.error}
            </text>
          </view>
        )}

        {activeTab === 'headers' && (
          <view className="flex-col">
            <KeyValueSection
              title="General"
              emptyLabel=""
              items={[
                { name: 'Request URL', value: detail.url },
                { name: 'Request Method', value: detail.method },
                {
                  name: 'Status',
                  value: detail.httpVersion
                    ? `${detail.statusLabel} (${detail.httpVersion})`
                    : `${detail.statusLabel} (${detail.outcome})`,
                },
                ...(detail.remoteAddr ? [{ name: 'Remote Address', value: detail.remoteAddr }] : []),
                ...(detail.connectionReused
                  ? [{ name: 'Connection', value: 'Reused (keep-alive)' }]
                  : hasSetup
                    ? [{ name: 'Connection', value: 'New connection' }]
                    : []),
                { name: 'Source / Origin', value: `${detail.source} / ${detail.origin} (${detail.kind})` },
                ...(detail.answeredBy ? [{ name: 'Answered by', value: detail.answeredBy }] : []),
                ...(detail.owner ? [{ name: 'Owner App', value: detail.owner }] : []),
                ...(detail.pagePath ? [{ name: 'Page Path', value: detail.pagePath }] : []),
                { name: 'Started At', value: detail.timeLabel },
                { name: 'Duration', value: detail.durationLabel },
              ]}
            />
            {detail.queryParams.length > 0 && (
              <KeyValueSection
                title="Query Parameters"
                items={detail.queryParams}
                emptyLabel="No query parameters"
              />
            )}
            <KeyValueSection
              title="Response Headers"
              items={detail.responseHeaders}
              emptyLabel="No response headers captured"
            />
            <KeyValueSection
              title="Request Headers"
              items={detail.requestHeaders}
              emptyLabel="No request headers captured"
            />
          </view>
        )}

        {activeTab === 'payload' && (
          <view className="flex-col gap-2">
            <view className="flex-row items-center justify-between gap-2">
              <view className="flex-row items-center gap-2">
                {hasRequestBody && (
                  <view className="flex-row rounded-md bg-surface-sunken p-0.5 border border-line">
                    <button
                      onClick={() => void actions.setPayloadMode({ mode: 'pretty' })}
                      className={cx(
                        'px-2 py-0.5 rounded',
                        payloadMode === 'pretty' ? 'bg-surface text-text' : 'text-muted',
                      )}
                    >
                      <text className="text-xs font-medium">Pretty</text>
                    </button>
                    <button
                      onClick={() => void actions.setPayloadMode({ mode: 'raw' })}
                      className={cx(
                        'px-2 py-0.5 rounded',
                        payloadMode === 'raw' ? 'bg-surface text-text' : 'text-muted',
                      )}
                    >
                      <text className="text-xs font-medium">Raw</text>
                    </button>
                  </view>
                )}
                <text className="text-xs text-muted tabular-nums">
                  Request Payload ({detail.requestSizeLabel})
                </text>
              </view>
              {hasCopyablePayload && (
                <button
                  onClick={() => void actions.copyPayload({ id: detail.id })}
                  className="px-2 py-0.5 rounded bg-surface-raised border border-line hover:bg-neutral-soft"
                >
                  <text className="text-xs text-text">Copy</text>
                </button>
              )}
            </view>
            {detail.requestBodyTruncated && (
              <view className="px-2.5 py-1.5 rounded bg-warning-soft">
                <text className="text-xs text-warning">Request body preview truncated.</text>
              </view>
            )}
            {!hasRequestBody ? (
              <text className="text-xs text-faint py-4">No request payload.</text>
            ) : payloadMode === 'pretty' && detail.requestBodyIsJson ? (
              <view className="p-2 rounded bg-surface-sunken border border-line">
                <JsonNode
                  name={null}
                  value={detail.requestBody}
                  path={`req-${detail.id}`}
                  depth={0}
                  collapsed={collapsed}
                  onToggle={onToggleNode}
                  expandedLimits={expandedLimits}
                  onExpandLimit={onExpandLimit}
                />
              </view>
            ) : (
              <view className="p-2.5 rounded bg-surface-sunken border border-line">
                <text className="font-mono text-xs text-text select-text whitespace-pre-wrap break-all">
                  {payloadMode === 'raw'
                    ? (detail.requestBodyRaw ?? '')
                    : (detail.requestBodyPretty ?? '')}
                </text>
              </view>
            )}
          </view>
        )}

        {activeTab === 'response' && (
          <view className="flex-col gap-2">
            <view className="flex-row items-center justify-between gap-2">
              <view className="flex-row items-center gap-2">
                <view className="flex-row rounded-md bg-surface-sunken p-0.5 border border-line">
                  <button
                    onClick={() => void actions.setResponseMode({ mode: 'pretty' })}
                    className={cx(
                      'px-2 py-0.5 rounded',
                      responseMode === 'pretty' ? 'bg-surface text-text' : 'text-muted',
                    )}
                  >
                    <text className="text-xs font-medium">Pretty</text>
                  </button>
                  <button
                    onClick={() => void actions.setResponseMode({ mode: 'raw' })}
                    className={cx(
                      'px-2 py-0.5 rounded',
                      responseMode === 'raw' ? 'bg-surface text-text' : 'text-muted',
                    )}
                  >
                    <text className="text-xs font-medium">Raw</text>
                  </button>
                </view>
                <text className="text-xs text-muted tabular-nums">
                  {detail.responseSizeLabel}
                </text>
                {detail.responseDecoded && (
                  <view className="px-1.5 py-0.5 rounded bg-neutral-soft">
                    <text className="text-xs text-muted">decoded: {detail.responseDecoded}</text>
                  </view>
                )}
              </view>
              {detail.contentType && (
                <text className="font-mono text-xs text-faint truncate max-w-52">
                  {detail.contentType}
                </text>
              )}
            </view>
            {detail.bodyNote && (
              <view className="px-2.5 py-1.5 rounded bg-info-soft">
                <text className="text-xs text-info">{detail.bodyNote}</text>
              </view>
            )}
            {detail.responseBodyTruncated && (
              <view className="px-2.5 py-1.5 rounded bg-warning-soft">
                <text className="text-xs text-warning">
                  Response preview truncated at capture limit.
                </text>
              </view>
            )}
            {responseMode === 'pretty' && previewUrl ? (
              <view className="flex-col gap-2 p-3 rounded-md bg-surface-sunken border border-line">
                {!imageFailed ? (
                  <image
                    src={previewUrl}
                    alt={detail.path || 'Response image'}
                    onError={() => onImageError(previewUrl)}
                    className="w-full h-52 object-contain self-stretch"
                  />
                ) : (
                  <view className="py-6 items-center justify-center">
                    <text className="text-xs text-faint">
                      Image preview could not be decoded — switch to Raw to inspect metadata.
                    </text>
                  </view>
                )}
                <view className="flex-row items-center justify-between pt-1 border-t border-line/50">
                  <text className="font-mono text-xs text-muted">
                    {detail.imageMime ?? detail.contentType ?? 'image'} · {detail.responseSizeLabel}
                  </text>
                  {detail.imageMime === 'image/svg+xml' && (
                    <text className="text-xs text-faint">Switch to Raw for SVG XML</text>
                  )}
                </view>
              </view>
            ) : !hasResponseBody && isSse ? (
              <view className="flex-col items-start gap-2 p-3 rounded-md bg-surface-sunken border border-line">
                <text className="text-xs text-muted">
                  {detail.eventCount > 0
                    ? `Streaming SSE response (${detail.eventCount} events captured).`
                    : 'Streaming SSE connection open — waiting for events.'}
                </text>
                <button
                  onClick={() => void actions.setDetailTab({ tab: 'events' })}
                  className="px-2.5 py-1 rounded bg-accent-soft border border-accent/30 hover:bg-neutral-soft"
                >
                  <text className="text-xs font-semibold text-accent">
                    View Events ({detail.eventCount}) →
                  </text>
                </button>
              </view>
            ) : !hasResponseBody ? (
              <text className="text-xs text-faint py-4">
                {isInFlight ? 'Waiting for response body…' : 'No response body captured.'}
              </text>
            ) : responseMode === 'pretty' && detail.responseBodyIsJson ? (
              <view className="p-2 rounded bg-surface-sunken border border-line">
                <JsonNode
                  name={null}
                  value={detail.responseBody}
                  path={`res-${detail.id}`}
                  depth={0}
                  collapsed={collapsed}
                  onToggle={onToggleNode}
                  expandedLimits={expandedLimits}
                  onExpandLimit={onExpandLimit}
                />
              </view>
            ) : (
              <view className="p-2.5 rounded bg-surface-sunken border border-line">
                <text className="font-mono text-xs text-text select-text whitespace-pre-wrap break-all">
                  {responseMode === 'raw'
                    ? (detail.responseBodyRaw ?? '')
                    : (detail.responseBodyPretty ?? '')}
                </text>
              </view>
            )}
          </view>
        )}

        {activeTab === 'timing' && (
          <view className="flex-col gap-3">
            <view className="flex-col gap-2.5 p-3 rounded-md bg-surface-sunken border border-line">
              <view className="flex-row items-center justify-between">
                <text className="text-xs font-semibold text-muted">Connection / Request / Response Timing</text>
                <text className="font-mono text-xs text-muted tabular-nums">
                  {isInFlight ? 'In flight…' : `Total ${detail.durationLabel}`}
                </text>
              </view>

              {/* Connection Setup phase group */}
              {(hasSetup || detail.connectionReused) && (
                <view className="flex-col gap-1">
                  <view className="flex-row items-center justify-between">
                    <text className="text-xs font-semibold text-faint uppercase">Connection Setup</text>
                    {detail.connectionReused && (
                      <view className="px-1.5 py-0.5 rounded bg-success-soft">
                        <text className="text-xs font-medium text-success">Reused keep-alive</text>
                      </view>
                    )}
                  </view>
                  {dnsMs !== null && (
                    <view className="flex-row items-center gap-2">
                      <text className="w-36 shrink-0 text-xs text-muted">DNS Lookup</text>
                      <view className="flex-1 h-2.5 rounded bg-neutral-soft overflow-hidden flex-row items-center">
                        {dnsWidth > 0 && (
                          <view className="h-full bg-success rounded" style={{ width: `${dnsWidth}%` }} />
                        )}
                      </view>
                      <text className="w-20 shrink-0 text-right font-mono text-xs text-text tabular-nums">
                        {formatMs(dnsMs)}
                      </text>
                    </view>
                  )}
                  {connectMs !== null && (
                    <view className="flex-row items-center gap-2">
                      <text className="w-36 shrink-0 text-xs text-muted">Initial Connection (TCP)</text>
                      <view className="flex-1 h-2.5 rounded bg-neutral-soft overflow-hidden flex-row items-center">
                        {connStart > 0 && <view style={{ width: `${connStart}%` }} />}
                        {connWidth > 0 && (
                          <view className="h-full bg-success/80 rounded" style={{ width: `${connWidth}%` }} />
                        )}
                      </view>
                      <text className="w-20 shrink-0 text-right font-mono text-xs text-text tabular-nums">
                        {formatMs(connectMs)}
                      </text>
                    </view>
                  )}
                  {tlsMs !== null && (
                    <view className="flex-row items-center gap-2">
                      <text className="w-36 shrink-0 text-xs text-muted">SSL / TLS</text>
                      <view className="flex-1 h-2.5 rounded bg-neutral-soft overflow-hidden flex-row items-center">
                        {tlsStart > 0 && <view style={{ width: `${tlsStart}%` }} />}
                        {tlsWidth > 0 && (
                          <view className="h-full bg-success/60 rounded" style={{ width: `${tlsWidth}%` }} />
                        )}
                      </view>
                      <text className="w-20 shrink-0 text-right font-mono text-xs text-text tabular-nums">
                        {formatMs(tlsMs)}
                      </text>
                    </view>
                  )}
                </view>
              )}

              {/* Request phase group */}
              <view className={cx('flex-col gap-1', (hasSetup || detail.connectionReused) && 'pt-1 border-t border-line/60')}>
                <text className="text-xs font-semibold text-faint uppercase">Request</text>
                <view className="flex-row items-center gap-2">
                  <text className="w-36 shrink-0 text-xs text-muted">Request Sent</text>
                  <view className="flex-1 h-2.5 rounded bg-neutral-soft overflow-hidden flex-row items-center">
                    {sendStart > 0 && <view style={{ width: `${sendStart}%` }} />}
                    {sendWidth > 0 && (
                      <view className="h-full bg-warning rounded" style={{ width: `${sendWidth}%` }} />
                    )}
                  </view>
                  <text className="w-20 shrink-0 text-right font-mono text-xs text-text tabular-nums">
                    {formatMs(reqSent)}
                  </text>
                </view>
              </view>

              {/* Response phase group */}
              <view className="flex-col gap-1 pt-1 border-t border-line/60">
                <text className="text-xs font-semibold text-faint uppercase">Response</text>
                <view className="flex-row items-center gap-2">
                  <text className="w-36 shrink-0 text-xs text-muted">Waiting (TTFB)</text>
                  <view className="flex-1 h-2.5 rounded bg-neutral-soft overflow-hidden flex-row items-center">
                    {waitStart > 0 && <view style={{ width: `${waitStart}%` }} />}
                    {waitWidth > 0 && (
                      <view
                        className={cx('h-full rounded', isInFlight ? 'bg-accent/55' : 'bg-accent')}
                        style={{ width: `${waitWidth}%` }}
                      />
                    )}
                  </view>
                  <text className="w-20 shrink-0 text-right font-mono text-xs text-text tabular-nums">
                    {formatMs(detail.waitingMs ?? detail.ttfbMs)}
                  </text>
                </view>
                <view className="flex-row items-center gap-2">
                  <text className="w-36 shrink-0 text-xs text-muted">Content Download</text>
                  <view className="flex-1 h-2.5 rounded bg-neutral-soft overflow-hidden flex-row items-center">
                    {dlStart > 0 && <view style={{ width: `${dlStart}%` }} />}
                    {dlWidth > 0 && (
                      <view className="h-full bg-info rounded" style={{ width: `${dlWidth}%` }} />
                    )}
                  </view>
                  <text className="w-20 shrink-0 text-right font-mono text-xs text-text tabular-nums">
                    {formatMs(detail.downloadMs)}
                  </text>
                </view>
              </view>

              {/* Total summary row */}
              <view className="flex-row items-center justify-between pt-1.5 border-t border-line">
                <view className="flex-row items-center gap-3 flex-wrap">
                  {hasSetup && (
                    <view className="flex-row items-center gap-1">
                      <view className="size-2 rounded-full bg-success" />
                      <text className="text-xs text-faint">Setup</text>
                    </view>
                  )}
                  <view className="flex-row items-center gap-1">
                    <view className="size-2 rounded-full bg-warning" />
                    <text className="text-xs text-faint">Sent</text>
                  </view>
                  <view className="flex-row items-center gap-1">
                    <view className="size-2 rounded-full bg-accent" />
                    <text className="text-xs text-faint">TTFB</text>
                  </view>
                  <view className="flex-row items-center gap-1">
                    <view className="size-2 rounded-full bg-info" />
                    <text className="text-xs text-faint">Download</text>
                  </view>
                </view>
                <text className="font-mono text-xs font-semibold text-text tabular-nums">
                  {detail.durationLabel}
                </text>
              </view>
            </view>

            <KeyValueSection
              title="Transfer Summary"
              emptyLabel=""
              items={[
                { name: 'Started', value: detail.timeLabel },
                ...(detail.remoteAddr ? [{ name: 'Remote Address', value: detail.remoteAddr }] : []),
                { name: 'Request Size', value: detail.requestSizeLabel },
                { name: 'Response Size', value: detail.responseSizeLabel },
              ]}
            />
          </view>
        )}

        {activeTab === 'events' && (
          <view className="flex-col gap-1.5">
            {detail.events.length === 0 ? (
              <text className="text-xs text-faint py-4">No stream events received yet.</text>
            ) : (
              <>
                {detail.events.length > 1 && (
                  <view className="flex-row items-center justify-between pb-1">
                    <text className="text-xs text-muted tabular-nums">
                      {detail.events.length} stream events
                    </text>
                    <button
                      onClick={() => void actions.copyResponse({ id: detail.id })}
                      className="px-2 py-0.5 rounded bg-surface-raised border border-line hover:bg-neutral-soft"
                    >
                      <text className="text-xs text-text">Copy All</text>
                    </button>
                  </view>
                )}
                {detail.events.map((ev, idx) => {
                  const text =
                    typeof ev === 'string' ? ev : JSON.stringify(ev, null, 2);
                  return (
                    <view
                      key={`ev-${idx}`}
                      className="flex-col gap-1 p-2 rounded bg-surface-sunken border border-line"
                    >
                      <view className="flex-row items-center justify-between">
                        <text className="font-mono text-xs font-semibold text-accent tabular-nums">
                          #{idx + 1}
                        </text>
                        <button
                          onClick={() =>
                            void actions.copyText({ text, label: `Copied event #${idx + 1}` })
                          }
                          className="px-1.5 py-0.5 rounded hover:bg-neutral-soft"
                        >
                          <text className="text-xs text-muted">Copy</text>
                        </button>
                      </view>
                      <text className="font-mono text-xs text-text select-text whitespace-pre-wrap break-all">
                        {text}
                      </text>
                    </view>
                  );
                })}
              </>
            )}
          </view>
        )}
      </scroll>
    </view>
  );
}

export function render({ data, actions }: View) {
  const env = useEnv();
  const netSearchRef = useEditor();
  const logSearchRef = useEditor();
  const netListRef = useList();
  const logListRef = useList();
  const collapsedNodes = useLocal<Record<string, boolean>>({});
  const expandedLimits = useLocal<Record<string, number>>({});
  const expandedStacks = useLocal<Record<string, boolean>>({});
  const expandedLogJson = useLocal<Record<string, boolean>>({});
  const failedImages = useLocal<Record<string, boolean>>({});
  const dismissedToastSeq = useLocal<number>(0);
  const dragRatio = useLocal<number | null>(null);
  const dividerDragging = useLocal<boolean>(false);
  const showNetHelp = useLocal<boolean>(false);
  const showLogHelp = useLocal<boolean>(false);

  // A tab last left in a host with mocks is not in this one.
  const tab = data?.tab === 'mock' && !data.mock ? 'network' : (data?.tab ?? 'network');
  const net = data?.network ?? { total: 0, filtered: 0, errorCount: 0, rows: [], selected: null };
  const con = data?.console ?? {
    total: 0,
    filtered: 0,
    errorCount: 0,
    warnCount: 0,
    matched: 0,
    levelCounts: {},
    apps: [],
    regexError: null,
    rows: [],
  };
  const netFilter = data?.netFilter ?? {
    source: 'all',
    status: 'all',
    query: '',
    searchBodies: false,
    sortBy: 'seq',
    sortDir: 'asc',
  };
  const sortBy = netFilter.sortBy ?? 'seq';
  const sortDir = netFilter.sortDir ?? 'asc';
  const searchBodies = Boolean(netFilter.searchBodies);
  const hasActiveNetFilter =
    Boolean(netFilter.query) ||
    netFilter.source !== 'all' ||
    netFilter.status !== 'all' ||
    searchBodies;

  const logFilter = data?.logFilter ?? {
    source: 'all',
    app: 'all',
    levels: ['error', 'warn', 'info', 'debug', 'verbose'],
    query: '',
    regex: false,
    collapseDups: true,
  };
  const currentApp = logFilter.app ?? 'all';
  const consoleApps = con.apps ?? [];
  const showAppFilter = consoleApps.length > 1 || currentApp !== 'all';
  const allLevels = logFilter.levels.length === LOG_LEVELS.length;
  const hasActiveLogFilter =
    Boolean(logFilter.query) ||
    logFilter.source !== 'all' ||
    currentApp !== 'all' ||
    logFilter.regex ||
    !allLevels;

  const splitRatio = data?.splitRatio ?? 0.48;
  const effectiveSplitRatio = dragRatio.value ?? splitRatio;
  const autoScroll = data?.autoScroll ?? true;
  const preserveLog = data?.preserveLog ?? true;

  const toggleJsonNode = (path: string, collapsed: boolean) => {
    collapsedNodes.set({ ...collapsedNodes.value, [path]: collapsed });
  };

  const expandJsonLimit = (path: string, next: number) => {
    const cur = expandedLimits.value;
    expandedLimits.set({ ...cur, [path]: next });
  };

  const toggleStack = (id: string) => {
    const cur = expandedStacks.value;
    expandedStacks.set({ ...cur, [id]: !cur[id] });
  };

  const toggleLogJson = (id: string) => {
    const cur = expandedLogJson.value;
    expandedLogJson.set({ ...cur, [id]: !cur[id] });
  };

  const markImageFailed = (src: string) => {
    const cur = failedImages.value;
    if (!cur[src]) {
      failedImages.set({ ...cur, [src]: true });
    }
  };

  const toggleNetSort = (col: NetSortCol) => {
    void actions.setNetFilter({ toggleSort: col });
  };

  const toggleNetToken = (token: string) => {
    const next = insertQueryToken(netFilter.query, token);
    void actions.setNetFilter({ query: next });
    if (token.endsWith(':')) {
      netSearchRef.focus();
    }
  };

  const toggleLogToken = (token: string) => {
    const next = insertQueryToken(logFilter.query, token);
    void actions.setLogFilter({ query: next });
    if (token.endsWith(':')) {
      logSearchRef.focus();
    }
  };

  const stepRequest = (delta: number) => {
    if (tab !== 'network' || net.rows.length === 0) return;
    const idx = net.rows.findIndex((r) => r.id === data.selectedRequestId);
    const nextIdx =
      idx < 0
        ? delta > 0
          ? 0
          : net.rows.length - 1
        : Math.max(0, Math.min(net.rows.length - 1, idx + delta));
    const target = net.rows[nextIdx];
    if (target) {
      void actions.selectRequest({ id: target.id });
      netListRef.scrollToIndex(nextIdx, { align: delta > 0 ? 'end' : 'start' });
    }
  };

  // Desktop keyboard shortcuts.
  useKeyCommand(
    'Mod+K',
    () => {
      void actions.clearActive();
    },
    { enabled: tab !== 'mock' },
  );
  useKeyCommand(
    'Mod+F',
    () => {
      if (tab === 'network') {
        netSearchRef.focus();
      } else {
        logSearchRef.focus();
      }
    },
    { enabled: tab !== 'mock' },
  );
  useKeyCommand('Mod+1', () => {
    void actions.setTab({ tab: 'network' });
  });
  useKeyCommand('Mod+2', () => {
    void actions.setTab({ tab: 'console' });
  });
  useKeyCommand(
    'Mod+3',
    () => {
      void actions.setTab({ tab: 'mock' });
    },
    { enabled: Boolean(data?.mock) },
  );
  useKeyCommand(
    'Mod+Shift+R',
    () => {
      if (net.selected?.canReplay) {
        void actions.replayRequest({ id: net.selected.id });
      }
    },
    { enabled: tab === 'network' && Boolean(net.selected?.canReplay) },
  );
  useKeyCommand('Alt+ArrowDown', () => stepRequest(1), { enabled: tab === 'network' });
  useKeyCommand('Alt+ArrowUp', () => stepRequest(-1), { enabled: tab === 'network' });
  useKeyCommand(
    'Mod+.',
    () => {
      void actions.selectRequest({ id: null });
    },
    { enabled: tab === 'network' && Boolean(data?.selectedRequestId) },
  );

  const viewportWidth = Math.max(env?.viewport?.width || 1040, 640);
  const minLeftWidth = 280;
  const minRightWidth = 340;
  const maxLeftWidth = Math.max(minLeftWidth, viewportWidth - minRightWidth);
  const leftPaneWidth = Math.max(
    minLeftWidth,
    Math.min(maxLeftWidth, Math.round(viewportWidth * effectiveSplitRatio)),
  );
  // The name needs the room more; the details show the source too.
  const showSource = !net.selected || leftPaneWidth >= 480;

  const onDividerPointer = (ev: { phase: string; pageX?: number; x?: number; taps?: number }) => {
    if (ev.phase === 'down') {
      dividerDragging.set(true);
      return;
    }
    if (ev.phase === 'cancel') {
      dividerDragging.set(false);
      dragRatio.set(null);
      return;
    }
    if (ev.phase === 'up' && ev.taps === 2) {
      dividerDragging.set(false);
      dragRatio.set(null);
      void actions.setSplitRatio({ ratio: 0.48 });
      return;
    }
    if (!dividerDragging.value && ev.phase !== 'up') {
      return;
    }
    const rawX = Number.isFinite(ev.pageX) ? (ev.pageX as number) : null;
    if (ev.phase === 'move') {
      if (rawX !== null) {
        const ratio = Math.min(0.78, Math.max(0.25, rawX / viewportWidth));
        dragRatio.set(ratio);
      }
    } else if (ev.phase === 'up') {
      dividerDragging.set(false);
      const finalRatio =
        rawX !== null
          ? Math.min(0.78, Math.max(0.25, rawX / viewportWidth))
          : dragRatio.value;
      if (finalRatio !== null && Number.isFinite(finalRatio)) {
        dragRatio.set(finalRatio);
        void actions.setSplitRatio({ ratio: finalRatio }).then(
          () => dragRatio.set(null),
          () => dragRatio.set(null),
        );
      } else {
        dragRatio.set(null);
      }
    }
  };

  const showToast =
    data?.toast && data.toast.seq !== dismissedToastSeq.value ? data.toast : null;

  return (
    <view className="flex-1 flex-col bg-canvas text-text overflow-hidden">
      {/* Top Bar */}
      <view className="flex-row items-center justify-between px-3 h-10 bg-surface border-b border-line shrink-0">
        <view className="flex-row items-center gap-1">
          <button
            onClick={() => void actions.setTab({ tab: 'network' })}
            aria-pressed={tab === 'network'}
            className={cx(
              'flex-row items-center gap-1.5 px-3 py-1 rounded-md',
              tab === 'network' ? 'bg-accent-soft' : 'hover:bg-neutral-soft',
            )}
          >
            <text
              className={cx(
                'text-xs font-semibold',
                tab === 'network' ? 'text-accent' : 'text-muted',
              )}
            >
              Network
            </text>
            <view className="px-1.5 py-0.5 rounded bg-neutral-soft">
              <text className="text-xs font-mono tabular-nums text-muted">{net.total}</text>
            </view>
            {net.errorCount > 0 && (
              <view className="px-1.5 py-0.5 rounded bg-danger-soft">
                <text className="text-xs font-mono tabular-nums text-danger font-semibold">
                  {net.errorCount}
                </text>
              </view>
            )}
          </button>

          <button
            onClick={() => void actions.setTab({ tab: 'console' })}
            aria-pressed={tab === 'console'}
            className={cx(
              'flex-row items-center gap-1.5 px-3 py-1 rounded-md',
              tab === 'console' ? 'bg-accent-soft' : 'hover:bg-neutral-soft',
            )}
          >
            <text
              className={cx(
                'text-xs font-semibold',
                tab === 'console' ? 'text-accent' : 'text-muted',
              )}
            >
              Console
            </text>
            {con.errorCount > 0 && (
              <view className="px-1.5 py-0.5 rounded bg-danger-soft">
                <text className="text-xs font-mono tabular-nums text-danger font-semibold">
                  {con.errorCount}
                </text>
              </view>
            )}
            {con.warnCount > 0 && (
              <view className="px-1.5 py-0.5 rounded bg-warning-soft">
                <text className="text-xs font-mono tabular-nums text-warning font-semibold">
                  {con.warnCount}
                </text>
              </view>
            )}
          </button>

          {data?.mock && (
            <button
              onClick={() => void actions.setTab({ tab: 'mock' })}
              aria-pressed={tab === 'mock'}
              className={cx(
                'flex-row items-center gap-1.5 px-3 py-1 rounded-md',
                tab === 'mock' ? 'bg-accent-soft' : 'hover:bg-neutral-soft',
              )}
            >
              <text
                className={cx(
                  'text-xs font-semibold',
                  tab === 'mock' ? 'text-accent' : 'text-muted',
                )}
              >
                Mock
              </text>
            </button>
          )}
        </view>

        {tab !== 'mock' && (
          <view className="flex-row items-center gap-2">
            <button
              onClick={() => void actions.setPreserveLog({ preserve: !preserveLog })}
              aria-pressed={preserveLog}
              className={cx(
                'flex-row items-center gap-1.5 px-2 py-1 rounded border',
                preserveLog
                  ? 'bg-accent-soft border-accent/30 text-accent'
                  : 'bg-surface border-line text-muted hover:bg-neutral-soft',
              )}
            >
              <text className={cx('text-xs font-medium', preserveLog ? 'text-accent' : 'text-muted')}>
                Preserve
              </text>
            </button>

            <button
              onClick={() => void actions.clearActive()}
              className="flex-row items-center gap-1.5 px-2.5 py-1 rounded bg-surface-raised border border-line hover:bg-neutral-soft"
            >
              <text className="text-xs text-text font-medium">Clear</text>
              <text className="font-mono text-xs text-faint">{formatChord(keyCaps('Mod+K'))}</text>
            </button>
          </view>
        )}
      </view>

      {/* Network Panel */}
      {tab === 'network' && (
        <view className="flex-1 flex-col overflow-hidden">
          {/* Network filter bar */}
          <view className="flex-row items-center gap-2 px-3 py-1.5 bg-surface-raised border-b border-line shrink-0">
            <input
              ref={netSearchRef}
              aria-label="Filter network requests"
              value={netFilter.query}
              placeholder={`Filter requests (${formatChord(keyCaps('Mod+F'))})`}
              onChange={(value) => void actions.setNetFilter({ query: value })}
              keys={{
                Escape: () => {
                  if (netFilter.query) {
                    void actions.setNetFilter({ query: '' });
                  } else if (data.selectedRequestId) {
                    void actions.selectRequest({ id: null });
                  }
                },
              }}
              className="w-60 h-7 px-2.5 rounded-md bg-surface border border-line text-xs text-text"
            />

            <button
              onClick={() => showNetHelp.set(!showNetHelp.value)}
              aria-pressed={showNetHelp.value}
              aria-label="Toggle filter syntax help"
              className={cx(
                'px-2 py-1 rounded border',
                showNetHelp.value
                  ? 'bg-accent-soft border-accent/40 text-accent'
                  : 'bg-surface border-line text-muted hover:bg-neutral-soft',
              )}
            >
              <text className={cx('font-mono text-xs font-semibold', showNetHelp.value ? 'text-accent' : 'text-muted')}>
                ?
              </text>
            </button>

            <button
              onClick={() => void actions.setNetFilter({ searchBodies: !searchBodies })}
              aria-pressed={searchBodies}
              aria-label="Search in request and response bodies"
              className={cx(
                'px-2 py-1 rounded border',
                searchBodies
                  ? 'bg-accent-soft border-accent/40 text-accent'
                  : 'bg-surface border-line text-muted hover:bg-neutral-soft',
              )}
            >
              <text className={cx('text-xs font-medium', searchBodies ? 'text-accent' : 'text-muted')}>
                Body
              </text>
            </button>

            <view className="flex-row items-center gap-0.5 bg-surface-sunken p-0.5 rounded-md border border-line">
              {NET_SOURCES.map((s) => {
                const active = netFilter.source === s.id;
                return (
                  <button
                    key={s.id}
                    onClick={() => void actions.setNetFilter({ source: s.id })}
                    className={cx(
                      'px-2 py-0.5 rounded',
                      active ? 'bg-surface text-text' : 'text-muted hover:bg-neutral-soft',
                    )}
                  >
                    <text className={cx('text-xs font-medium', active ? 'text-text' : 'text-muted')}>
                      {s.label}
                    </text>
                  </button>
                );
              })}
            </view>

            <view className="flex-row items-center gap-0.5 bg-surface-sunken p-0.5 rounded-md border border-line">
              {NET_STATUSES.map((st) => {
                const active = netFilter.status === st.id;
                return (
                  <button
                    key={st.id}
                    onClick={() => void actions.setNetFilter({ status: st.id })}
                    className={cx(
                      'px-2 py-0.5 rounded',
                      active ? 'bg-surface text-text' : 'text-muted hover:bg-neutral-soft',
                    )}
                  >
                    <text className={cx('text-xs font-medium', active ? 'text-text' : 'text-muted')}>
                      {st.label}
                    </text>
                  </button>
                );
              })}
            </view>

            <view className="flex-1" />

            {hasActiveNetFilter && (
              <button
                onClick={() => void actions.setNetFilter({ reset: true })}
                aria-label="Reset network filters"
                className="px-2 py-0.5 rounded bg-surface border border-line hover:bg-neutral-soft"
              >
                <text className="text-xs text-muted font-medium">Reset</text>
              </button>
            )}

            {sortBy !== 'seq' && (
              <button
                onClick={() => void actions.setNetFilter({ sortBy: 'seq', sortDir: 'asc' })}
                aria-label="Reset sort order"
                className="flex-row items-center gap-1 px-2 py-0.5 rounded bg-accent-soft border border-accent/30 hover:bg-neutral-soft"
              >
                <text className="text-xs font-medium text-accent">
                  {SORT_LABELS[sortBy] ?? sortBy} {sortDir === 'desc' ? '▼' : '▲'} ×
                </text>
              </button>
            )}

            <text className="font-mono text-xs text-faint tabular-nums">
              {net.filtered}/{net.total}
            </text>
          </view>

          {/* Quick Filter Chips */}
          <view className="flex-row items-center gap-1.5 px-3 py-1 bg-surface border-b border-line shrink-0 flex-wrap">
            <text className="text-xs text-faint mr-0.5">Quick:</text>
            {NET_QUICK_CHIPS.map((chip) => {
              const active = hasQueryToken(netFilter.query, chip.token);
              return (
                <button
                  key={chip.id}
                  onClick={() => toggleNetToken(chip.token)}
                  aria-pressed={active}
                  className={cx(
                    'px-2 py-0.5 rounded-full border',
                    active
                      ? 'bg-accent-soft border-accent/40'
                      : 'bg-surface-raised border-line hover:bg-neutral-soft',
                  )}
                >
                  <text className={cx('text-xs font-medium', active ? 'text-accent' : 'text-muted')}>
                    {chip.label}
                  </text>
                </button>
              );
            })}
          </view>

          {/* Collapsible Filter Syntax Popover */}
          {showNetHelp.value && (
            <view className="flex-row items-center gap-1.5 px-3 py-1.5 bg-surface-sunken border-b border-line shrink-0 flex-wrap">
              <text className="text-xs font-semibold text-muted mr-1">Click to insert:</text>
              {NET_FILTER_SYNTAX.map((item) => (
                <button
                  key={item.token}
                  onClick={() => toggleNetToken(item.token)}
                  className="flex-row items-center gap-1 px-2 py-0.5 rounded bg-surface border border-line hover:bg-neutral-soft"
                >
                  <text className="font-mono text-xs font-medium text-accent">{item.token}</text>
                  <text className="text-xs text-faint">{item.desc}</text>
                </button>
              ))}
            </view>
          )}

          {/* Split pane */}
          <view className="flex-1 flex-row overflow-hidden">
            {/* Request List */}
            <view
              className={cx('flex-col overflow-hidden bg-canvas', !net.selected && 'flex-1')}
              style={net.selected ? { width: leftPaneWidth } : undefined}
            >
              {/* Sortable Column Header */}
              <view className="flex-row items-center gap-2 px-3 h-7 bg-surface border-b border-line shrink-0">
                <SortHeaderButton
                  col="status"
                  label="Status"
                  sortBy={sortBy}
                  sortDir={sortDir}
                  className="w-14 shrink-0"
                  onToggle={toggleNetSort}
                />
                <SortHeaderButton
                  col="method"
                  label="Method"
                  sortBy={sortBy}
                  sortDir={sortDir}
                  className="w-14 shrink-0"
                  onToggle={toggleNetSort}
                />
                {showSource && (
                  <SortHeaderButton
                    col="source"
                    label="Source"
                    sortBy={sortBy}
                    sortDir={sortDir}
                    className="w-14 shrink-0"
                    onToggle={toggleNetSort}
                  />
                )}
                <SortHeaderButton
                  col="name"
                  label="Name"
                  sortBy={sortBy}
                  sortDir={sortDir}
                  className="flex-1 min-w-0"
                  onToggle={toggleNetSort}
                />
                <SortHeaderButton
                  col="size"
                  label="Size"
                  sortBy={sortBy}
                  sortDir={sortDir}
                  alignRight
                  className="w-16 shrink-0"
                  onToggle={toggleNetSort}
                />
                <SortHeaderButton
                  col="duration"
                  label="Time"
                  sortBy={sortBy}
                  sortDir={sortDir}
                  alignRight
                  className="w-16 shrink-0"
                  onToggle={toggleNetSort}
                />
                {!net.selected && (
                  <button
                    onClick={() => void actions.setNetFilter({ sortBy: 'seq', sortDir: 'asc' })}
                    className="w-36 shrink-0 pl-2 py-0.5 rounded hover:bg-surface-raised text-left"
                  >
                    <text
                      className={cx(
                        'text-xs font-semibold',
                        sortBy === 'seq' ? 'text-muted' : 'text-faint',
                      )}
                    >
                      Waterfall
                    </text>
                  </button>
                )}
              </view>

              {net.rows.length === 0 ? (
                <view className="flex-1 items-center justify-center p-8 gap-2">
                  <text className="text-sm font-medium text-muted">
                    {net.total === 0 ? 'Waiting for network activity' : 'No requests match the filter'}
                  </text>
                  <text className="text-xs text-faint text-center">
                    Captures Logic HTTP / SSE / transfer and GPU View fetch() requests in real time.
                  </text>
                  {net.total > 0 && hasActiveNetFilter && (
                    <button
                      onClick={() => void actions.setNetFilter({ reset: true })}
                      className="mt-1 px-3 py-1 rounded bg-surface-raised border border-line hover:bg-neutral-soft"
                    >
                      <text className="text-xs font-medium text-accent">Reset Filters</text>
                    </button>
                  )}
                </view>
              ) : (
                <List
                  ref={netListRef}
                  items={net.rows}
                  getKey={(row) => row.id}
                  className="flex-1"
                  renderItem={(row) => {
                    const isSelected = row.id === data.selectedRequestId;
                    const tag = originTag(row);
                    return (
                      <button
                        onClick={() => void actions.selectRequest({ id: row.id })}
                        className={cx(
                          'flex-row items-center gap-2 px-3 py-1.5 border-b border-line/50 text-left',
                          isSelected
                            ? 'bg-accent-soft/80'
                            : row.isError
                              ? 'bg-danger-soft/20 hover:bg-danger-soft/35'
                              : 'hover:bg-surface-raised',
                        )}
                      >
                        <view className="w-14 shrink-0 flex-row">
                          <view className={cx('px-1.5 py-0.5 rounded', statusPillTone(row.statusClass))}>
                            <text className="font-mono text-xs font-semibold tabular-nums">
                              {row.statusLabel}
                            </text>
                          </view>
                        </view>
                        <text className="w-14 shrink-0 font-mono text-xs font-semibold text-text">
                          {row.method}
                        </text>
                        {showSource && (
                          <view className="w-14 shrink-0 flex-row">
                            <view className={cx('px-1.5 py-0.5 rounded', sourceBadgeTone(row.source))}>
                              <text className="text-xs font-medium uppercase">{row.source}</text>
                            </view>
                          </view>
                        )}
                        <view className="flex-1 min-w-0 flex-col">
                          <view className="flex-row items-center gap-1.5 min-w-0">
                            <text
                              className={cx(
                                'font-mono text-xs truncate',
                                row.isError ? 'text-danger font-medium' : 'text-text',
                              )}
                            >
                              {row.path || row.url}
                            </text>
                            {tag && (
                              <view className="px-1 py-0.5 rounded bg-warning-soft shrink-0">
                                <text className="text-xs font-semibold text-warning">{tag}</text>
                              </view>
                            )}
                            {row.isCached && (
                              <view className="px-1 py-0.5 rounded bg-success-soft shrink-0">
                                <text className="text-xs font-semibold text-success">CACHE</text>
                              </view>
                            )}
                            {row.isImage && (
                              <view className="px-1 py-0.5 rounded bg-info-soft shrink-0">
                                <text className="text-xs font-semibold text-info">IMG</text>
                              </view>
                            )}
                          </view>
                          {row.host && (
                            <text className="font-mono text-xs text-faint truncate">
                              {row.host}
                            </text>
                          )}
                        </view>
                        <text className="w-16 shrink-0 text-right font-mono text-xs text-muted tabular-nums">
                          {row.sizeLabel}
                        </text>
                        <text className="w-16 shrink-0 text-right font-mono text-xs text-muted tabular-nums">
                          {row.durationLabel}
                        </text>
                        {!net.selected && (
                          <view className="w-36 shrink-0 pl-2">
                            <view className="h-2.5 w-full rounded bg-surface-sunken overflow-hidden relative flex-row items-center">
                              <view style={{ width: `${row.startPct}%` }} />
                              {(row.setupPct ?? 0) > 0 && (
                                <view
                                  className="h-2 rounded-l bg-success"
                                  style={{ width: `${row.setupPct}%` }}
                                />
                              )}
                              {(row.sendPct ?? 0) > 0 && (
                                <view
                                  className={cx('h-2 bg-warning', (row.setupPct ?? 0) === 0 ? 'rounded-l' : '')}
                                  style={{ width: `${row.sendPct}%` }}
                                />
                              )}
                              <view
                                className={cx(
                                  'h-2',
                                  (row.setupPct ?? 0) === 0 && (row.sendPct ?? 0) === 0 ? 'rounded-l' : '',
                                  row.outcome === 'inFlight' ? 'bg-accent/55 rounded-r' : 'bg-accent',
                                )}
                                style={{ width: `${row.ttfbPct}%` }}
                              />
                              <view
                                className="h-2 rounded-r bg-info"
                                style={{ width: `${row.downloadPct}%` }}
                              />
                            </view>
                          </view>
                        )}
                      </button>
                    );
                  }}
                />
              )}
            </view>

            {/* Draggable split handle + Detail Drawer */}
            {net.selected && (
              <>
                <view
                  pointerAxis="x"
                  onPointer={onDividerPointer}
                  className={cx(
                    'w-1.5 cursor-col-resize shrink-0',
                    dragRatio.value !== null ? 'bg-accent' : 'bg-line/60 hover:bg-accent/70',
                  )}
                />
                <DetailDrawer
                  detail={net.selected}
                  detailTab={data.detailTab ?? 'headers'}
                  payloadMode={data.payloadMode ?? 'pretty'}
                  responseMode={data.responseMode ?? 'pretty'}
                  actions={actions}
                  collapsed={collapsedNodes.value}
                  onToggleNode={toggleJsonNode}
                  expandedLimits={expandedLimits.value}
                  onExpandLimit={expandJsonLimit}
                  failedImages={failedImages.value}
                  onImageError={markImageFailed}
                  onToggleFilterToken={toggleNetToken}
                />
              </>
            )}
          </view>
        </view>
      )}

      {/* Console Panel */}
      {tab === 'console' && (
        <view className="flex-1 flex-col overflow-hidden relative">
          {/* Console filter bar */}
          <view className="flex-row items-center gap-2 px-3 py-1.5 bg-surface-raised border-b border-line shrink-0 flex-wrap">
            <input
              ref={logSearchRef}
              aria-label="Filter console logs"
              value={logFilter.query}
              placeholder={`Filter logs (${formatChord(keyCaps('Mod+F'))})`}
              onChange={(value) => void actions.setLogFilter({ query: value })}
              keys={{
                Escape: () => {
                  if (logFilter.query) {
                    void actions.setLogFilter({ query: '' });
                  }
                },
              }}
              className="w-56 h-7 px-2.5 rounded-md bg-surface border border-line text-xs text-text"
            />

            <button
              onClick={() => showLogHelp.set(!showLogHelp.value)}
              aria-pressed={showLogHelp.value}
              aria-label="Toggle console filter syntax help"
              className={cx(
                'px-2 py-1 rounded border',
                showLogHelp.value
                  ? 'bg-accent-soft border-accent/40 text-accent'
                  : 'bg-surface border-line text-muted hover:bg-neutral-soft',
              )}
            >
              <text className={cx('font-mono text-xs font-semibold', showLogHelp.value ? 'text-accent' : 'text-muted')}>
                ?
              </text>
            </button>

            <button
              onClick={() => void actions.setLogFilter({ regex: !logFilter.regex })}
              aria-pressed={logFilter.regex}
              aria-label="Toggle regular expression filter"
              className={cx(
                'px-2 py-1 rounded border font-mono',
                logFilter.regex
                  ? 'bg-accent-soft border-accent/40 text-accent'
                  : 'bg-surface border-line text-muted hover:bg-neutral-soft',
              )}
            >
              <text className={cx('font-mono text-xs font-semibold', logFilter.regex ? 'text-accent' : 'text-muted')}>
                .*
              </text>
            </button>

            <view className="flex-row items-center gap-0.5 bg-surface-sunken p-0.5 rounded-md border border-line">
              {LOG_SOURCES.map((s) => {
                const active = logFilter.source === s.id;
                return (
                  <button
                    key={s.id}
                    onClick={() => void actions.setLogFilter({ source: s.id })}
                    className={cx(
                      'px-2 py-0.5 rounded',
                      active ? 'bg-surface text-text' : 'text-muted hover:bg-neutral-soft',
                    )}
                  >
                    <text className={cx('text-xs font-medium', active ? 'text-text' : 'text-muted')}>
                      {s.label}
                    </text>
                  </button>
                );
              })}
            </view>

            {showAppFilter && (
              <view className="flex-row items-center gap-0.5 bg-surface-sunken p-0.5 rounded-md border border-line">
                <button
                  onClick={() => void actions.setLogFilter({ app: 'all' })}
                  className={cx(
                    'px-2 py-0.5 rounded',
                    currentApp === 'all'
                      ? 'bg-surface text-text'
                      : 'text-muted hover:bg-neutral-soft',
                  )}
                >
                  <text
                    className={cx(
                      'text-xs font-medium',
                      currentApp === 'all' ? 'text-text' : 'text-muted',
                    )}
                  >
                    All Apps
                  </text>
                </button>
                {consoleApps.map((appid) => {
                  const active = currentApp === appid;
                  return (
                    <button
                      key={appid}
                      onClick={() => void actions.setLogFilter({ app: appid })}
                      className={cx(
                        'px-2 py-0.5 rounded',
                        active ? 'bg-surface text-text' : 'text-muted hover:bg-neutral-soft',
                      )}
                    >
                      <text
                        className={cx(
                          'font-mono text-xs font-medium',
                          active ? 'text-accent' : 'text-muted',
                        )}
                      >
                        {appid}
                      </text>
                    </button>
                  );
                })}
              </view>
            )}

            <view className="flex-row items-center gap-0.5 bg-surface-sunken p-0.5 rounded-md border border-line">
              <button
                aria-label="All levels"
                aria-pressed={allLevels}
                onClick={() => void actions.setLogFilter({ levels: [] })}
                className={cx('px-2 py-0.5 rounded', allLevels ? 'bg-accent-soft' : 'hover:bg-neutral-soft')}
              >
                <text className={cx('text-xs font-medium', allLevels ? 'text-accent' : 'text-muted')}>All levels</text>
              </button>
              {LOG_LEVELS.map((lvl) => {
                const active = !allLevels && logFilter.levels.includes(lvl.id);
                return (
                  <button
                    key={lvl.id}
                    aria-label={lvl.label}
                    onClick={(event) => void actions.setLogFilter(
                      event.altKey ? { levels: [lvl.id] } : { toggleLevel: lvl.id },
                    )}
                    aria-pressed={active}
                    className={cx(
                      'flex-row items-center gap-1 px-2 py-0.5 rounded',
                      !active ? 'hover:bg-neutral-soft' : lvl.id === 'error' ? 'bg-danger-soft'
                        : lvl.id === 'warn' ? 'bg-warning-soft' : 'bg-accent-soft',
                    )}
                  >
                    <text className={cx(
                      'text-xs font-medium',
                      !active ? 'text-muted' : lvl.id === 'error' ? 'text-danger'
                        : lvl.id === 'warn' ? 'text-warning' : 'text-accent',
                    )}>
                      {lvl.label}
                    </text>
                    <text className="font-mono text-xs tabular-nums text-muted">
                      {String(con.levelCounts?.[lvl.id] ?? 0)}
                    </text>
                  </button>
                );
              })}
            </view>

            <view className="flex-1" />

            {hasActiveLogFilter && (
              <button
                onClick={() => void actions.setLogFilter({ reset: true })}
                aria-label="Reset console filters"
                className="px-2 py-0.5 rounded bg-surface border border-line hover:bg-neutral-soft"
              >
                <text className="text-xs text-muted font-medium">Reset</text>
              </button>
            )}

            <button
              onClick={() =>
                void actions.setLogFilter({ collapseDups: !logFilter.collapseDups })
              }
              aria-pressed={logFilter.collapseDups}
              className={cx(
                'px-2 py-1 rounded border',
                logFilter.collapseDups
                  ? 'bg-accent-soft border-accent/30 text-accent'
                  : 'bg-surface border-line text-muted',
              )}
            >
              <text
                className={cx(
                  'font-mono text-xs font-medium',
                  logFilter.collapseDups ? 'text-accent' : 'text-muted',
                )}
              >
                ×N
              </text>
            </button>

            <text className="font-mono text-xs text-faint tabular-nums">
              {con.matched}/{con.total} logs{con.filtered < con.matched ? ` · ${con.filtered} rows` : ''}
            </text>
          </view>

          {showLogHelp.value && (
            <view className="flex-row items-center gap-1.5 px-3 py-1.5 bg-surface-sunken border-b border-line shrink-0 flex-wrap">
              <text className="text-xs font-semibold text-muted mr-1">Click to insert:</text>
              <text className="text-xs text-muted">Click levels to combine. Alt/Option-click to isolate one.</text>
              {LOG_FILTER_SYNTAX.map((item) => (
                <button
                  key={item.token}
                  onClick={() => toggleLogToken(item.token)}
                  className="flex-row items-center gap-1 px-2 py-0.5 rounded bg-surface border border-line hover:bg-neutral-soft"
                >
                  <text className="font-mono text-xs font-medium text-accent">{item.token}</text>
                  <text className="text-xs text-faint">{item.desc}</text>
                </button>
              ))}
            </view>
          )}

          {con.regexError && (
            <view className="px-3 py-1.5 bg-danger-soft border-b border-danger/30 shrink-0">
              <text className="font-mono text-xs text-danger">
                Invalid regex: {con.regexError}
              </text>
            </view>
          )}

          {/* Log List */}
          {con.rows.length === 0 ? (
            <view className="flex-1 items-center justify-center p-8 gap-2">
              <text className="text-sm font-medium text-muted">
                {con.total === 0 ? 'No logs captured yet' : 'No logs match the current filter'}
              </text>
              <text className="text-xs text-faint">
                Captures View, Logic, and Native logs across all levels from Runner startup.
              </text>
              {con.total > 0 && hasActiveLogFilter && (
                <button
                  onClick={() => void actions.setLogFilter({ reset: true })}
                  className="mt-1 px-3 py-1 rounded bg-surface-raised border border-line hover:bg-neutral-soft"
                >
                  <text className="text-xs font-medium text-accent">Reset Filters</text>
                </button>
              )}
            </view>
          ) : (
            <List
              ref={logListRef}
              items={con.rows}
              getKey={(row) => String(row.id)}
              anchor={autoScroll ? 'end' : undefined}
              scrollEdgeAction={(ev) => {
                if (ev.edge === 'end' && ev.reason === 'scroll') {
                  if (ev.at && !autoScroll) {
                    void actions.toggleAutoScroll({ enabled: true });
                  } else if (!ev.at && autoScroll) {
                    void actions.toggleAutoScroll({ enabled: false });
                  }
                }
              }}
              className="flex-1 bg-canvas"
              renderItem={(row) => {
                const rowKey = String(row.id);
                const hasStack = Boolean(row.stack);
                const isStackOpen = Boolean(expandedStacks.value[rowKey]);
                const hasJson = row.json !== undefined;
                const isJsonOpen = Boolean(expandedLogJson.value[rowKey]);

                return (
                  <view
                    className={cx(
                      'flex-row items-start gap-2 pr-3 py-1 border-b border-line/40',
                      logRowTone(row.level),
                    )}
                  >
                    <view className={cx('w-0.5 self-stretch shrink-0 mr-1', logAccentBar(row.level))} />
                    <text className="shrink-0 font-mono text-xs text-faint tabular-nums pt-0.5 mr-1">
                      {row.timeLabel}
                    </text>
                    <view className={cx('px-1.5 py-0.5 rounded shrink-0', sourceBadgeTone(row.source))}>
                      <text className="text-xs font-medium uppercase">{row.source}</text>
                    </view>
                    <view className={cx('w-12 py-0.5 rounded shrink-0 items-center justify-center', levelBadgeTone(row.level))}>
                      <text className="font-mono text-xs font-semibold uppercase">
                        {levelShortLabel(row.level)}
                      </text>
                    </view>
                    {consoleApps.length > 1 && row.appid && (
                      <button
                        onClick={() => toggleLogToken(`app:${row.appid}`)}
                        className="px-1.5 py-0.5 rounded bg-neutral-soft hover:bg-accent-soft shrink-0"
                      >
                        <text className="font-mono text-xs text-muted">{row.appid}</text>
                      </button>
                    )}
                    {row.repeat > 1 && (
                      <view className="px-1.5 py-0.5 rounded-full bg-accent-soft shrink-0">
                        <text className="font-mono text-xs font-semibold text-accent tabular-nums">
                          ×{row.repeat}
                        </text>
                      </view>
                    )}
                    <view className="flex-1 min-w-0 flex-col gap-1">
                      {hasStack ? (
                        <view className="flex-col gap-1">
                          <view className="flex-row items-center gap-1.5 flex-wrap">
                            <text
                              className={cx(
                                'font-mono text-xs select-text break-all',
                                row.level === 'error' ? 'text-danger font-medium' : 'text-text',
                              )}
                            >
                              {row.headline ?? row.message}
                            </text>
                            <button
                              onClick={() => toggleStack(rowKey)}
                              aria-expanded={isStackOpen}
                              className="px-1.5 py-0.5 rounded bg-surface-raised border border-line hover:bg-neutral-soft shrink-0"
                            >
                              <text className="font-mono text-xs font-medium text-accent">
                                {isStackOpen
                                  ? '▾ Hide stack'
                                  : `▸ Stack (${row.stackLines ?? 1})`}
                              </text>
                            </button>
                            {row.topFrame && (
                              <view className="px-1.5 py-0.5 rounded bg-neutral-soft shrink-0">
                                <text className="font-mono text-xs text-muted select-text">
                                  {row.topFrame}
                                </text>
                              </view>
                            )}
                          </view>
                          {isStackOpen && (
                            <view className="p-2 rounded bg-surface-sunken border border-line/70">
                              <text className="font-mono text-xs text-muted select-text whitespace-pre-wrap break-all">
                                {row.stack}
                              </text>
                            </view>
                          )}
                        </view>
                      ) : hasJson ? (
                        <view className="flex-col gap-1">
                          <view className="flex-row items-center gap-1.5 flex-wrap">
                            {row.jsonPrefix && (
                              <text className="font-mono text-xs text-text select-text break-all">
                                {row.jsonPrefix}
                              </text>
                            )}
                            <button
                              onClick={() => toggleLogJson(rowKey)}
                              aria-expanded={isJsonOpen}
                              className="px-1.5 py-0.5 rounded bg-surface-raised border border-line hover:bg-neutral-soft text-left"
                            >
                              <text className="font-mono text-xs text-accent">
                                {isJsonOpen
                                  ? '▾ Hide JSON'
                                  : `▸ ${row.jsonSummary ?? 'JSON'}`}
                              </text>
                            </button>
                          </view>
                          {isJsonOpen && (
                            <view className="p-2 rounded bg-surface-sunken border border-line">
                              <JsonNode
                                name={null}
                                value={row.json}
                                path={`log-${rowKey}`}
                                depth={0}
                                collapsed={collapsedNodes.value}
                                onToggle={toggleJsonNode}
                                expandedLimits={expandedLimits.value}
                                onExpandLimit={expandJsonLimit}
                              />
                            </view>
                          )}
                        </view>
                      ) : (
                        <text className="font-mono text-xs text-text select-text whitespace-pre-wrap break-all">
                          {row.message}
                        </text>
                      )}
                      {(row.path || row.target) && (
                        <text className="font-mono text-xs text-faint truncate">
                          {row.path ?? row.target}
                        </text>
                      )}
                    </view>
                    <button
                      onClick={() =>
                        void actions.copyText({
                          text: `[${row.timeLabel}] [${row.source}/${row.level}] ${row.message}`,
                          label: 'Copied log line',
                        })
                      }
                      className="px-1.5 py-0.5 rounded hover:bg-neutral-soft shrink-0"
                    >
                      <text className="text-xs text-faint">Copy</text>
                    </button>
                  </view>
                );
              }}
            />
          )}

          {/* Jump to bottom pill when auto-scroll is paused */}
          {!autoScroll && con.rows.length > 0 && (
            <button
              onClick={() => {
                void actions.toggleAutoScroll({ enabled: true });
                logListRef.scrollToIndex(con.rows.length - 1, { align: 'end' });
              }}
              className="absolute right-4 bottom-4 px-3 py-1.5 rounded-full bg-accent-solid shadow-md"
            >
              <text className="text-xs font-semibold text-on-accent-solid">↓ Jump to bottom</text>
            </button>
          )}
        </view>
      )}

      {/* Mock Panel */}
      {tab === 'mock' && data?.mock && <MockPanel mock={data.mock} actions={actions} />}

      {/* Transient Toast — anchored bottom-left so it never overlaps Console's bottom-right pill */}
      {showToast && (
        <button
          onClick={() => dismissedToastSeq.set(showToast.seq)}
          className="absolute left-4 bottom-4 px-3 py-1.5 rounded-lg bg-media/90 shadow-md"
        >
          <text className="text-xs font-medium text-on-media">{showToast.text}</text>
        </button>
      )}
    </view>
  );
}
