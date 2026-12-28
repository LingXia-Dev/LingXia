import { type Editor, type EditorKeys, type PasteEvent, type SelectionChangeEvent, useLocal, useRef } from '@lingxia/view';
import { epochNow } from '../internal/clock';
import { jinshuEditorRecipe as e } from './JinshuEditor.recipe';

/** Taken in turn as the text's first character, so a text says whether it is the latest. */
const MARKS = 'ABCDEFGHIJKLMNOPQRSTUVWXY';
/** Texts an Undo may bring back; fewer than there are marks, so that no two of them share one. */
const MOST_SEEN = 12;
/** Longer than a report of the selection takes to arrive. */
const SETTLE_MS = 250;
/** The mark and a line break stand before the clipboard's text, a line break after it: lines for Shift with an arrow to reach into. */
const HEAD = 2;

export interface BlockKeysProps {
  readonly field: Editor;
  readonly label: string;
  /** What the system's Copy and Cut take: the blocks as text, or nothing. */
  readonly clip: () => string;
  /** Told how to put the blocks' text in again after the selection changed. */
  readonly offer?: { current: (() => void) | null };
  readonly keys: EditorKeys;
  readonly onUndo: () => void;
  readonly onRedo: () => void;
  /** Deleted or cut. */
  readonly onRemove: () => void;
  /** Shift with an arrow: one block more or fewer that way; `all` for select all. */
  readonly onReach?: (to: -1 | 1 | 'all') => void;
  readonly onSpace?: () => void;
  readonly onPaste: (event: PasteEvent) => void;
  readonly onBlur?: () => void;
}

/**
 * Where the keyboard goes while blocks are selected: a field nobody sees, holding their text selected. The
 * system's Copy, Cut, Select all and Undo work on it, and what they did to the text or its selection tells
 * which it was. Each new text is one step of the field's undo, so there always is one to take back: a text
 * the field had before is an Undo.
 */
export function BlockKeys({ field, label, clip, offer, keys, onUndo, onRedo, onRemove, onReach, onSpace, onPaste, onBlur }: BlockKeysProps) {
  const first = useRef<string | null>(null);
  first.current ??= `${MARKS[0]}\n${clip()}\n`;
  const text = useLocal(first.current);
  const held = useRef({ now: first.current, mark: 0, seen: [first.current] as readonly string[], isFocused: false, isSettled: false, putAt: 0 });
  const select = () => field.setSelection(HEAD, held.current.now.length - 1);
  /** `isFresh` starts the field's undo anew. */
  const put = (isFresh = false) => {
    const { current } = held;
    current.mark = (current.mark + 1) % MARKS.length;
    const next = `${MARKS[current.mark]}\n${clip()}\n`;
    if (isFresh || !current.isFocused) text.set(next);
    else field.replaceRange(0, text.value.length, next);
    current.now = next;
    current.seen = [...current.seen, next].slice(-MOST_SEEN);
    // Until the field says the selection stands where it was put, what it reports is not the person's.
    current.isSettled = false;
    current.putAt = epochNow();
    select();
  };
  if (offer) offer.current = put;

  const typed = (value: string) => {
    const { current } = held;
    const { now, seen } = current;
    current.seen = [...seen, value].slice(-MOST_SEEN);
    if (seen.includes(value)) onUndo();
    else if (!MARKS.includes(value[0] ?? '')) return put(true);
    // Nothing is left of the blocks' text; with none to begin with, the line break before the caret or after it went.
    else if (value === `${now[0]}\n${now.length > HEAD + 1 ? '\n' : ''}`) onRemove();
    else if (value === `${now[0]}\n \n`) onSpace?.();
    put();
  };
  const moved = ({ start, end, timeStamp }: SelectionChangeEvent) => {
    const { current } = held;
    const last = current.now.length - 1;
    if (start === HEAD && end === last) {
      current.isSettled = true;
      return;
    }
    if (!current.isSettled && timeStamp - current.putAt < SETTLE_MS) return;
    if (onReach && start !== end) {
      if (start === 0 && end === last + 1) onReach('all');
      else if (start === HEAD && end === last + 1) onReach(1);
      else if (end < last || start < HEAD) onReach(-1);
    }
    // The next Copy or key finds the text selected again.
    select();
  };
  return (
    <textarea
      ref={field}
      aria-label={label}
      bind={text}
      autoFocus
      rows={1}
      maxRows={1}
      autoComplete="off"
      autoCapitalize="none"
      spellCheck={false}
      onFocus={() => {
        held.current.isFocused = true;
        put();
      }}
      onBlur={() => {
        held.current.isFocused = false;
        onBlur?.();
      }}
      onChange={typed}
      onPaste={event => {
        event.preventDefault();
        onPaste(event);
      }}
      onSelectionChange={moved}
      keys={keys}
      onUndo={event => { event.preventDefault(); onUndo(); }}
      onRedo={event => { event.preventDefault(); onRedo(); }}
      className={e.objectBlock.keys}
    />
  );
}
