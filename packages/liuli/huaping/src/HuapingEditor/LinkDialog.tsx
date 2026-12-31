import { useLocal, useRef } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Dialog } from '@liulidesign/core/Dialog';
import { TextInput } from '@liulidesign/core/TextInput';
import { linkAddress } from '../edit/link';
import { huapingText } from '../i18n/text';
import { type HearField, useTyped } from '../internal/typed';

export interface LinkDialogProps {
  /** The address there is; empty when there is none. */
  readonly was: string;
  /** Puts the address on what is picked, null for none; false when that did not work. */
  readonly onSave: (link: string | null) => boolean;
  readonly onDone: () => void;
  readonly hear: HearField;
  readonly testId?: string;
}

/** Asks where what is picked leads. */
export function LinkDialog({ was, onSave, onDone, hear, testId }: LinkDialogProps) {
  const address = useLocal(was);
  /** What the drawing has, which a save may have taken from here. */
  const written = useRef(was || null);
  const isRefused = useLocal(false);
  /** Undefined for letters that are no address. One that is there already stays as it is. */
  const linkOf = (letters: string) => (letters.trim() ? (letters.trim() === was ? was : linkAddress(letters) ?? undefined) : null);
  const save = (link: string | null | undefined): boolean => {
    if (link === undefined) return false;
    if (link !== written.current && !onSave(link)) return false;
    written.current = link;
    return true;
  };
  const close = (link: string | null | undefined): boolean => {
    if (link === undefined) isRefused.set(true);
    if (!save(link)) return false;
    hear('link', null);
    onDone();
    return true;
  };
  const done = () => close(linkOf(address.value));
  const typed = useTyped(hear, 'link', { isChanged: letters => linkOf(letters) !== written.current, take: letters => save(linkOf(letters)), end: letters => close(linkOf(letters)) }, () => isRefused.set(false));
  return (
    <Dialog
      open
      onOpenChange={() => close(was || null)}
      size="sm"
      label={huapingText('@huaping.linkTitle')}
      data-testid={testId}
      actions={
        <>
          {was !== '' && <Button key="remove" variant="secondary" label={huapingText('@huaping.removeLink')} onClick={() => close(null)} data-testid={testId && `${testId}-remove`} />}
          <Button key="done" variant="primary" label={huapingText('@huaping.done')} onClick={done} data-testid={testId && `${testId}-done`} />
        </>
      }
    >
      <TextInput label={huapingText('@huaping.linkAddress')} bind={address} {...typed} status={isRefused.value ? { type: 'error', message: huapingText('@huaping.linkRefused') } : undefined} placeholder={huapingText('@huaping.linkExample')} autoCapitalize="none" spellCheck={false} autoFocus enterKeyHint="done" onSubmit={done} data-testid={testId && `${testId}-field`} />
    </Dialog>
  );
}
