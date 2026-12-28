/** Asks before leaving with unsaved changes, and says what leaving does to them. */
import { Button } from '@liulidesign/core/Button';
import { Dialog } from '@liulidesign/core/Dialog';
import { jinshuText } from '../i18n/text';

export interface LeaveDialogProps {
  readonly open: boolean;
  /** The changes stay on this device, so leaving loses nothing. */
  readonly kept: boolean;
  /** Text no document took, which is not kept on this device either. */
  readonly hasTextOutside: boolean;
  /** "Save and leave" waits for its save. */
  readonly saving: boolean;
  readonly onStay: () => void;
  readonly onSave?: () => void;
  readonly onLeave: () => void;
}

export function LeaveDialog({ open, kept, hasTextOutside, saving, onStay, onSave, onLeave }: LeaveDialogProps) {
  return (
    <Dialog
      open={open}
      onOpenChange={next => {
        if (!next) onStay();
      }}
      label={jinshuText('@jinshu.editor.leave.title')}
      description={[
        jinshuText(kept ? '@jinshu.editor.leave.kept' : '@jinshu.editor.leave.lost'),
        ...(hasTextOutside ? [jinshuText('@jinshu.editor.leave.outside')] : []),
      ].join(' ')}
      actions={
        <>
          <Button label={jinshuText('@jinshu.editor.leave.stay')} variant="secondary" onClick={onStay} />
          {onSave && (
            <Button label={jinshuText(saving ? '@jinshu.editor.save.saving' : '@jinshu.editor.leave.save')} variant="primary" disabled={saving} onClick={onSave} />
          )}
          <Button label={jinshuText(kept ? '@jinshu.editor.leave.leave' : '@jinshu.editor.leave.discard')} variant={kept ? 'secondary' : 'destructive'} onClick={onLeave} />
        </>
      }
    />
  );
}
