import { useRef, type TextChangeEvent } from '@lingxia/view';
import type { TextEditingProps } from '../TextInput/TextInput';

/** The editing props a text field was given, for its editor to take as they are. */
export const editingOf = ({ onPaste, onCopy, onCut, onUndo, onRedo, onSelectAll, canUndo, canRedo, canCopy }: TextEditingProps) =>
  ({ onPaste, onCopy, onCut, onUndo, onRedo, onSelectAll, canUndo, canRedo, canCopy });

/** Says whether a finished word only repeats the text its last composing change reported. */
export function useRepeatedText(rendered: string) {
  const pending = useRef<{ value: string; rendered: string } | null>(null);
  // Once the page shows the word, a later change of the value makes it new again.
  if (pending.current?.value === rendered) pending.current.rendered = rendered;
  return (value: string, event: TextChangeEvent) => {
    const last = pending.current;
    pending.current = event.composing ? { value, rendered } : null;
    return !event.composing && last?.value === value && rendered === last.rendered;
  };
}
