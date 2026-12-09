import { useAction, useEnv, useLocal, type JSX } from '@lingxia/view';
import type { PageConfig } from '@lingxia/logic';
import type { View } from './$types';

export const config = { navigationBar: 'none' } satisfies PageConfig;

type Data = View['data'];
type Actions = View['actions'];
type Editor = NonNullable<Data['editors']>['pages'][string];
type Shape = Editor['shape'];

const field = 'px-2.5 py-1.5 rounded-md border border-line-strong bg-surface text-sm';
const code = `${field} font-mono text-xs`;
const primary = 'min-h-8 px-3 rounded-md bg-accent-solid text-on-accent-solid text-sm font-medium items-center justify-center active:opacity-80 disabled:opacity-40';
const quiet = 'min-h-7 px-2.5 rounded-md bg-text/8 text-sm items-center justify-center active:opacity-70 disabled:opacity-40';

const shapes: { value: Shape; label: string }[] = [
  { value: 'cover', label: 'Cover' },
  { value: 'sheet', label: 'Sheet' },
  { value: 'drawer', label: 'Drawer' },
];

/** Why a JSON editor's text cannot be read, or null; the driver judges what it holds. */
function jsonProblem(text: string): string | null {
  if (text.trim() === '') return null;
  try {
    JSON.parse(text);
    return null;
  } catch {
    return 'Not valid JSON';
  }
}

function sizeProblem(shape: Shape, size: string): string | null {
  const trimmed = size.trim();
  if (shape === 'cover' || trimmed === '') return null;
  return Number.isNaN(Number(trimmed)) ? 'Not a number' : null;
}

function Segmented<T extends string>(props: {
  label: string;
  options: { value: T; label: string }[];
  value: T | null;
  onChange: (value: T) => void;
  disabled?: boolean;
}) {
  return (
    <view role="radiogroup" aria-label={props.label} className="flex-row p-0.5 gap-0.5 rounded-md bg-surface-sunken">
      {props.options.map(option => (
        <button
          key={option.value}
          role="radio"
          aria-checked={option.value === props.value}
          disabled={props.disabled}
          onClick={() => props.onChange(option.value)}
          className={`px-2.5 py-1 rounded text-xs ${option.value === props.value ? 'bg-surface text-text font-medium shadow-sm' : 'text-muted'}`}
        >
          {option.label}
        </button>
      ))}
    </view>
  );
}

function Section(props: { title: string; count: number; empty: string; children?: JSX.Element | JSX.Element[] }) {
  return (
    <view className="gap-2">
      <view className="flex-row items-center gap-2">
        <text role="heading" aria-level={2} className="text-xs font-semibold uppercase tracking-wide text-muted">{props.title}</text>
        <text className="text-xs text-faint tabular-nums">{props.count}</text>
      </view>
      {props.count === 0 ? <text className="text-sm text-faint">{props.empty}</text> : props.children}
    </view>
  );
}

function Problem(props: { text: string | null }) {
  return props.text ? <text role="alert" className="text-xs text-danger">{props.text}</text> : null;
}

function PageCard(props: { name: string; saved: Editor; busy: boolean; actions: Actions }) {
  const params = useLocal(props.saved.params);
  const shape = useLocal<Shape>(props.saved.shape);
  const size = useLocal(props.saved.size);
  const open = useAction(props.actions.open);
  const paramsProblem = jsonProblem(params.value);
  const sizeIssue = sizeProblem(shape.value, size.value);
  return (
    <view className="rounded-lg border border-line bg-surface p-3 gap-2.5">
      <view className="flex-row items-center gap-3">
        <text className="flex-1 min-w-0 truncate font-mono text-sm font-medium">{props.name}</text>
        <button
          data-testid={`open-${props.name}`}
          disabled={props.busy || open.pending || !!paramsProblem || !!sizeIssue}
          onClick={() => open.run({ page: props.name, editor: { params: params.value, shape: shape.value, size: size.value } })}
          className={primary}
        >
          Open
        </button>
      </view>
      <view className="flex-row flex-wrap items-center gap-3">
        <Segmented label={`Placement of ${props.name}`} options={shapes} value={shape.value} onChange={value => shape.set(value)} />
        {shape.value === 'cover' ? null : (
          <input
            bind={size}
            inputMode="decimal"
            aria-label={shape.value === 'sheet' ? 'Sheet height ratio' : 'Drawer width in points'}
            placeholder={shape.value === 'sheet' ? 'height ratio' : 'width pt'}
            className={`${field} w-28 text-xs`}
          />
        )}
      </view>
      <textarea bind={params} rows={1} maxRows={6} spellCheck={false} autoCapitalize="none" aria-label={`Params of ${props.name}`} placeholder='{ "key": "value" }' className={code} />
      <Problem text={paramsProblem ?? sizeIssue} />
    </view>
  );
}

function ExportCard(props: { name: string; saved: string; actions: Actions }) {
  const args = useLocal(props.saved);
  const call = useAction(props.actions.call);
  const problem = jsonProblem(args.value);
  return (
    <view className="rounded-lg border border-line bg-surface p-3 gap-2.5">
      <view className="flex-row items-center gap-3">
        <text className="flex-1 min-w-0 truncate font-mono text-sm font-medium">{`${props.name}(…)`}</text>
        <button
          data-testid={`call-${props.name}`}
          disabled={call.pending || !!problem}
          onClick={() => call.run({ name: props.name, args: args.value })}
          className={primary}
        >
          Call
        </button>
      </view>
      <textarea bind={args} rows={1} maxRows={6} spellCheck={false} autoCapitalize="none" aria-label={`Arguments of ${props.name}`} placeholder="[]" className={code} />
      <Problem text={problem} />
    </view>
  );
}

const pills = {
  running: 'bg-accent-soft text-on-accent-soft',
  ok: 'bg-success-soft text-success',
  canceled: 'bg-warning-soft text-warning',
  error: 'bg-danger-soft text-danger',
};

function RunRow(props: { run: Data['runs'][number] }) {
  const { run } = props;
  return (
    <view className="px-4 py-3 gap-1.5 border-b border-line">
      <view className="flex-row items-center gap-2">
        <text className={`px-1.5 rounded text-xs font-medium ${pills[run.status]}`}>{run.status}</text>
        <text className="flex-1 min-w-0 truncate text-sm font-medium">{run.label}</text>
        <text className="text-xs text-faint tabular-nums">{run.time}</text>
      </view>
      {run.detail ? <text className="font-mono text-xs text-muted truncate">{run.detail}</text> : null}
      {run.text ? (
        <text className="select-text p-2 rounded-md bg-surface-sunken font-mono text-xs whitespace-pre-wrap">{run.text}</text>
      ) : null}
    </view>
  );
}

/** The header's actions stay clear of the host's capsule, which floats over a page without a bar. */
function useCapsuleClearance(): { paddingLeft: number } | { paddingRight: number } | undefined {
  const env = useEnv();
  const capsule = env.capsule;
  if (!capsule) return undefined;
  const width = env.viewport.width;
  return capsule.x > width / 2 ? { paddingRight: width - capsule.x + 8 } : { paddingLeft: capsule.x + capsule.width + 8 };
}

export function render({ data, actions }: View) {
  const run = useAction(actions.run);
  const close = useAction(actions.close);
  const clear = useAction(actions.clear);
  const reset = useAction(actions.reset);
  const busy = data.open !== null;
  const clearance = useCapsuleClearance();

  return (
    <page className="bg-canvas">
      <view className="flex-row flex-wrap items-center gap-3 px-4 py-3 bg-surface border-b border-line" style={clearance}>
        <view className="flex-1 min-w-0 gap-0.5">
          <text role="heading" aria-level={1} className="font-mono text-base font-semibold truncate">
            {`${data.plugin.id}@${data.plugin.version}`}
          </text>
          <text className="text-xs text-muted">
            {data.grants ? `Plugin playground · grants: ${data.grants.join(', ')}` : 'Plugin playground'}
          </text>
        </view>
        <button
          data-testid="reset-data"
          aria-label="Reset the plugin's stored data"
          disabled={reset.pending}
          onClick={() => reset.run()}
          className={quiet}
        >
          Reset data
        </button>
      </view>
      {data.open ? (
        <view role="status" className="flex-row items-center gap-3 px-4 py-2 bg-accent-soft">
          <text className="flex-1 min-w-0 truncate text-sm text-on-accent-soft">{`${data.open.page} is open (${data.open.placement})`}</text>
          <button onClick={() => close.run()} className={quiet}>Close</button>
        </view>
      ) : null}
      <view className="flex-1 min-h-0 md:flex-row">
        <scroll className="flex-1 min-h-0">
          {data.editors === null ? null : (
            <view className="p-4 gap-6">
              <Section title="Pages" count={data.pages.length} empty="This plugin has no pages.">
                {data.pages.map(name => (
                  <PageCard key={name} name={name} saved={data.editors!.pages[name]} busy={busy} actions={actions} />
                ))}
              </Section>
              <Section title="Exports" count={data.exports.length} empty="lxplugin.ts exports nothing.">
                {data.exports.map(name => (
                  <ExportCard key={name} name={name} saved={data.editors!.exports[name]} actions={actions} />
                ))}
              </Section>
              <Section title="Scenarios" count={data.scenarios.length} empty="Save runs in playground.json beside lxplugin.json.">
                <view className="rounded-lg border border-line bg-surface">
                  {data.scenarios.map(scenario => (
                    <view key={scenario.name} className="flex-row items-center gap-3 px-3 py-2 border-b border-line last:border-b-0">
                      <view className="flex-1 min-w-0 gap-0.5">
                        <text className="text-sm font-medium truncate">{scenario.name}</text>
                        <text className="font-mono text-xs text-muted truncate">{scenario.summary}</text>
                      </view>
                      <button data-testid={`run-${scenario.name}`} disabled={busy} onClick={() => run.run({ name: scenario.name })} className={quiet}>
                        Run
                      </button>
                    </view>
                  ))}
                </view>
              </Section>
            </view>
          )}
        </scroll>
        <view className="h-px bg-line md:h-auto md:w-px" />
        <view className="h-[40%] md:h-auto md:w-[400px] bg-surface">
          <view className="flex-row items-center gap-2 px-4 py-2.5 border-b border-line">
            <text role="heading" aria-level={2} className="flex-1 text-xs font-semibold uppercase tracking-wide text-muted">Run log</text>
            <button disabled={data.runs.length === 0} onClick={() => clear.run()} className={quiet}>Clear</button>
          </view>
          {data.runs.length === 0 ? (
            <text className="px-4 py-3 text-sm text-faint">Runs show here, newest first.</text>
          ) : (
            <scroll className="flex-1 min-h-0">
              {data.runs.map(entry => <RunRow key={entry.id} run={entry} />)}
            </scroll>
          )}
        </view>
      </view>
    </page>
  );
}
