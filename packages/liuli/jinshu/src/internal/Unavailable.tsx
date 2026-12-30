import type { Child } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { EmptyState } from '@liulidesign/core/EmptyState';
import type { JinshuMissingReason } from '../source/types';
import { jinshuText } from '../i18n/text';

/** Why there is no document to show; `failed` and `offline` may pass. */
type Cause = JinshuMissingReason | 'unknown-document' | 'unreadable' | 'failed' | 'offline';

/** Reads why a document channel closed, as `createJinshuSources` closes it. */
function causeOf(error: unknown): Cause {
  const { code, data } = (error ?? {}) as { readonly code?: unknown; readonly data?: { readonly missing?: unknown } };
  const reason = data?.missing;
  if (reason === 'not-found' || reason === 'access-revoked') return reason;
  return code === 'E_NOT_FOUND' ? 'unknown-document' : code === 'E_INVALID_DATA' ? 'unreadable' : 'failed';
}

const wordsOf = (cause: Cause): readonly [title: string, detail: string] => {
  switch (cause) {
    case 'access-revoked': return [jinshuText('@jinshu.editor.file.revoked'), jinshuText('@jinshu.editor.file.revoked.detail')];
    case 'not-found': return [jinshuText('@jinshu.editor.file.missing'), jinshuText('@jinshu.editor.file.missing.detail')];
    case 'unknown-document': return [jinshuText('@jinshu.load.unknown'), jinshuText('@jinshu.load.unknown.detail')];
    case 'unreadable': return [jinshuText('@jinshu.load.unreadable'), jinshuText('@jinshu.load.unreadable.detail')];
    case 'offline': return [jinshuText('@jinshu.load.offline'), jinshuText('@jinshu.load.offline.detail')];
    case 'failed': return [jinshuText('@jinshu.load.failed'), jinshuText('@jinshu.load.failed.detail')];
  }
};

/** In place of a document that is not here: why, a way to try again where that may help, and the app's own ways on. */
export function Unavailable({ error, isOffline, onRetry, actions, className }: {
  /** What the channel closed with; none while it waits for the network. */
  readonly error: unknown;
  readonly isOffline: boolean;
  readonly onRetry: () => void;
  readonly actions?: Child;
  readonly className?: string;
}) {
  const cause = isOffline ? 'offline' : causeOf(error);
  const [title, description] = wordsOf(cause);
  const mayPass = cause === 'failed' || cause === 'offline';
  return (
    <view role="status" className={className}>
      <EmptyState
        title={title}
        description={description}
        actions={mayPass ? <>
          <Button label={jinshuText('@jinshu.view.retry')} size="sm" variant="tonal" onClick={onRetry} />
          {actions}
        </> : actions}
      />
    </view>
  );
}
