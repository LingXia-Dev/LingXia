import { useLocal } from '@lingxia/view';
import { liuliText } from '../i18n/text';
import { runAction, type ActionResult } from './action';
import { reportFailure } from './report';

/**
 * An on/off control's change action, applied at once: the new value shows while the action runs, the
 * control reports busy and holds off further changes, and a failure puts the old value back and says
 * so under the control until the next change.
 */
export function useChangeAction(
  owner: string,
  label: string,
  apply: (value: boolean) => void,
  action: ((value: boolean) => ActionResult) | undefined,
  failedMessage: string | undefined,
  /** Told the failure's words when one happens, and `null` at the next change: an Item row draws them. */
  report?: (message: string | null) => void,
) {
  const pending = useLocal(false);
  const failed = useLocal(false);
  const message = failedMessage ?? liuliText('@liuli.actionFailed');
  const change = async (next: boolean) => {
    if (pending.value) return;
    apply(next);
    if (!action) return;
    if (failed.value) report?.(null);
    failed.set(false);
    const result = runAction(action, next);
    if (!result) return;
    pending.set(true);
    try {
      await result;
    } catch (error) {
      reportFailure(owner, label, error);
      apply(!next);
      failed.set(true);
      report?.(message);
    } finally {
      pending.set(false);
    }
  };
  return {
    isPending: pending.value,
    failure: failed.value ? message : undefined,
    change,
  };
}
