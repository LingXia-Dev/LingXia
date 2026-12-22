import React, { useEffect, useRef, useState } from 'react';
import { useAction, useView } from '@lingxia/webview/react';
import type page from './index.ts';
import type { BootstrapProbe } from './index.ts';
import '../../tailwind.css';
import type { PageConfig } from '@lingxia/webview';

export const config = { title: { message: 'title.bridgeRepro' } } satisfies PageConfig;

interface AuditState {
  last: number;
  received: number;
  gaps: string[];
  firstAtMs: number | null;
}

const INITIAL_AUDIT: AuditState = { last: 0, received: 0, gaps: [], firstAtMs: null };
const BOOTSTRAP_TIMEOUT_MS = 5000;

function logicReadyTiming(logicLoadedAt: number, viewStartedAt: number): string {
  const offset = logicLoadedAt - viewStartedAt;
  return offset <= 0 ? 'preloaded' : `${offset} ms after view`;
}

function errorText(error: unknown): string {
  const message = (error as { message?: unknown } | null)?.message;
  return typeof message === 'string' && message ? message : String(error);
}

function isBridgeReady(): boolean {
  const bridge = (window as unknown as {
    LingXiaBridge?: { isReady?: () => boolean };
  }).LingXiaBridge;
  return bridge?.isReady?.() === true;
}

function forceReconnect(): boolean {
  const fn = (window as unknown as Record<string, unknown>).__lxForceDownstreamReconnect;
  if (typeof fn !== 'function') return false;
  (fn as () => void)();
  return true;
}

export default function BridgeReproPage() {
  const viewStartedAt = useRef(Date.now()).current;
  const { data, actions } = useView<typeof page>();

  const [bridgeReady, setBridgeReady] = useState(isBridgeReady);
  const [probe, setProbe] = useState<BootstrapProbe | null>(null);
  const [probeError, setProbeError] = useState<string | null>(null);
  const [deadlineReached, setDeadlineReached] = useState(false);
  const [streamError, setStreamError] = useState<string | null>(null);
  const [reconnects, setReconnects] = useState(0);
  const [echoLog, setEchoLog] = useState<string>('');
  const echoSeq = useRef(0);

  const [audit, setAudit] = useState<AuditState>(INITIAL_AUDIT);
  const ticks = useAction(actions.onTicks, {
    onData: (tick) =>
      setAudit((acc) => {
        const gaps = [...acc.gaps];
        // A restarted generator begins at 1 again; only flag intra-run gaps.
        if (acc.last > 0 && tick.seq > acc.last + 1) {
          gaps.push(`${acc.last + 1}..${tick.seq - 1}`);
        }
        return {
          last: tick.seq,
          received: acc.received + 1,
          gaps,
          firstAtMs: acc.firstAtMs ?? Date.now() - viewStartedAt,
        };
      }),
  });

  useEffect(() => {
    let active = true;
    const poll = window.setInterval(() => {
      if (active) setBridgeReady(isBridgeReady());
    }, 50);
    const deadline = window.setTimeout(() => {
      if (active) setDeadlineReached(true);
    }, BOOTSTRAP_TIMEOUT_MS);

    const runProbe = async () => {
      try {
        const result = await actions.onBootstrapProbe({ nonce: 1, viewSentAt: viewStartedAt });
        if (active) setProbe(result);
      } catch (error) {
        if (active) setProbeError(errorText(error));
      }
    };

    void runProbe();

    return () => {
      active = false;
      window.clearInterval(poll);
      window.clearTimeout(deadline);
    };
  }, [actions]);

  // Watch for stream death: the hook reports it in `error`.
  useEffect(() => {
    if (ticks.error) setStreamError(errorText(ticks.error));
  }, [ticks.error]);

  // Drop and reconnect the downstream exactly as WebKit does when it replaces
  // the streaming fetch. The reconnect resumes from the last seq, so a sound
  // transport loses nothing; on the pre-fix transport the stream dies instead.
  const reconnect = () => {
    if (!forceReconnect()) {
      setEchoLog('reconnect hook unavailable (non-Apple transport)');
      return;
    }
    setReconnects((n) => n + 1);
  };

  const echo = async () => {
    const n = ++echoSeq.current;
    const t0 = Date.now();
    try {
      const r = await actions.onEcho({ n });
      setEchoLog(`echo #${r.n} ok in ${Date.now() - t0}ms`);
    } catch (e) {
      setEchoLog(`echo #${n} FAILED: ${errorText(e)}`);
    }
  };

  const snapshotReady = data.bootstrapMarker === 'initial logic snapshot received';
  const bootstrapPassed = bridgeReady && snapshotReady && probe !== null;
  const bootstrapFailed = probeError !== null || (deadlineReached && !bootstrapPassed);
  const bootstrapVerdict = bootstrapPassed ? 'PASS' : bootstrapFailed ? 'FAIL' : 'WAITING';
  const bootstrapColor =
    bootstrapVerdict === 'PASS'
      ? 'bg-success-soft'
      : bootstrapVerdict === 'FAIL'
        ? 'bg-danger-soft'
        : 'bg-neutral-soft';

  const streamFailed = audit.gaps.length > 0 || streamError !== null;
  const streamVerdict = audit.received === 0 ? 'WAITING' : streamFailed ? 'FAIL' : 'PASS';
  const streamColor =
    streamVerdict === 'PASS'
      ? 'bg-success-soft'
      : streamVerdict === 'FAIL'
        ? 'bg-danger-soft'
        : 'bg-neutral-soft';

  return (
    <div
      data-testid="bridge-repro-page"
      data-automation-contract="bridge-v1"
      className="min-h-screen p-4 space-y-3 text-sm"
    >
      <div
        className={`rounded-lg px-4 py-3 text-text font-bold text-lg ${bootstrapColor}`}
        id="bootstrap-verdict"
        data-testid="bootstrap-verdict"
      >
        Bootstrap: {bootstrapVerdict}
      </div>

      <div className="bg-surface rounded-lg p-4 space-y-1">
        <div id="bootstrap-ready">bridge ready: {bridgeReady ? 'yes' : 'no'}</div>
        <div id="bootstrap-snapshot">initial snapshot: {snapshotReady ? 'yes' : 'no'}</div>
        <div id="bootstrap-probe">
          logic call:{' '}
          {probe
            ? `yes (${probe.logicReceivedAt - probe.viewSentAt} ms)`
            : probeError
              ? `FAILED: ${probeError}`
              : 'waiting'}
        </div>
        <div id="bootstrap-logic-loaded">
          logic ready:{' '}
          {snapshotReady ? logicReadyTiming(data.logicLoadedAt, viewStartedAt) : '-'}
        </div>
        <div className="text-muted text-xs">Restart the lxapp to repeat.</div>
      </div>

      <div
        className={`rounded-lg px-4 py-3 text-text font-bold text-lg ${streamColor}`}
        id="stream-verdict" data-testid="stream-verdict"
      >
        Stream: {streamVerdict}
      </div>

      <div className="bg-surface rounded-lg p-4 space-y-1">
        <div id="stat-received" data-testid="stat-received">received: {audit.received}</div>
        <div id="stat-last">last seq: {audit.last}</div>
        <div id="stat-first">first tick after: {audit.firstAtMs ?? '-'} ms</div>
        <div id="stat-gaps" data-testid="stat-gaps" className={audit.gaps.length ? 'text-danger font-semibold' : ''}>
          gaps: {audit.gaps.length ? audit.gaps.join(', ') : 'none'}
        </div>
        <div id="stat-error" data-testid="stat-error" className={streamError ? 'text-danger font-semibold' : ''}>
          stream error: {streamError ?? 'none'}
        </div>
        <div id="stat-reconnects">reconnects: {reconnects}</div>
        <div id="stat-echo" data-testid="stat-echo">{echoLog || 'echo: -'}</div>
      </div>

      <div className="flex gap-2">
        <button
          id="btn-reconnect"
          onClick={reconnect}
          className="flex-1 bg-danger-solid text-on-danger-solid rounded-lg py-3 font-semibold active:opacity-70"
        >
          Reconnect
        </button>
        <button
          id="btn-echo" data-testid="btn-echo"
          onClick={echo}
          className="flex-1 bg-accent-solid text-on-accent-solid rounded-lg py-3 font-semibold active:opacity-70"
        >
          Echo
        </button>
      </div>

      <div className="flex gap-2">
        <button
          id="btn-restart" data-testid="btn-restart"
          onClick={() => {
            setStreamError(null);
            setAudit(INITIAL_AUDIT);
            ticks.run();
          }}
          className="flex-1 bg-neutral-soft text-text rounded-lg py-3 font-semibold active:opacity-70"
        >
          {audit.received === 0 ? 'Start stream' : 'Restart stream'}
        </button>
        <button
          id="btn-stop" data-testid="btn-stop"
          onClick={() => ticks.cancel()}
          className="bg-neutral-soft px-5 text-text rounded-lg py-3 font-semibold active:opacity-70"
        >
          Stop
        </button>
      </div>

      <p className="text-muted text-xs leading-relaxed">
        Start the stream, then reconnect. Any gap or bridge error fails the check. Echo may time out
        while the long stream occupies AppService; try it while idle.
      </p>
    </div>
  );
}
