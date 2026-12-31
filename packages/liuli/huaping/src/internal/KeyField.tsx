import { type Editor, type EditorCommandEvent, type EditorKeyEvent, type EditorKeys, type PastedFile, useLocal } from '@lingxia/view';
import { huapingText } from '../i18n/text';
import { wordsOfPaste } from './paste';
import { stageRecipe as r } from './stage.recipe';

/** What the keys ask of the board. */
export interface BoardKeys {
  readonly undo: () => void;
  readonly redo: () => void;
  readonly remove: () => void;
  readonly copy: () => void;
  readonly cut: () => void;
  readonly selectAll: () => void;
  readonly escape: () => void;
  readonly enter: () => void;
  readonly shiftEnter: () => void;
  /** Tab, or Shift+Tab; absent when Tab is to go on to the next control. */
  readonly tab?: (isBack: boolean) => void;
  /** One step, or a longer one with Shift; `time` is when the key was pressed, in epoch ms. */
  readonly nudge: (dx: number, dy: number, isFar: boolean, time: number) => void;
  /** A letter, a digit or a space, lower case; `isUpper` when it was typed as a capital. */
  readonly letter: (letter: string, isUpper: boolean) => void;
  /** `isAll`: whether every file could be read. */
  readonly paste: (text: string, files: readonly PastedFile[], isAll: boolean) => void;
  readonly testId?: string;
}

export interface KeyFieldProps extends BoardKeys {
  readonly field: Editor;
  readonly canUndo: boolean;
  readonly canRedo: boolean;
  readonly canCopy: boolean;
  readonly autoFocus?: boolean;
}

/** More at once is dictation or a phrase of an input method, not a hand on the tool letters. */
const MOST_LETTERS = 4;

/** Where the keyboard goes while the board has it: an empty field nobody sees, which hears what is asked of an editor. */
export function KeyField({ field, canUndo, canRedo, canCopy, autoFocus, testId, ...run }: KeyFieldProps) {
  const text = useLocal('');
  const take = (act: (time: number) => void) => (event: EditorKeyEvent | EditorCommandEvent) => {
    event.preventDefault();
    act(event.timeStamp);
  };
  const nudge = (dx: number, dy: number, isFar = false) => take(time => run.nudge(dx, dy, isFar, time));
  const keys: EditorKeys = {
    Escape: take(run.escape), Enter: take(run.enter), 'Shift+Enter': take(run.shiftEnter), Backspace: take(run.remove), Delete: take(run.remove),
    ...(run.tab ? { Tab: take(() => run.tab?.(false)), 'Shift+Tab': take(() => run.tab?.(true)) } : {}),
    ArrowLeft: nudge(-1, 0), ArrowRight: nudge(1, 0), ArrowUp: nudge(0, -1), ArrowDown: nudge(0, 1),
    'Shift+ArrowUp': nudge(0, -1, true), 'Shift+ArrowDown': nudge(0, 1, true),
  };
  return (
    <input
      ref={field}
      autoFocus={autoFocus}
      type="text"
      aria-label={huapingText('@huaping.keyboard')}
      data-testid={testId}
      bind={text}
      // A letter an input method would compose with is a shortcut here, so it ends there.
      onChange={value => {
        text.set('');
        if (value.length <= MOST_LETTERS) for (const letter of value) run.letter(letter.toLowerCase(), letter !== letter.toLowerCase());
      }}
      autoComplete="off"
      autoCapitalize="none"
      spellCheck={false}
      className={r.keys}
      keys={keys}
      canUndo={canUndo}
      canRedo={canRedo}
      onUndo={take(run.undo)}
      onRedo={take(run.redo)}
      canCopy={canCopy}
      onCopy={take(run.copy)}
      onCut={take(run.cut)}
      onSelectAll={take(run.selectAll)}
      onPaste={event => {
        event.preventDefault();
        run.paste(wordsOfPaste(event), event.files, !event.omitted.includes('files'));
      }}
    />
  );
}
