import { cx, reveal, useElement, useId, useLocal, type Local, type ElementHandle, type EditorKeys, type EditorKeyEvent } from '@lingxia/view';
import { liuliText } from '../i18n/text';
import { useControlSize } from '../density';
import { Field, type FieldOwnProps } from '../Field/Field';
import { Token } from '../Token/Token';
import { ClearButton } from '../internal/ClearButton';
import { LayerContext } from '../internal/layer';
import { SpinnerMark } from '../internal/spinner';
import { tokenizerRecipe as r } from './Tokenizer.recipe';
import { dataOf } from '../internal/data';

export type TokenizerBinding =
  | {
      /** A View-local cell holding the entries; use it or `value` with `onChange`. */
      bind: Local<readonly string[]>;
      value?: never;
      onChange?: (value: readonly string[]) => void;
    }
  | {
      bind?: never;
      /** The entries, in the order they were typed. */
      value: readonly string[];
      /** Runs with the entries after one is added or removed. */
      onChange: (value: readonly string[]) => void;
    };

export type TokenizerProps = FieldOwnProps & TokenizerBinding & {
  /** A `useElement()` handle on the text box: to focus it from code, as a Popover's `initialFocus`. */
  ref?: ElementHandle;
  /** Shown in the editor while nothing is typed and nothing is entered. */
  placeholder?: string;
  /**
   * Checks an entry before it becomes a token: return the reason it is refused, shown as the field's
   * error, and the text stays in the editor to be corrected: `text => text.includes('@') ? undefined : 'Not an email address'`.
   */
  validate?: (text: string) => string | undefined;
  /**
   * Entries offered under the editor while typing, narrowed to those holding the text; the arrow keys
   * move through them and Return takes one. Text that is none of them is offered as a new entry.
   */
  suggestions?: readonly string[];
  /** Runs as the text changes, for suggestions looked up elsewhere; `suggestions` are then shown as given. */
  onQueryChange?: (query: string) => void;
  /** Shows a spinner in place of the suggestions while they are looked up. @default false */
  loading?: boolean;
  /** The most entries it takes; one more is refused with the reason as the field's error. */
  maxEntries?: number;
  /** A button that removes every entry, shown while there is one. @default false */
  hasClear?: boolean;
  /** Names the clear button. Defaults to "Clear" and the field's label, in the page's language. */
  clearLabel?: string;
  /** Each token's remove button, named with what it removes. Defaults to "Remove <entry>" in the page's language. */
  removeLabel?: (entry: string) => string;
  className?: string;
  /** On the editor; the box gets `<testid>-box`, each token `<testid>-token-<value>`, the list `<testid>-panel`, each suggestion `<testid>-suggestion-<value>`, the new entry `<testid>-create`. */
  'data-testid'?: string;
};

// A comma, a semicolon or a line break ends an entry, so a pasted list splits into tokens.
const separator = /[,;\n]/;
const maxShown = 50;
// The field box's side padding and borders, in px: what its measured content width leaves out.
const boxEdges = 12;

/** Free text turned into tokens as it is typed or pasted: addresses, tags, keywords. */
export function Tokenizer(props: TokenizerProps) {
  const {
    label, labelHidden, description, status, required, hasRequiredMark, optionalLabel, info, disabled = false, disabledMessage, size: ownSize,
    placeholder, validate, suggestions, onQueryChange, loading = false, maxEntries, hasClear = false, clearLabel,
    removeLabel = (entry: string) => liuliText('@liuli.removeNamed', { name: entry }), className, 'data-testid': testId,
  } = props;
  const id = useId();
  const [boxId, listId, panelId] = [`${id}-box`, `${id}-list`, `${id}-panel`];
  const box = useElement();
  const ownEditor = useElement();
  const editor = props.ref ?? ownEditor;
  const open = useLocal(false);
  const active = useLocal(-1);
  const size = useControlSize(ownSize);
  const entries = props.bind ? props.bind.value : props.value;
  const draft = useLocal('');
  const refused = useLocal<string | null>(null);
  const tooMany = maxEntries === undefined ? '' : liuliText('@liuli.tokenizer.max', { count: maxEntries });
  const set = (next: readonly string[]) => { props.bind?.set(next); props.onChange?.(next); };

  // Adds each finished piece; a refused or unfinished piece stays in the editor.
  const commit = (text: string, isFinished: boolean) => {
    const pieces = text.split(separator);
    const tail = isFinished ? '' : pieces.pop() ?? '';
    const added: string[] = [];
    const kept: string[] = [];
    let reason: string | undefined;
    for (const piece of pieces.map(each => each.trim()).filter(each => each !== '')) {
      if (entries.includes(piece) || added.includes(piece)) continue;
      const why = maxEntries !== undefined && entries.length + added.length >= maxEntries ? tooMany : validate?.(piece);
      if (why === undefined) added.push(piece);
      else {
        kept.push(piece);
        reason ??= why;
      }
    }
    if (added.length > 0) set([...entries, ...added]);
    draft.set([...kept, tail.trimStart()].filter(each => each !== '').join(', '));
    refused.set(reason ?? null);
    active.set(-1);
  };

  const typed = draft.value.trim();
  const lower = typed.toLowerCase();
  const isFull = maxEntries !== undefined && entries.length >= maxEntries;
  const offered = (suggestions === undefined || typed === '' ? [] : onQueryChange ? suggestions : suggestions.filter(each => each.toLowerCase().includes(lower)))
    .filter(each => !entries.includes(each)).slice(0, maxShown);
  const canCreate = suggestions !== undefined && typed !== '' && !offered.some(each => each.toLowerCase() === lower) && !entries.includes(typed);
  // The rows the arrow keys move through: the suggestions, then the new entry.
  const rows = [...offered, ...(canCreate ? [typed] : [])];
  const isShowing = open.value && !disabled && !isFull && (loading || rows.length > 0);
  const close = () => { open.set(false); active.set(-1); };
  const show = (index: number) => { open.set(true); active.set(index); if (index >= 0) reveal(`${listId}-${index}`); };
  const take = (text: string) => { commit(text, true); close(); onQueryChange?.(''); };
  const keys: EditorKeys = {
    ...(isShowing && rows.length > 0 ? {
      ArrowDown: (event: EditorKeyEvent) => { event.preventDefault(); show(Math.min(active.value + 1, rows.length - 1)); },
      ArrowUp: (event: EditorKeyEvent) => { event.preventDefault(); show(Math.max(active.value - 1, 0)); },
      Escape: (event: EditorKeyEvent) => { event.preventDefault(); close(); },
    } : {}),
    Enter: event => { event.preventDefault(); take(isShowing && active.value >= 0 ? rows[active.value] : draft.value); },
    // With nothing typed, Backspace takes the last token back; otherwise it edits the text.
    Backspace: event => {
      if (draft.value !== '' || entries.length === 0 || disabled) return;
      event.preventDefault();
      set(entries.slice(0, -1));
    },
  };

  const shown = refused.value !== null ? { type: 'error' as const, message: refused.value } : status;
  return (
    <Field
      label={label}
      labelHidden={labelHidden}
      description={description}
      status={shown}
      required={required}
      hasRequiredMark={hasRequiredMark}
      optionalLabel={optionalLabel}
      info={info}
      disabled={disabled}
      disabledMessage={disabledMessage}
      size={size}
      className={className}
    >
      {control => (
        <>
        <view
          id={boxId}
          ref={box}
          role="group"
          aria-label={control['aria-label']}
          data-testid={testId && `${testId}-box`}
          className={cx(r.box.base, r.box.size[size], shown && r.box.status[shown.type], disabled && r.box.disabled)}
        >
          {entries.map((entry, index) => (
            <Token
              key={entry}
              label={entry}
              size="sm"
              disabled={disabled}
              removeLabel={removeLabel(entry)}
              onRemove={() => set(entries.filter(each => each !== entry))}
              data-testid={testId && `${testId}-token-${entry}`}
            />
          ))}
          <input
            role={suggestions !== undefined ? 'combobox' : undefined}
            aria-autocomplete={suggestions !== undefined ? 'list' : undefined}
            aria-expanded={suggestions !== undefined ? isShowing : undefined}
            aria-controls={suggestions !== undefined ? listId : undefined}
            aria-activedescendant={isShowing && active.value >= 0 ? `${listId}-${active.value}` : undefined}
            aria-label={control['aria-label']}
            aria-describedby={control['aria-describedby']}
            aria-invalid={control['aria-invalid']}
            aria-required={control['aria-required']}
            value={draft.value}
            placeholder={entries.length === 0 ? placeholder : undefined}
            onChange={text => {
              if (refused.value !== null) refused.set(null);
              if (separator.test(text)) commit(text, false);
              else draft.set(text);
              open.set(true);
              active.set(-1);
              onQueryChange?.(text);
            }}
            keys={keys}
            onBlur={() => { if (draft.value.trim() !== '') commit(draft.value, true); close(); }}
            disabled={control.disabled}
            ref={editor}
            data-testid={testId} {...dataOf(props)}
            className={cx(r.editor.base, r.editor.size[size])}
          />
          {hasClear && entries.length > 0 && !disabled && (
            <ClearButton label={label} clearLabel={clearLabel} onClear={() => { set([]); draft.set(''); refused.set(null); }} field={editor} testId={testId} className={r.clear.base} iconClassName={r.clear.icon} />
          )}
        </view>
        {suggestions !== undefined && (
          // A manual popover takes no focus, so the text keeps the keys while the list is open.
          <popover
            id={panelId}
            mode="manual"
            anchor={boxId}
            open={isShowing}
            onOpenChange={value => { if (!value) close(); }}
            data-testid={testId && `${testId}-panel`}
            className={r.popover.base}
            style={box.box ? { width: box.box.width + boxEdges } : undefined}
          >
            <LayerContext.Provider value="overlay">
              <scroll className={r.list.base}>
                {loading ? <SpinnerMark className={r.spinner.base} /> : (
                  <view id={listId} role="listbox" aria-label={label} className={r.list.box}>
                    {rows.map((row, index) => {
                      const isCreate = canCreate && index === rows.length - 1;
                      return (
                        <button
                          key={isCreate ? '\u0000create' : row}
                          id={`${listId}-${index}`}
                          role="option"
                          aria-selected={false}
                          onClick={() => { take(row); editor.focus(); }}
                          data-testid={testId && (isCreate ? `${testId}-create` : `${testId}-suggestion-${row}`)}
                          className={cx(r.option.base, r.option.size[size], index === active.value && r.option.active)}
                        >
                          <text className={cx(r.optionLabel.base, isCreate && r.optionLabel.create)}>{isCreate ? liuliText('@liuli.tokenizer.create', { name: row }) : row}</text>
                        </button>
                      );
                    })}
                  </view>
                )}
              </scroll>
            </LayerContext.Provider>
          </popover>
        )}
        </>
      )}
    </Field>
  );
}
