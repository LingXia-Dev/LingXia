import { useState, type ReactNode } from 'react';
import { isLxError, useAction, useView } from '@lingxia/webview/react';
import type page from './index.ts';
import '../../tailwind.css';
import type { PageConfig } from '@lingxia/logic';

export const config = { title: { message: 'title.actions' } } satisfies PageConfig;

const STEPS = 10;

function Section({ title, detail, children }: { title: string; detail: string; children: ReactNode }) {
  return (
    <section className="space-y-2">
      <div className="px-1">
        <h2 className="text-xs font-semibold uppercase tracking-wider text-muted">{title}</h2>
        <p className="mt-0.5 text-xs text-faint">{detail}</p>
      </div>
      <div className="space-y-3 rounded-xl border border-line bg-surface p-4 shadow-sm">{children}</div>
    </section>
  );
}

function Button({ testId, onClick, disabled, primary, children }: {
  testId: string;
  onClick: () => void;
  disabled?: boolean;
  primary?: boolean;
  children: ReactNode;
}) {
  return (
    <button
      type="button"
      data-testid={testId}
      onClick={onClick}
      disabled={disabled}
      className={`h-10 rounded-xl px-4 text-sm font-medium transition disabled:opacity-40 ${
        primary ? 'bg-accent-solid text-on-accent-solid' : 'border border-line bg-surface-sunken text-text'
      }`}
    >
      {children}
    </button>
  );
}

function Output({ testId, status, children }: { testId: string; status?: string; children: ReactNode }) {
  return (
    <div data-testid={testId} data-status={status} className="min-h-5 font-mono text-sm text-text">
      {children}
    </div>
  );
}

export default function ActionsPage() {
  const { data, actions } = useView<typeof page>();

  // 1. Call and return: `run` never rejects; it resolves `{ ok, value }` or `{ ok: false, error }`.
  const quote = useAction(actions.quote);
  const [quoted, setQuoted] = useState('');
  const ask = async (drink: 'tea' | 'coffee', qty: number) => {
    const outcome = await quote.run({ drink, qty });
    setQuoted(outcome.ok ? `${outcome.value.qty} × ${outcome.value.drink} = ${outcome.value.total.toFixed(2)}` : outcome.error.code);
  };

  // 2. State: the draft is View state; the saved name is Logic's.
  const [draft, setDraft] = useState(data.name);

  // 3. Pending.
  const greet = useAction(actions.greet);

  // 4. Errors.
  const find = useAction(actions.findOrder);

  // 5. Stream: without `onData`, `value` is the latest item.
  const progress = useAction(actions.progress);
  const step = progress.value?.step ?? 0;

  return (
    <main className="min-h-screen bg-canvas px-4 py-5 pb-12 text-text" data-testid="actions-page">
      <div className="mx-auto max-w-lg space-y-5">
        <header className="px-1">
          <h1 className="text-xl font-semibold">Page actions</h1>
          <p className="mt-1 text-sm text-muted">
            The View calls its page’s Logic functions through useView().actions. It never writes data itself.
          </p>
        </header>

        <Section title="Call and return" detail="quote({ drink, qty }) returns a total; the View awaits it.">
          <div className="flex gap-2">
            <Button testId="actions-quote-tea" onClick={() => void ask('tea', 2)}>2 × tea</Button>
            <Button testId="actions-quote-coffee" onClick={() => void ask('coffee', 3)}>3 × coffee</Button>
          </div>
          <Output testId="actions-quote-result">{quoted || '—'}</Output>
        </Section>

        <Section title="Action updates state" detail="increment and rename call page.update; the View re-renders from data.">
          <div className="flex items-center gap-3">
            <span className="text-3xl font-semibold tabular-nums" data-testid="actions-count">{data.count}</span>
            <div className="flex gap-2">
              <Button testId="actions-increment" onClick={() => void actions.increment(1)}>+1</Button>
              <Button testId="actions-add-five" onClick={() => void actions.increment(5)}>+5</Button>
            </div>
          </div>
          <div className="flex gap-2">
            <input
              data-testid="actions-name-input"
              data-controlled-value={draft}
              value={draft}
              onChange={(event) => setDraft(event.target.value)}
              className="h-10 min-w-0 flex-1 rounded-xl border border-line bg-surface px-3 text-sm outline-hidden focus:border-accent"
            />
            <Button testId="actions-rename" onClick={() => void actions.rename({ name: draft })}>Rename</Button>
          </div>
          <p className="text-sm text-muted">
            data.name: <span className="font-medium text-text" data-testid="actions-name">{data.name}</span>
          </p>
        </Section>

        <Section title="Pending and async" detail="greet waits about a second in Logic; the button shows pending meanwhile.">
          <Button
            testId="actions-greet"
            primary
            disabled={greet.pending}
            onClick={() => void greet.run({ name: data.name })}
          >
            {greet.pending ? 'Waiting for Logic…' : `Greet ${data.name}`}
          </Button>
          <Output testId="actions-greet-result" status={greet.status}>
            {greet.status === 'done' ? `${greet.value.greeting} (${greet.value.tookMs} ms)` : greet.status}
          </Output>
        </Section>

        <Section title="Errors" detail="findOrder throws the page's own E_ORDER_NOT_FOUND with { id } for 404, a plain Error otherwise.">
          <div className="flex flex-wrap gap-2">
            <Button testId="actions-find-ok" onClick={() => void find.run({ id: 1 })}>Order 1</Button>
            <Button testId="actions-find-missing" onClick={() => void find.run({ id: 404 })}>Order 404</Button>
            <Button testId="actions-find-crash" onClick={() => void find.run({ id: -1 })}>Broken order</Button>
          </div>
          <Output testId="actions-find-result" status={find.status}>
            {find.status === 'done' && `#${find.value.id}: ${find.value.qty} × ${find.value.item}`}
            {find.status === 'failed' && (
              <span className="text-danger">
                <span data-testid="actions-error-code">{find.error.code}</span>
                {' — '}
                <span data-testid="actions-error-message">{find.error.message}</span>
                {/* Narrowing on the declared code types `data` as { id: number }. */}
                {isLxError(find.error, 'E_ORDER_NOT_FOUND') && (
                  <>
                    {' · '}
                    <span data-testid="actions-error-order">order #{find.error.data.id}</span>
                  </>
                )}
              </span>
            )}
            {find.status === 'pending' && 'pending'}
          </Output>
        </Section>

        <Section title="Stream from an action" detail="progress is an async * action: each yield is an item; cancel runs its finally.">
          <div className="h-2 overflow-hidden rounded-full bg-surface-sunken">
            <div className="h-full bg-accent transition-all" style={{ width: `${(step / STEPS) * 100}%` }} />
          </div>
          <div className="flex gap-2">
            <Button testId="actions-stream-start" primary disabled={progress.pending} onClick={() => void progress.run({ steps: STEPS })}>
              Start
            </Button>
            <Button testId="actions-stream-cancel" disabled={!progress.pending} onClick={progress.cancel}>
              Cancel
            </Button>
          </div>
          <Output testId="actions-stream-status" status={progress.status}>
            {progress.status} · <span data-testid="actions-stream-step">{step}</span> / {STEPS}
          </Output>
          <p className="text-sm text-muted">
            Logic’s finally: <span className="font-medium text-text" data-testid="actions-stream-end">{data.streamEnd}</span>
          </p>
        </Section>
      </div>
    </main>
  );
}
