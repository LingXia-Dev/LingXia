import { cx, useEditor, useElement, useEvery, useId, useLocal, type Child, type DropEvent, type Editor, type Local, type PasteEvent, type EditorKeys } from '@lingxia/view';
import { attachOf, type AttachEvent } from '../attach';

export type { AttachEvent };
export type { AttachReason } from '../attach';
import { liuliText } from '../i18n/text';
import { Dialog } from '../Dialog/Dialog';
import { IconButton } from '../IconButton/IconButton';
import { Token } from '../Token/Token';
import { composerRecipe as r } from './Composer.recipe';
import { dataOf } from '../internal/data';

export type ComposerBinding =
  | {
      /** A text cell (`useLocal('')`) holding the draft. */
      bind: Local<string>;
      value?: never;
      onChange?: (value: string) => void;
    }
  | {
      bind?: never;
      /** The draft; pass `onChange` with it. */
      value: string;
      onChange: (value: string) => void;
    };

export type ComposerStop =
  | { onStop?: never; stopLabel?: never }
  | {
      /** While sending, the send button becomes a stop button that runs this, as when a reply is being written. */
      onStop: () => void;
      /** The stop button's name: "Stop". Defaults to "Stop" in the page's language. */
      stopLabel?: string;
    };

export interface ComposerSuggestion {
  /** Tells it from the others. */
  value: string;
  /** What the list shows and what is matched against what follows the trigger: "summarize", "Ana Lima". */
  label: string;
  /** A quieter line beside the label: what a command does, a person's role. */
  description?: string;
  /** What replaces the trigger and the typed text. @default the trigger, the label and a space: "@Ana Lima " */
  insert?: string;
}

export interface ComposerTrigger {
  /** The character that opens the list at the start of a word: `/` for commands, `@` for people. */
  char: string;
  /** Names the list for assistive tech: "Commands", "People". */
  label: string;
  /** The suggestions, matched by label against what was typed after the trigger; or a function of that text, for a list the app narrows itself. */
  items: readonly ComposerSuggestion[] | ((query: string) => readonly ComposerSuggestion[]);
  /** Runs after a suggestion goes into the draft. */
  onSelect?: (suggestion: ComposerSuggestion) => void;
}

export type ComposerDictationStatus = 'idle' | 'listening' | 'recognizing';

/** The app runs dictation. The composer draws its button and sends nothing until it is idle. */
export interface ComposerDictation {
  /** `listening` while the microphone is on, then `recognizing` until the last words are in the draft. Return to `idle` however it ends, failure included. */
  status: ComposerDictationStatus;
  /** A press while idle. Runs again on another press until `status` changes. */
  onStart: () => void;
  /** A press while listening. The person has finished speaking. */
  onStop: () => void;
  /** A press while recognizing. Discard the pending text and return to `idle`. Without this the button ignores presses then. */
  onCancel?: () => void;
}

/** What a Composer sends: the draft, trimmed, and the long pastes held beside it. */
export interface ComposerMessage { readonly text: string; readonly pasted: readonly string[] }

export type ComposerProps = ComposerBinding & ComposerStop & {
  /** A `useEditor()` handle on the text box: to focus it or edit the draft from code, as a Popover's `initialFocus`. */
  ref?: Editor;
  /**
   * Lists that open at the caret when a word starts with their character, `/` or `@`: the arrow keys move through one, Return or a press puts the suggestion in the draft,
   * as one undo step with the caret after it.
   */
  triggers?: readonly ComposerTrigger[];
  /** The field\'s accessible name: "Message", "Reply to Kai". Not drawn. */
  label: string;
  /** A hint shown while the draft is empty. */
  placeholder?: string;
  /**
   * Runs with the draft, trimmed, and the long pastes held beside it, from the send button or the
   * keyboard\'s send key. The app sends them and empties the draft; the pastes clear themselves.
   */
  onSubmit: (message: ComposerMessage) => void;
  /** A paste at least this many characters long is held beside the draft as a block, which a press previews and a button removes. @default 1000 */
  longPasteLength?: number;
  /** The send button\'s name: "Send". Defaults to "Send" in the page's language. */
  sendLabel?: string;
  /** The send button shows a spinner and takes no press, or becomes the stop button with `onStop`; the draft stays editable. @default false */
  sending?: boolean;
  /** Before the text, or under it at the start once the draft takes more than a line: an IconButton that attaches a file or a picture. */
  startContent?: Child;
  /** Before the send button: IconButtons for a model or the mode to send in. */
  endContent?: Child;
  /** A microphone after `endContent`. Typing stays open, but the send button and key wait for dictation to be idle. */
  dictation?: ComposerDictation;
  /** What is attached, shown inside the composer over the text: Tokens or Thumbnails, each with its own way to remove it. */
  attachments?: Child;
  /** A pasted picture or copied files, and files dragged onto the composer from the desktop, as copies in the app's temp storage (`lx://temp/…`): the app attaches them. The surface lights while a drag is over it; a paste that brings files inserts no text. */
  onAttach?: (event: AttachEvent) => void;
  /** A live microphone can still be stopped and recognition canceled. @default false */
  disabled?: boolean;
  /** Why it is disabled, shown under the field: "Only members can reply." */
  disabledMessage?: string;
  className?: string;
  /** On the field; the send button gets `<testid>-send`, a trigger's list `<testid>-panel`, a suggestion `<testid>-suggestion-<value>`. */
  'data-testid'?: string;
};

// In points: the send button at the medium size, the gap between two parts, and what the text keeps
// clear at its sides, with a little to spare so the change comes just before the text would wrap.
const sendWidth = 40;
const gap = 4;
const textInset = 24;
// A first line longer than this is never measured: it cannot fit beside the buttons.
const longest = 200;
// Suggestions shown at once; typing narrows the rest.
const mostSuggestions = 8;

/** The trigger a caret sits in: its character starts a word and no space comes between it and the caret. */
function triggerAt(draft: string, caret: number, triggers: readonly ComposerTrigger[]): { trigger: ComposerTrigger; start: number; query: string } | null {
  for (let index = caret - 1; index >= 0; index--) {
    const char = draft[index];
    if (/\s/.test(char)) return null;
    const trigger = triggers.find(each => each.char === char);
    if (trigger && (index === 0 || /\s/.test(draft[index - 1]))) return { trigger, start: index, query: draft.slice(index + 1, caret) };
  }
  return null;
}

function suggestionsFor(trigger: ComposerTrigger, query: string): readonly ComposerSuggestion[] {
  if (typeof trigger.items === 'function') return trigger.items(query).slice(0, mostSuggestions);
  const typed = query.toLowerCase();
  const starts = trigger.items.filter(item => item.label.toLowerCase().startsWith(typed));
  const within = trigger.items.filter(item => !item.label.toLowerCase().startsWith(typed) && item.label.toLowerCase().includes(typed));
  return [...starts, ...within].slice(0, mostSuggestions);
}

/** Where a message is written and sent: one surface holding the text, which grows to five lines, and its buttons. */
export function Composer(props: ComposerProps) {
  const { label, placeholder, onSubmit, longPasteLength = 1000, sendLabel = liuliText('@liuli.send'), sending = false, onStop, stopLabel = liuliText('@liuli.stop'), startContent, endContent, dictation, attachments, onAttach, disabled = false, disabledMessage, className, 'data-testid': testId } = props;
  const { triggers } = props;
  const own = useEditor();
  const field = props.ref ?? own;
  const draft = props.bind ? props.bind.value : props.value;
  const text = draft.trim();
  const pasted = useLocal<readonly string[]>([]);
  const previewed = useLocal<number | null>(null);
  const status = dictation?.status ?? 'idle';
  const recognizing = status === 'recognizing';
  // A second tap on Stop must not discard the speech. Skipping the hook resets it for the next recording.
  const guarded = recognizing ? useLocal(true) : null;
  if (guarded?.value) useEvery(500, () => guarded.set(false));
  const canSend = !disabled && !sending && status === 'idle' && (text !== '' || pasted.value.length > 0);
  const send = () => {
    if (!canSend) return;
    onSubmit({ text, pasted: pasted.value });
    pasted.set([]);
  };
  const paste = (event: PasteEvent) => {
    if (onAttach && event.files.length > 0) {
      event.preventDefault();
      onAttach(attachOf(event, 'paste'));
      return;
    }
    if (event.text.length < longPasteLength) return;
    event.preventDefault();
    pasted.set([...pasted.value, event.text]);
  };
  const isStoppable = sending && onStop !== undefined && !disabled;
  const over = useLocal(false);
  const drops = onAttach !== undefined && !disabled ? {
    onDropOver: (event: { over: boolean }) => over.set(event.over),
    onDrop: (event: DropEvent) => { over.set(false); onAttach(attachOf(event, 'drop')); },
  } : {};
  const surface = useElement();
  const start = useElement();
  const end = useElement();
  const line = useElement();
  const id = useId();
  const [editorId, panelId, listId] = [`${id}-editor`, `${id}-panel`, `${id}-suggestions`];
  const caret = useLocal<number | null>(null);
  // The trigger the person closed with Escape, by where it starts, so it stays closed until they leave it.
  const dismissed = useLocal<number | null>(null);
  const active = useLocal(0);
  const found = triggers !== undefined && caret.value !== null && !disabled ? triggerAt(draft, Math.min(caret.value, draft.length), triggers) : null;
  const suggestions = found !== null && found.start !== dismissed.value ? suggestionsFor(found.trigger, found.query) : [];
  const isSuggesting = found !== null && suggestions.length > 0;
  const at = Math.min(active.value, suggestions.length - 1);
  const choose = (suggestion: ComposerSuggestion) => {
    if (found === null) return;
    const to = Math.min(caret.value ?? draft.length, draft.length);
    const text = suggestion.insert ?? `${found.trigger.char}${suggestion.label} `;
    // Through the editor, so the caret lands after the suggestion; a value set from outside would move it to the end.
    field.replaceRange(found.start, to, text);
    caret.set(found.start + text.length);
    active.set(0);
    found.trigger.onSelect?.(suggestion);
  };
  const keys: EditorKeys | undefined = isSuggesting ? {
    ArrowDown: event => { event.preventDefault(); active.set((at + 1) % suggestions.length); },
    ArrowUp: event => { event.preventDefault(); active.set((at - 1 + suggestions.length) % suggestions.length); },
    Enter: event => { event.preventDefault(); choose(suggestions[at]); },
    Escape: event => { event.preventDefault(); dismissed.set(found.start); },
  } : undefined;
  // One row while the draft fits on one line beside the buttons; past that the text takes the full
  // width and the buttons go under it. The test is the draft's own width against the composer's,
  // neither of which the choice changes, so typing at the boundary cannot flip it back and forth.
  const hasEnd = endContent !== undefined || dictation !== undefined;
  const room = surface.box === null ? null
    : surface.box.width - (hasEnd ? end.box?.width ?? sendWidth * 2 : sendWidth) - gap - textInset - (startContent !== undefined ? (start.box?.width ?? sendWidth) + gap : 0);
  const hasAttachments = attachments !== undefined || pasted.value.length > 0;
  const isStacked = hasAttachments || draft.includes('\n') || draft.length > longest
    || (room !== null && line.box !== null ? line.box.width > room : draft.length > 28);
  const editor = {
    ref: field,
    id: editorId,
    rows: 1,
    maxRows: 5,
    'aria-label': label,
    placeholder,
    enterKeyHint: 'send' as const,
    onSubmit: send,
    onPaste: paste,
    disabled: disabled,
    ...(triggers !== undefined ? {
      onSelectionChange: (selection: { start: number; end: number }) => {
        caret.set(selection.start === selection.end ? selection.start : null);
        if (dismissed.value !== null && (selection.start <= dismissed.value || selection.start !== selection.end)) dismissed.set(null);
        active.set(0);
      },
      keys,
      // The editor keeps focus; a screen reader hears the suggestion the arrows reach.
      ...(isSuggesting ? { 'aria-controls': listId, 'aria-activedescendant': `${listId}-${at}` } : {}),
    } : {}),
    'data-testid': testId, ...dataOf(props),
    className: r.editor.base,
  };
  const sendButton = (classes: string) => (
    <IconButton
      label={isStoppable ? stopLabel : sendLabel}
      icon={isStoppable ? 'stop' : 'send'}
      variant="primary"
      disabled={sending ? disabled : !canSend}
      loading={sending && !isStoppable}
      onClick={isStoppable ? onStop : send}
      className={classes}
      data-testid={testId && `${testId}-send`}
    />
  );
  return (
    <view className={cx(r.root.base, className)}>
      <view ref={surface} {...drops} className={cx(r.surface.base, disabled ? r.surface.disabled : r.surface.focus, over.value && onAttach !== undefined && !disabled && r.surface.over)}>
        {hasAttachments && (
          <view inert={disabled} className={cx(r.attachments.base, disabled && r.off)}>
            {pasted.value.map((block, index) => (
              <Token
                key={`pasted-${index}`}
                label={liuliText('@liuli.composer.pasted', { count: block.replace(/\n+$/, '').split('\n').length })}
                startIcon="document"
                disabled={disabled}
                onClick={() => previewed.set(index)}
                onRemove={() => pasted.set(pasted.value.filter((_, at) => at !== index))}
                data-testid={testId && `${testId}-pasted-${index}`}
              />
            ))}
            {attachments}
          </view>
        )}
        {startContent !== undefined && <view ref={start} inert={disabled} className={cx(r.start.base, isStacked && r.start.stacked, disabled && r.off)}>{startContent}</view>}
        <view className={cx(r.field.base, isStacked ? r.field.stacked : startContent !== undefined ? r.field.row : r.field.rowAlone)}>
          {props.bind ? <textarea {...editor} bind={props.bind} onChange={props.onChange} /> : <textarea {...editor} value={props.value} onChange={props.onChange} />}
        </view>
        {!hasEnd ? sendButton(cx(r.send.base, r.send.alone, isStacked && r.send.stacked)) : (
          <view ref={end} className={cx(r.end.base, isStacked && r.end.stacked)}>
            {endContent !== undefined && <view inert={disabled} className={cx(r.end.actions, disabled && r.off)}>{endContent}</view>}
            {dictation && (
              <IconButton
                label={liuliText(recognizing
                  ? dictation.onCancel ? '@liuli.composer.cancelDictation' : '@liuli.composer.recognizing'
                  : status === 'listening' ? '@liuli.composer.stopDictation' : '@liuli.composer.dictate')}
                icon="microphone"
                variant="ghost"
                keepFocus
                disabled={disabled && status === 'idle'}
                loading={recognizing}
                {...{ lxPressWhileLoading: recognizing && !!dictation.onCancel && !guarded?.value }}
                onClick={() => {
                  if (status === 'idle') dictation.onStart();
                  else if (status === 'listening') dictation.onStop();
                  else dictation.onCancel?.();
                }}
                className={cx(r.dictate.base, r.dictate.status[status])}
                data-testid={testId && `${testId}-dictate`}
              />
            )}
            {sendButton(r.send.base)}
          </view>
        )}
        {/* The draft's first line as it would be set on one line, measured and never seen. */}
        <view aria-hidden className={r.measure.base}>
          <text ref={line} className={r.measure.line}>{draft.split('\n', 1)[0].slice(0, longest)}</text>
        </view>
      </view>
      <text role="status" className={r.status.base}>{recognizing ? liuliText('@liuli.composer.recognizing') : ''}</text>
      {disabled && disabledMessage !== undefined && <text className={r.reason.base}>{disabledMessage}</text>}
      <Dialog
        open={previewed.value !== null && pasted.value[previewed.value] !== undefined}
        onOpenChange={open => { if (!open) previewed.set(null); }}
        label={liuliText('@liuli.composer.pastedTitle')}
        hasCloseButton
        data-testid={testId && `${testId}-preview`}
      >
        <text className={r.pastedText.base}>{previewed.value === null ? '' : pasted.value[previewed.value] ?? ''}</text>
      </Dialog>
      {triggers !== undefined && (
        // A manual popover at the caret takes no focus, so the text keeps the keys while the list is open.
        <popover id={panelId} mode="manual" anchor={`${editorId}:caret`} open={isSuggesting} onOpenChange={open => { if (!open && found !== null) dismissed.set(found.start); }} data-testid={testId && `${testId}-panel`} className={r.suggestions.base}>
          <view id={listId} role="listbox" aria-label={found?.trigger.label} className={r.suggestionList.base}>
            {suggestions.map((suggestion, index) => (
              <button
                key={suggestion.value}
                id={`${listId}-${index}`}
                role="option"
                aria-selected={index === at}
                onClick={() => choose(suggestion)}
                data-testid={testId && `${testId}-suggestion-${suggestion.value}`}
                className={cx(r.suggestion.base, index === at && r.suggestion.active)}
              >
                <text className={r.suggestionLabel.base}>{suggestion.label}</text>
                {suggestion.description !== undefined && <text className={r.suggestionDescription.base}>{suggestion.description}</text>}
              </button>
            ))}
          </view>
        </popover>
      )}
    </view>
  );
}
