import { useConfirmLeave, useEvery, useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Dialog } from '@liulidesign/core/Dialog';
import { huapingText } from '../i18n/text';

export interface LeaveDialogProps {
  readonly enabled: boolean;
  /** Something is drawn or being typed that leaving would lose. */
  readonly isAtRisk: boolean;
  /** Something is on its way that is not known to have arrived. */
  readonly isUnanswered: boolean;
  /** The device keeps what is not saved. */
  readonly isKept: boolean;
  /** Takes in what is being typed; false when it cannot be kept. */
  readonly endTyping: () => boolean;
  /** Saves and tells whether that worked; without it the drawing cannot be saved now. */
  readonly save?: () => Promise<boolean>;
  /** Told whether the question is open. */
  readonly asked: { leave: boolean };
  readonly testId?: string;
}

/** An answer that comes sooner makes the question needless. */
const ANSWER_MS = 400;

/** Asks what becomes of unsaved changes. A save that fails keeps the person here, where the notice says why. */
export function LeaveDialog({ enabled, isAtRisk, isUnanswered, isKept, endTyping, save, asked, testId }: LeaveDialogProps) {
  const isLate = useLocal(false);
  // One that asks goes on until it is answered, also when nothing is at risk any more.
  const guard = useConfirmLeave({ enabled: enabled && (isAtRisk || isUnanswered || asked.leave) });
  const isLeaving = guard.leaving !== null;
  const isWaiting = isLeaving && !isAtRisk && isUnanswered;
  asked.leave = isLeaving;
  useEvery(ANSWER_MS, () => isLate.set(true), { enabled: isWaiting && !isLate.value });
  // All of it arrived: the person asked to go.
  if (isLeaving && !isAtRisk && !isUnanswered) void Promise.resolve().then(guard.leave);
  const stay = () => {
    guard.stay();
    isLate.set(false);
  };
  const saveAndLeave = async () => {
    if (endTyping() && (await save!())) guard.leave();
    else stay();
  };
  return (
    <Dialog
      open={isLeaving && (isAtRisk || isLate.value)}
      onOpenChange={isOpen => {
        if (!isOpen) stay();
      }}
      size="sm"
      data-testid={testId}
      label={huapingText('@huaping.leaveTitle')}
      description={huapingText('@huaping.leaveText', { kept: isKept ? 'yes' : 'no' })}
      actions={
        <>
          {!save && <Button key="stay" variant="secondary" label={huapingText('@huaping.stay')} onClick={stay} data-testid={testId && `${testId}-stay`} />}
          <Button key="leave" variant={save || isKept ? 'secondary' : 'destructive'} label={huapingText('@huaping.leave', { kept: isKept ? 'yes' : 'no' })} onClick={guard.leave} data-testid={testId && `${testId}-go`} />
          {save && <Button key="save" variant="primary" label={huapingText('@huaping.saveAndLeave')} clickAction={saveAndLeave} data-testid={testId && `${testId}-save`} />}
        </>
      }
    />
  );
}
