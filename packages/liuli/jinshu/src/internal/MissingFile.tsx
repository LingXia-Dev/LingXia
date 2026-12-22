import type { Child } from '@lingxia/view';
import { EmptyState } from '@liulidesign/core/EmptyState';
import type { JinshuMissingReason } from '../source/types';
import { jinshuText } from '../i18n/text';

/** Why a document channel closed for a file that is gone or unreachable, as `createJinshuSources` closes it. */
export function missingFileOf(error: unknown): JinshuMissingReason | undefined {
  const reason = (error as { readonly data?: { readonly missingReason?: unknown } } | undefined)?.data?.missingReason;
  return reason === 'not-found' || reason === 'access-revoked' ? reason : undefined;
}

/** In place of a document whose file is gone or unreachable: what happened, and the app's way back. */
export function MissingFile(props: { readonly reason: JinshuMissingReason; readonly actions?: Child; readonly className?: string }) {
  const revoked = props.reason === 'access-revoked';
  return (
    <EmptyState
      title={jinshuText(revoked ? '@jinshu.editor.file.revoked' : '@jinshu.editor.file.missing')}
      description={jinshuText(revoked ? '@jinshu.editor.file.revoked.detail' : '@jinshu.editor.file.missing.detail')}
      actions={props.actions}
      className={props.className}
    />
  );
}
