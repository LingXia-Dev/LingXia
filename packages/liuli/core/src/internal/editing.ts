import type { TextEditingProps } from '../TextInput/TextInput';

/** The editing props a text field was given, for its editor to take as they are. */
export const editingOf = ({ onPaste, onCopy, onCut, onUndo, onRedo, onSelectAll, canUndo, canRedo, canCopy }: TextEditingProps): TextEditingProps =>
  ({ onPaste, onCopy, onCut, onUndo, onRedo, onSelectAll, canUndo, canRedo, canCopy });
