// The Mock tab: who answers the app's calls in this dev session, and the scenario on top.
import { cx, useLocal } from '@lingxia/view';

type Selected = 'mock' | 'real' | 'mixed';

type MockRow = { key: string; hits: number; selected: Selected; hiddenBy?: string };

type MockApp = {
  appid: string;
  selection: string;
  /** What a call without a handler gets. */
  rest: 'mock' | 'real';
  http: MockRow[];
  native: MockRow[];
  unhandled: { method: string; url: string; key: string | null; count: number; last: string }[];
  errors: { key: string; message: string; count: number; last: string }[];
  since: string;
  reason: string;
};

type MockFunctions = {
  unavailable?: string;
  mocked?: number;
  total?: number;
  rows?: MockRow[];
};

type Scenario = {
  name: string;
  group?: string;
  about?: string | null;
  active?: boolean;
  error?: string;
  stateful?: boolean;
  entries?: { label: string; page: string }[] | null;
};

type MockSession = {
  whole: Selected;
  /** What an app without mocks gets. */
  rest: 'mock' | 'real';
  apps: MockApp[];
  functions: MockFunctions | null;
  scenario: {
    label: string;
    installedMs?: number;
    otherStream?: boolean;
    appid: string | null;
    rules: { index: number; target: string; hits?: number; installed?: boolean }[];
    suspended: boolean;
  } | null;
  /** Null until read. */
  scenarios: Scenario[] | null;
  testRun: boolean;
  changing: boolean;
  blocked: boolean;
  /** The companion still answers from a scenario that was cleared. */
  /** `mocks/` directories that did not load as they were saved last. */
  loadErrors: { appid: string; error: string }[];
  rulesLeft: true | 'unknown' | null;
};

export type MockData = {
  phase: 'loading' | 'offline' | 'ready';
  note: string | null;
  pending: string | null;
  error: string | null;
  restart: boolean;
  /** The session below is from before the last change, or from when the tab was last shown. */
  stale: boolean;
  scenariosNote: string | null;
  session: MockSession | null;
};

export type MockActions = {
  selectMock: (p: { mode: 'all' | 'none'; target?: string }) => Promise<unknown>;
  useScenario: (p: { name: string }) => Promise<unknown>;
  setNetFilter: (p: { reset: boolean; query: string }) => Promise<unknown>;
  setTab: (p: { tab: string }) => Promise<unknown>;
  reloadMockApp: () => Promise<unknown>;
  openScenarioEntry: (p: { name: string; page: string }) => Promise<unknown>;
  clearScenario: () => Promise<unknown>;
  resetMocks: () => Promise<unknown>;
  setMockRestart: (p: { restart: boolean }) => Promise<unknown>;
  dismissMockError: () => Promise<unknown>;
  copyText: (p: { text: string; label?: string }) => Promise<unknown>;
};

const SIDES = [
  { id: 'mock', label: 'Mock', mode: 'all' },
  { id: 'real', label: 'Real', mode: 'none' },
] as const;

function Sides({
  label,
  selected,
  disabled,
  onSelect,
}: {
  label: string;
  selected: Selected;
  disabled: boolean;
  onSelect: (mode: 'all' | 'none') => void;
}) {
  return (
    <view
      aria-label={label}
      className="flex-row items-center gap-0.5 bg-surface-sunken p-0.5 rounded-md border border-line shrink-0"
    >
      {SIDES.map((side) => {
        const active = selected === side.id;
        return (
          <button
            key={side.id}
            aria-label={`${label}: ${side.label}`}
            aria-pressed={active}
            disabled={disabled}
            onClick={() => {
              if (!active) onSelect(side.mode);
            }}
            className={cx(
              'px-2 py-0.5 rounded',
              active
                ? side.id === 'mock'
                  ? 'bg-accent-soft'
                  : 'bg-surface'
                : disabled
                  ? ''
                  : 'hover:bg-neutral-soft',
            )}
          >
            <text
              className={cx(
                'text-xs font-medium',
                active
                  ? side.id === 'mock'
                    ? 'text-accent'
                    : 'text-text'
                  : disabled
                    ? 'text-faint'
                    : 'text-muted',
              )}
            >
              {side.label}
            </text>
          </button>
        );
      })}
    </view>
  );
}

function Rows({
  title,
  note,
  rows,
  disabled,
  onSelect,
}: {
  title: string;
  note?: string;
  rows: MockRow[];
  disabled: boolean;
  onSelect: (mode: 'all' | 'none', key: string) => void;
}) {
  return (
    <view className="flex-col">
      <view className="flex-row items-center gap-2 px-3 h-7 bg-surface border-b border-line">
        <text className="flex-1 text-xs font-semibold text-muted">{title}</text>
        <text className="font-mono text-xs text-faint tabular-nums">
          {note ?? String(rows.length)}
        </text>
      </view>
      {rows.map((row) => (
        <view
          key={row.key}
          className="flex-row items-center gap-3 px-3 py-1.5 border-b border-line/50"
        >
          <Sides
            label={row.key}
            selected={row.selected}
            disabled={disabled}
            onSelect={(mode) => onSelect(mode, row.key)}
          />
          <view className="flex-1 min-w-0 flex-col">
            <text
              className={cx(
                'font-mono text-xs select-text break-all',
                row.hiddenBy ? 'text-faint' : 'text-text',
              )}
            >
              {row.key}
            </text>
            {row.hiddenBy && (
              <text className="text-xs text-warning">
                Never answers: {row.hiddenBy} comes first and matches the same calls
              </text>
            )}
            {row.selected === 'mixed' && (
              <text className="text-xs text-muted">
                Another target sends some of these calls the other way
              </text>
            )}
          </view>
          <text
            className={cx(
              'w-12 shrink-0 text-right font-mono text-xs tabular-nums',
              row.hits > 0 ? 'text-text' : 'text-faint',
            )}
          >
            {row.hits}×
          </text>
        </view>
      ))}
    </view>
  );
}

function Notice({
  tone,
  text,
  action,
  onAction,
  disabled,
}: {
  tone: 'danger' | 'warning' | 'info';
  text: string;
  action?: string;
  onAction?: () => void;
  disabled?: boolean;
}) {
  const bar = {
    danger: 'bg-danger-soft border-danger/30',
    warning: 'bg-warning-soft border-warning/30',
    info: 'bg-info-soft border-info/30',
  }[tone];
  const ink = { danger: 'text-danger', warning: 'text-warning', info: 'text-info' }[tone];
  return (
    <view className={cx('flex-row items-start gap-3 px-3 py-1.5 border-b shrink-0', bar)}>
      <scroll className="flex-1 min-w-0 max-h-24">
        <text className={cx('text-xs select-text', ink)}>{text}</text>
      </scroll>
      {action && onAction && (
        <button
          disabled={disabled}
          onClick={onAction}
          className="px-2 py-0.5 rounded bg-surface border border-line hover:bg-neutral-soft shrink-0"
        >
          <text className={cx('text-xs font-medium', disabled ? 'text-faint' : 'text-text')}>
            {action}
          </text>
        </button>
      )}
    </view>
  );
}

function AppHandlers({
  app,
  named,
  filtering,
  disabled,
  actions,
}: {
  app: MockApp;
  named: boolean;
  filtering: boolean;
  disabled: boolean;
  actions: MockActions;
}) {
  const select = (mode: 'all' | 'none', target: string) =>
    void actions.selectMock({ mode, target });
  return (
    <view className="flex-col border-b border-line">
      <view className="flex-col gap-0.5 px-3 py-2 border-b border-line">
        {named && (
          <text className="font-mono text-xs font-semibold text-text">{app.appid}</text>
        )}
        <text className="text-xs text-muted select-text">{app.selection}</text>
      </view>
      {app.unhandled.map((call) => (
        <view
          key={`${call.method} ${call.url}`}
          className="flex-row items-center gap-3 px-3 py-1.5 bg-danger-soft/20 border-b border-line/50"
        >
          <view className="flex-1 min-w-0 flex-col">
            <text className="font-mono text-xs text-danger select-text break-all">
              {call.method} {call.url}
            </text>
            <text className="text-xs text-muted select-text">
              No handler answered {call.count}×, last at {call.last}
              {call.key ? `. Add the key ${JSON.stringify(call.key)}` : ''}
            </text>
          </view>
          {call.key && (
            <button
              aria-label={`Copy key ${call.key}`}
              onClick={() =>
                void actions.copyText({
                  text: JSON.stringify(call.key),
                  label: 'Copied handler key',
                })
              }
              className="px-2 py-0.5 rounded bg-surface border border-line hover:bg-neutral-soft shrink-0"
            >
              <text className="text-xs font-medium text-text">Copy key</text>
            </button>
          )}
        </view>
      ))}
      {app.errors.map((failure) => (
        <view
          key={`${failure.key} ${failure.message}`}
          className="flex-col px-3 py-1.5 bg-danger-soft/20 border-b border-line/50"
        >
          <text className="font-mono text-xs text-danger select-text break-all">
            {failure.message}
          </text>
          <text className="text-xs text-muted select-text">
            {failure.key} failed {failure.count}×, last at {failure.last}
          </text>
        </view>
      ))}
      {!filtering && app.http.length === 0 && app.rest === 'mock' && (
        <text className="px-3 py-1.5 text-xs text-warning border-b border-line/50">
          HTTP calls fail: they are mocked, and no handler takes one
        </text>
      )}
      {app.http.length > 0 && (
        <Rows title="HTTP" rows={app.http} disabled={disabled} onSelect={select} />
      )}
      {app.native.length > 0 && (
        <Rows title="Native" rows={app.native} disabled={disabled} onSelect={select} />
      )}
      <text className="px-3 py-1.5 text-xs text-muted">
        Handler state and hits since {app.since} ({app.reason})
      </text>
    </view>
  );
}

function Functions({
  functions,
  disabled,
  actions,
}: {
  functions: MockFunctions;
  disabled: boolean;
  actions: MockActions;
}) {
  if (functions.unavailable) {
    return (
      <view className="flex-row items-center gap-2 px-3 py-1.5 border-b border-line">
        <text className="text-xs font-semibold text-muted">Functions</text>
        <text className="flex-1 min-w-0 text-xs text-muted">{functions.unavailable}</text>
      </view>
    );
  }
  return (
    <Rows
      title="Functions"
      note={`${functions.mocked}/${functions.total} mocked`}
      rows={functions.rows ?? []}
      disabled={disabled}
      onSelect={(mode, target) => void actions.selectMock({ mode, target })}
    />
  );
}

function Scenarios({
  session,
  note,
  disabled,
  actions,
}: {
  session: MockSession;
  note: string | null;
  disabled: boolean;
  actions: MockActions;
}) {
  const filter = useLocal('');
  const query = filter.value.trim().toLowerCase();
  const preview = useLocal('');
  const visible = (session.scenarios ?? []).filter(
    (item) => !query || item.group?.toLowerCase().includes(query) || item.name.toLowerCase().includes(query) || item.about?.toLowerCase().includes(query),
  );
  return (
    <view className="h-2/5 sm:h-auto sm:w-80 shrink-0 flex-col border-b sm:border-b-0 sm:border-r border-line bg-surface">
      <view className="flex-row items-center gap-2 px-3 py-1.5 border-b border-line shrink-0">
        <text className="text-xs font-semibold text-text">Scenarios</text>
        <input
          aria-label="Filter scenarios"
          placeholder="Filter scenarios"
          value={filter.value}
          onChange={(value) => filter.set(value)}
          keys={{ Escape: () => filter.set('') }}
          className="flex-1 min-w-0 h-7 px-2 rounded-md bg-canvas border border-line text-xs text-text"
        />
      </view>
      <scroll className="flex-1">
        {query && visible.length === 0 && (
          <text className="px-3 py-2 text-xs text-muted">No matching scenarios</text>
        )}
        {note && <text className="px-3 py-2 text-xs text-danger select-text">{note}</text>}
        {!note && session.scenarios?.length === 0 && (
          <text className="px-3 py-2 text-xs text-muted">
            None yet. Each JSON file under tests/scenarios/ is one.
          </text>
        )}
        {visible.map((scenario, index) => {
          const open = preview.value === scenario.name;
          const [file, variant] = scenario.name.split(':');
          const heading = scenario.group && file !== visible[index - 1]?.name.split(':')[0];
          return (
            <view key={scenario.name} className="flex-col border-b border-line/50">
              {heading && (
                <text className="px-3 py-1 text-xs font-semibold text-muted bg-surface-sunken">{scenario.group}</text>
              )}
              <view className={cx('flex-row items-center gap-2 px-3 py-1', scenario.active && 'bg-accent-soft')}>
                <button
                  aria-label={`Preview scenario ${scenario.name}`}
                  aria-expanded={open}
                  onClick={() => preview.set(open ? '' : scenario.name)}
                  className="flex-1 min-w-0 flex-col items-start py-1 rounded hover:bg-neutral-soft"
                >
                  <text className={cx('text-xs break-all', scenario.active ? 'font-semibold text-accent' : 'text-text')}>
                    {open ? '▾ ' : '▸ '}{variant ?? file}
                  </text>
                </button>
                {scenario.active ? (
                  <text className="text-xs font-medium text-accent">Active</text>
                ) : !scenario.error && (
                  <button
                    aria-label={`Use scenario ${scenario.name}`}
                    disabled={disabled}
                    onClick={() => void actions.useScenario({ name: scenario.name })}
                    className="px-2 py-0.5 rounded border shrink-0 bg-surface-raised border-line hover:bg-neutral-soft"
                  >
                    <text className={cx('text-xs font-medium', disabled ? 'text-faint' : 'text-text')}>Use</text>
                  </button>
                )}
              </view>
              {scenario.error ? (
                <text className="px-3 pb-2 text-xs text-danger">{scenario.error}</text>
              ) : (open || scenario.active || query) && (
                <view className="px-3 pb-2 gap-1 flex-col">
                  <text className="text-xs text-muted select-text">{scenario.about || scenario.name}</text>
                  {scenario.entries && scenario.entries.length > 0 && !scenario.active && (
                    <text className="text-xs text-muted">Pages · {scenario.entries.map((entry) => entry.label).join(', ')}</text>
                  )}
                </view>
              )}
            </view>
          );
        })}
      </scroll>
    </view>
  );
}

function ActiveScenario({
  active,
  item,
  disabled,
  actions,
}: {
  active: NonNullable<MockSession['scenario']>;
  item?: Scenario;
  disabled: boolean;
  actions: MockActions;
}) {
  const expanded = useLocal(false);
  const counted = active.rules.filter((rule) => typeof rule.hits === 'number');
  const matched = counted.filter((rule) => (rule.hits ?? 0) > 0).length;
  const exhausted = active.rules.length > 0 && active.rules.every((rule) => rule.installed === false);
  const unknown = active.rules.length - counted.length;
  return (
    <view className="flex-col shrink-0 border-b border-line bg-accent-soft">
      <view className="flex-row items-center gap-2 px-3 py-1.5">
        <view className="flex-1 min-w-0 flex-col">
          <text className="text-xs font-semibold text-accent truncate">
            {active.suspended ? 'Paused' : 'Active'} · {active.label}
          </text>
          <text className="text-xs text-muted">
            {active.suspended
              ? 'Paused during the test run'
              : exhausted ? 'All rules used up. New requests follow the handler selection.'
              : unknown > 0
                ? `Rules matched: ${matched} · ${unknown} unknown`
                : matched === 0
                  ? 'No matches yet. Trigger a request in the app.'
                  : `Rules matched: ${matched} of ${active.rules.length}`}
          </text>
        </view>
        {!!active.installedMs && (
          <button
            aria-label="Network since scenario activation"
            onClick={() => {
              const owner = active.appid ? ` owner:${active.appid}` : '';
              void actions.setNetFilter({ reset: true, query: `since:${active.installedMs}${owner}` });
              void actions.setTab({ tab: 'network' });
            }}
            className="px-2 py-1 rounded hover:bg-neutral-soft shrink-0"
          >
            <text className="text-xs font-medium text-accent">Network</text>
          </button>
        )}
        <button
          aria-expanded={expanded.value}
          onClick={() => expanded.set(!expanded.value)}
          className="px-2 py-1 rounded hover:bg-neutral-soft shrink-0"
        >
          <text className="text-xs font-medium text-accent">{expanded.value ? 'Hide rules' : 'Show rules'}</text>
        </button>
        <button
          disabled={disabled}
          onClick={() => void actions.clearScenario()}
          className="px-2 py-1 rounded bg-surface border border-line hover:bg-neutral-soft shrink-0"
        >
          <text className={cx('text-xs font-medium', disabled ? 'text-faint' : 'text-text')}>Clear</text>
        </button>
      </view>
      {active.otherStream && !active.suspended && (
        <text className="text-xs text-warning px-3 pb-2">An SSE stream outside this scenario is still open. Live updates may change the app.</text>
      )}
      {item && !active.suspended && (item.stateful || !!item.entries?.length) && (
        <view className="flex-row flex-wrap items-center gap-2 px-3 pb-2">
          {item.stateful && (
            <button disabled={disabled} onClick={() => void actions.useScenario({ name: item.name })}
              className="rounded px-2 py-1 bg-surface border border-line hover:bg-neutral-soft">
              <text className="text-xs font-medium text-text">Reset state</text>
            </button>
          )}
          {item.entries?.map((entry, index) => (
            <button key={String(index)} disabled={disabled}
              onClick={() => void actions.openScenarioEntry({ name: item.name, page: entry.page })}
              className="rounded px-2 py-1 bg-surface border border-line hover:bg-neutral-soft">
              <text className="text-xs font-medium text-accent">Open {entry.label}</text>
            </button>
          ))}
        </view>
      )}
      {expanded.value && (
        <scroll className="max-h-32 bg-surface border-t border-line">
          <text className="px-3 py-1 text-xs text-muted">
            {active.suspended ? 'Paused' : `Answers ${active.appid ?? 'the app'} before the handlers`}
          </text>
          {active.rules.map((rule) => (
            <view key={String(rule.index)} className="flex-row items-start gap-2 px-3 py-1">
              <text className="font-mono text-xs text-faint">{rule.index}</text>
              <text className="flex-1 min-w-0 font-mono text-xs text-text select-text break-all">
                {rule.target}
              </text>
              <text className="shrink-0 font-mono text-xs text-muted tabular-nums">
                {rule.installed === false ? 'used up · ' : ''}
                {rule.hits ?? '?'}×
              </text>
            </view>
          ))}
        </scroll>
      )}
    </view>
  );
}

export function MockPanel({ mock, actions }: { mock: MockData; actions: MockActions }) {
  const filter = useLocal('');
  const query = filter.value.trim().toLowerCase();
  const scope = useLocal('All');
  const filtering = !!query || scope.value !== 'All';
  const issues = scope.value === 'Unhandled' || scope.value === 'Errors';
  const matches = (row: MockRow) => row.key.toLowerCase().includes(query) && (
    scope.value === 'All' || (scope.value === 'Used' && row.hits > 0) ||
    (scope.value === 'Real' && row.selected === 'real') ||
    (scope.value === 'Mocked' && row.selected === 'mock')
  );
  const session = mock.session;
  // Stays when the session is gone: what failed may be why.
  const failure = mock.error && (
    <Notice
      tone="danger"
      text={mock.error}
      action="Dismiss"
      onAction={() => void actions.dismissMockError()}
    />
  );
  if (!session) {
    return (
      <view className="flex-1 flex-col overflow-hidden">
        {failure}
        <view className="flex-1 items-center justify-center p-8 gap-2">
          <text className="text-sm font-medium text-muted">
            {mock.phase === 'offline' ? 'No dev session' : 'Reading the dev session'}
          </text>
          {mock.note && <text className="text-xs text-muted text-center">{mock.note}</text>}
        </view>
      </view>
    );
  }
  const busy = mock.pending !== null || session.changing;
  const disabled = busy || mock.stale || session.testRun || mock.phase !== 'ready';
  const empty = session.apps.length === 0;
  const apps = filtering ? session.apps.map((app) => ({
    ...app,
    http: app.http.filter(matches),
    native: app.native.filter(matches),
    unhandled: !issues ? app.unhandled : scope.value === 'Errors' ? [] :
      app.unhandled.filter((call) => `${call.method} ${call.url} ${call.key ?? ''}`.toLowerCase().includes(query)),
    errors: !issues ? app.errors : scope.value === 'Unhandled' ? [] :
      app.errors.filter((err) => `${err.key} ${err.message}`.toLowerCase().includes(query)),
  })) : session.apps;
  const functions = issues ? null : session.functions && filtering
    ? { ...session.functions, rows: session.functions.rows?.filter(matches) } : session.functions;
  return (
    <view className="flex-1 flex-col overflow-hidden">
      <view className="flex-row flex-wrap items-center gap-2 px-3 py-1.5 bg-surface-raised border-b border-line shrink-0">
        <text className="text-xs font-medium text-muted">All apps</text>
        <Sides
          label="All apps"
          selected={session.whole}
          disabled={disabled}
          onSelect={(mode) => void actions.selectMock({ mode })}
        />
        {session.whole === 'mixed' && (
          <text className="text-xs font-semibold text-accent">Mixed</text>
        )}
        <text className="flex-1 min-w-40 text-xs text-muted truncate">
          {mock.pending
            ? `${mock.pending}…`
            : busy
              ? 'Another change is in progress…'
              : mock.stale
                ? 'Reading the selection…'
                : session.scenario && !session.scenario.suspended
                  ? 'Scenario rules take priority over Mock and Real.'
                  : mock.restart
                    ? 'Reload the lxapp after changes. Runner stays open.'
                    : 'Changes apply to new requests.'}
        </text>
        <button disabled={disabled} onClick={() => void actions.reloadMockApp()}
          className="px-2 py-1 rounded border bg-surface border-line hover:bg-neutral-soft">
          <text className="text-xs font-medium text-text">Reload app</text>
        </button>
        <button
          onClick={() => void actions.setMockRestart({ restart: !mock.restart })}
          aria-pressed={mock.restart}
          className={cx(
            'px-2 py-1 rounded border',
            mock.restart
              ? 'bg-accent-soft border-accent/30'
              : 'bg-surface border-line hover:bg-neutral-soft',
          )}
        >
          <text className={cx('text-xs font-medium', mock.restart ? 'text-accent' : 'text-muted')}>
            Auto-reload app
          </text>
        </button>
        <button
          disabled={disabled}
          onClick={() => void actions.resetMocks()}
          className="px-2 py-1 rounded bg-surface border border-line hover:bg-neutral-soft"
        >
          <text className={cx('text-xs font-medium', disabled ? 'text-faint' : 'text-text')}>
            Reset mocks
          </text>
        </button>
      </view>

      {failure}
      {mock.note && <Notice tone="warning" text={mock.note} />}
      {session.loadErrors.map((failed) => (
        <Notice
          key={failed.appid}
          tone="danger"
          text={`mocks/ of ${failed.appid} does not load${
            session.apps.some((app) => app.appid === failed.appid)
              ? ', so what loaded before answers'
              : ''
          }: ${failed.error}`}
        />
      ))}
      {session.blocked && !busy && (
        <Notice
          tone="danger"
          text="The app's network calls are blocked: a scenario change did not finish on both sides."
          action="Clear scenario"
          disabled={disabled}
          onAction={() => void actions.clearScenario()}
        />
      )}
      {session.rulesLeft && !session.blocked && !busy && (
        <Notice
          tone="danger"
          text={
            session.rulesLeft === true
              ? 'Function rules of a cleared scenario still answer: the companion did not drop them.'
              : 'Function rules of a cleared scenario may still answer: the companion does not say.'
          }
          action="Clear scenario"
          disabled={disabled}
          onAction={() => void actions.clearScenario()}
        />
      )}
      {session.testRun && (
        <Notice tone="info" text="A test run is active. Its answers cannot be changed until it ends." />
      )}

      <view className="flex-1 flex-col sm:flex-row overflow-hidden">
        <Scenarios
          session={session}
          note={mock.scenariosNote}
          disabled={disabled}
          actions={actions}
        />
        <view className="flex-1 min-w-0 flex-col overflow-hidden">
          {session.scenario && (
            <ActiveScenario
              key={session.scenario.label}
              active={session.scenario}
              item={session.scenarios?.find((row) => row.active)}
              disabled={disabled}
              actions={actions}
            />
          )}
          <view className="flex-row flex-wrap items-center gap-2 px-3 py-1.5 bg-surface border-b border-line shrink-0">
            <text className="text-xs font-semibold text-text">Handlers</text>
            <input
              aria-label="Filter handlers"
              placeholder={issues ? "Filter issues" : "Filter by method or key"}
              value={filter.value}
              onChange={(value) => filter.set(value)}
              keys={{ Escape: () => filter.set('') }}
              className="flex-1 min-w-0 h-7 px-2 rounded-md bg-canvas border border-line text-xs text-text"
            />
            <view className="flex-row items-center gap-0.5 bg-surface-sunken p-0.5 rounded-md border border-line">
              {['All', 'Mocked', 'Real', 'Used', 'Unhandled', 'Errors'].map((name) => (
                <button key={name} aria-label={`Filter handlers: ${name}`} aria-pressed={scope.value === name}
                  onClick={() => scope.set(name)}
                  className={cx('px-2 py-0.5 rounded', scope.value === name ? 'bg-surface' : 'hover:bg-neutral-soft')}>
                  <text className={cx('text-xs font-medium', scope.value === name ? 'text-accent' : 'text-muted')}>{name}</text>
                </button>
              ))}
            </view>
          </view>
          <scroll className="flex-1 bg-canvas">
            {filtering && !apps.some((app) => issues
              ? app.unhandled.length || app.errors.length
              : app.http.length || app.native.length) && !functions?.rows?.length && (
                <text className="px-3 py-2 text-xs text-muted">{issues ? 'No matching issues' : 'No matching handlers'}</text>
              )}
            {empty && session.loadErrors.length === 0 && (
              <view className="flex-col gap-1 px-3 py-3 border-b border-line">
                <text className="text-xs font-medium text-muted">No mock handlers are loaded</text>
                <text className="text-xs text-muted">
                  {session.rest === 'mock' ? 'HTTP calls fail while they are mocked. ' : ''}
                  Add mocks/index.ts to the lxapp; it loads without a restart.
                </text>
              </view>
            )}
            {apps.map((app) => (
              <AppHandlers
                key={app.appid}
                app={app}
                filtering={filtering}
                named={session.apps.length > 1}
                disabled={disabled}
                actions={actions}
              />
            ))}
            {functions && (
              <Functions
                functions={functions}
                disabled={disabled}
                actions={actions}
              />
            )}
          </scroll>
        </view>
      </view>
    </view>
  );
}
