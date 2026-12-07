import { useLocal } from '@lingxia/view';
import { Said } from '../example';
import { Button } from '../Button/Button';
import { Banner } from './Banner';

/** A problem with one way out, that the person can also put aside. */
export function Payment() {
  const shown = useLocal(true);
  const updated = useLocal(false);
  if (!shown.value) return <text className="text-footnote text-muted">Dismissed. It comes back on the next visit.</text>;
  return (
    <Banner
      tone="warning"
      title="Your card expires this month"
      description="Update it before 30 June to keep syncing across devices."
      action={{ label: updated.value ? 'Card updated' : 'Update card', onClick: () => updated.set(true) }}
      onDismiss={() => shown.set(false)}
      data-testid="payment"
    />
  );
}

export function Tones() {
  return (
    <view className="gap-3">
      <Banner tone="neutral" title="Read only" description="An admin locked this notebook." />
      <Banner tone="info" title="Sharing is changing" description="From July, shared notebooks need a Team plan." />
      <Banner tone="success" title="All notes synced" />
      <Banner tone="warning" title="Storage almost full" description="You have used 9.6 of 10 GB." />
      <Banner tone="danger" title="Sync stopped" description="We could not reach the server. Your changes are kept on this device." />
    </view>
  );
}

/** At the top of a list it is about, before the content. */
export function OverList() {
  const retried = useLocal(false);
  return (
    <view className="gap-3">
      <Banner
        tone="danger"
        title={retried.value ? 'Still offline' : 'Sync stopped'}
        description="Changes are kept on this device until the connection returns."
        action={{ label: 'Retry now', onClick: () => retried.set(true) }}
        data-testid="sync"
      />
      <view className="overflow-hidden rounded-container border border-line bg-surface divide-y divide-line">
        {['Q3 plan', 'Reading list', 'Interview notes'].map(note => (
          <view key={note} className="px-4 py-3"><text className="text-body text-text">{note}</text></view>
        ))}
      </view>
    </view>
  );
}

/** A failure kept as data, worded by its code: nothing shows until the load fails, and Retry clears it. */
export function Failure() {
  const error = useLocal<{ code: string } | null>(null);
  return (
    <view className="gap-3">
      <Banner error={error.value} fallback="Couldn't load your notes" action={{ label: 'Retry', onClick: () => error.set(null) }} data-testid="load-error" />
      <view className="flex-row gap-2">
        <Button label="Fail offline" size="sm" onClick={() => error.set({ code: 'E_NETWORK' })} data-testid="fail-offline" />
        <Button label="Fail otherwise" size="sm" onClick={() => error.set({ code: 'E_INTERNAL' })} data-testid="fail-other" />
      </view>
    </view>
  );
}

export function StateTitleOnly() {
  return <Banner tone="success" title="Saved" />;
}

export function StateWithMessage() {
  return <Banner tone="neutral" title="Locked" description="An admin locked it." />;
}

export function StateWithAction() {
  return <Said>{say => <Banner tone="danger" title="Not sent" action={{ label: 'Retry', onClick: () => say('Retried') }} />}</Said>;
}

export function StateDismissible() {
  return <Said>{say => <Banner title="New" onDismiss={() => say('Dismissed')} />}</Said>;
}

/** The home tile. */
export function Specimen() {
  return <Banner tone="success" title="Synced" className="w-full" />;
}

/** Folded to its title until someone wants the rest: for a notice that stays for days. */
export function Collapsible() {
  return (
    <Said>
      {say => (
        <Banner
          tone="warning"
          title="Scheduled maintenance on Sunday"
          description="Sync pauses from 02:00 to 04:00 UTC. Notes you write then are kept on this device and sent when it ends."
          action={{ label: 'See the schedule', onClick: () => say('Opened the schedule') }}
          isCollapsible
          isDefaultOpen={false}
          data-testid="maintenance"
        />
      )}
    </Said>
  );
}
