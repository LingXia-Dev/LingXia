import { type Editor, type EditorCommandEvent, type EditorKeys, type PasteEvent, useLocal } from '@lingxia/view';
import { jinshuEditorRecipe as e } from './JinshuEditor.recipe';

export interface HistoryCommands {
  readonly canUndo: boolean;
  readonly canRedo: boolean;
  readonly onUndo: (event: EditorCommandEvent) => void;
  readonly onRedo: (event: EditorCommandEvent) => void;
}

export type FieldCommands = (
  value: () => string,
  /** Starts a separate edit and returns a way to cancel it on clipboard refusal. */
  beforeCut: (selection: EditorCommandEvent['selection']) => false | (() => void),
  rich?: boolean,
) => HistoryCommands & {
  readonly onCopy: (event: EditorCommandEvent) => void;
  readonly onCut: (event: EditorCommandEvent) => void;
};

interface BlockKeysProps {
  readonly field: Editor;
  readonly label: string;
  readonly keys: EditorKeys;
  readonly history: HistoryCommands;
  readonly canCopy: boolean;
  readonly onCopy: () => void;
  readonly onCut: () => void;
  readonly onRemove: () => void;
  readonly onReach: (to: -1 | 1 | 'all') => void;
  readonly onSpace?: () => void;
  readonly onPaste: (event: PasteEvent) => void;
  readonly onBlur?: () => void;
}

/** Keeps keyboard focus on a block selection or the gap left by deletion. */
export function BlockKeys({ field, label, keys, history, canCopy, onCopy, onCut, onRemove, onReach, onSpace, onPaste, onBlur }: BlockKeysProps) {
  const empty = useLocal('');
  const remove = (event: EditorCommandEvent) => {
    event.preventDefault();
    onRemove();
  };
  return (
    <textarea
      ref={field}
      aria-label={label}
      bind={empty}
      autoFocus
      rows={1}
      maxRows={1}
      autoComplete="off"
      autoCapitalize="none"
      spellCheck={false}
      onBlur={onBlur}
      onChange={(text, event) => {
        empty.set('');
        if (!event.composing && text === ' ') onSpace?.();
      }}
      {...history}
      canCopy={canCopy}
      onCopy={event => { event.preventDefault(); if (canCopy) onCopy(); }}
      onCut={event => { event.preventDefault(); if (canCopy) onCut(); }}
      onPaste={event => { event.preventDefault(); onPaste(event); }}
      onSelectAll={event => { event.preventDefault(); onReach('all'); }}
      keys={{
        ...keys,
        Backspace: remove,
        Delete: remove,
        'Shift+ArrowUp': event => { event.preventDefault(); onReach(-1); },
        'Shift+ArrowDown': event => { event.preventDefault(); onReach(1); },
      }}
      className={e.objectBlock.keys}
    />
  );
}
