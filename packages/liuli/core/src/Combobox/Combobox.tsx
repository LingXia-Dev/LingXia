import { cx, reveal, useElement, useEnv, useId, useLocal, useRef, type Child, type Local, type ElementHandle, type EditorKeys } from '@lingxia/view';
import { liuliText } from '../i18n/text';
import { useControlSize } from '../density';
import { Field, type FieldOwnProps, type FieldSize } from '../Field/Field';
import { TextInput } from '../TextInput/TextInput';
import { Glyph } from '../internal/Glyph';
import type { IconRef } from '../Icon/Icon';
import { LayerContext } from '../internal/layer';
import { SpinnerMark } from '../internal/spinner';
import { comboboxRecipe as r } from './Combobox.recipe';
import { dataOf } from '../internal/data';
import { ClearButton, useClearDock } from '../internal/ClearButton';

export interface ComboboxOption {
  /** What `value` and `onChange` carry. */
  value: string;
  /** The text in the box and in the list, and what the search matches. */
  label: string;
  /** A second, quieter line in the list. */
  description?: string;
  /** An icon by name from the set, or a definition, before the label in the list; hidden from assistive tech. */
  icon?: IconRef;
  /** @default false */
  disabled?: boolean;
}

export type ComboboxBinding =
  | {
      /** A View-local cell the combobox reads and writes; use it or `value` with `onChange`. */
      bind: Local<string | null>;
      value?: never;
      onChange?: (value: string | null) => void;
    }
  | {
      bind?: never;
      /** The chosen option's value; `null` shows the placeholder. */
      value: string | null;
      /** Runs with the chosen option's value, or `null` when cleared. */
      onChange: (value: string | null) => void;
    };

export type ComboboxProps = FieldOwnProps & ComboboxBinding & {
  /** A `useElement()` handle on the field: its text box, or on a phone the button that opens the sheet: to focus it from code, as a Popover's `initialFocus`. */
  ref?: ElementHandle;
  /** The choices. By default the list shows those whose label contains what was typed, whatever its case. */
  items: readonly ComboboxOption[];
  /** Shown in the box while nothing is chosen. */
  placeholder?: string;
  /** A button at the box's end that empties it, shown while something is chosen and the field is enabled. @default false */
  hasClear?: boolean;
  /** Names the clear button. Defaults to "Clear" and the field's label, in the page's language. */
  clearLabel?: string;
  /** The search field's accessible name: "Search countries". Defaults to "Search" in the page's language. */
  searchLabel?: string;
  /** Shown in the search field while it is empty. */
  searchPlaceholder?: string;
  /** Shown in place of the list when no option matches: "No country matches". Defaults to "No matches" in the page's language. */
  noMatchesLabel?: string;
  /** Shown under the list when more than fifty options match: "Keep typing to see more". */
  moreLabel?: string;
  /** Shows a close button in the sheet a finger gets; without it the sheet closes by a tap outside, a drag or Back. @default false */
  hasCloseButton?: boolean;
  /** Names the close button. Defaults to "Close" in the page's language. */
  closeLabel?: string;
  /**
   * Runs with each change of the search text. With it the list shows `items` as given, so the
   * app does the matching: by its own rule, or by asking a server.
   */
  onQueryChange?: (query: string) => void;
  /** Shows a spinner in place of the list while the app fetches options. @default false */
  loading?: boolean;
  /** Runs when the person leaves the field: the editor loses focus, or the sheet a finger gets closes. */
  onBlur?: () => void;
  className?: string;
  /** On the trigger; the search field is `<id>-search`, an option `<id>-<value>`. */
  'data-testid'?: string;
};

// A list a person scans is short; past this the search narrows it.
const maxShown = 50;
// On its 20-point box: a 1.75 pt line, as the engine strokes a select's chevron.
const chevronWeight = 2.1;

const inWord = /[\p{L}\p{N}]/u;

/** How well a label matches: 0 from its start, 1 from the start of a later word, 2 inside a word, -1 not at all. */
function rank(label: string, typed: string): number {
  const text = label.toLowerCase();
  let at = text.indexOf(typed);
  if (at <= 0) return at;
  let best = 2;
  for (; at >= 0 && best === 2; at = text.indexOf(typed, at + 1)) if (!inWord.test(text[at - 1])) best = 1;
  return best;
}

/** The options whose label holds what was typed, best match first, otherwise in the order given. */
function ranked(items: readonly ComboboxOption[], typed: string): readonly ComboboxOption[] {
  if (typed === '') return items;
  const tiers: ComboboxOption[][] = [[], [], []];
  for (const option of items) tiers[rank(option.label, typed)]?.push(option);
  return tiers.flat();
}

interface OptionsProps {
  label: string;
  items: readonly ComboboxOption[];
  current: string | null;
  size: FieldSize;
  testId?: string;
  onSelect: (value: string) => void;
  /** The list's id and the active option's index, for a field that keeps focus while its list is open. */
  listId?: string;
  active?: number;
}

const optionId = (listId: string, index: number) => `${listId}-${index}`;

/** The options as a listbox; the chosen one carries a tick, the active one a wash. */
function Options({ label, items, current, size, testId, onSelect, listId, active }: OptionsProps) {
  return (
    <view id={listId} role="listbox" aria-label={label} className={r.list.box}>
      {items.map((option, index) => (
        <button
          key={option.value}
          id={listId === undefined ? undefined : optionId(listId, index)}
          role="option"
          aria-selected={option.value === current}
          disabled={option.disabled}
          onClick={() => onSelect(option.value)}
          data-testid={testId && `${testId}-${option.value}`}
          className={cx(r.option.base, r.option.size[size], index === active && r.option.active)}
        >
          {option.icon !== undefined && <Glyph name={option.icon} className={r.optionIcon.base} />}
          <view className={r.optionText.base}>
            <text className={r.optionLabel.base}>{option.label}</text>
            {option.description !== undefined && <text className={r.optionDescription.base}>{option.description}</text>}
          </view>
          {option.value === current && <Glyph name="check" weight={2.5} className={r.optionCheck.base} />}
        </button>
      ))}
    </view>
  );
}

interface PanelProps {
  label: string;
  items: readonly ComboboxOption[];
  current: string | null;
  size: FieldSize;
  searchLabel: string;
  searchPlaceholder?: string;
  noMatchesLabel: string;
  moreLabel?: string;
  onQueryChange?: (query: string) => void;
  loading: boolean;
  listClass: string;
  testId?: string;
  onSelect: (value: string) => void;
}

/** The sheet's search field and list. It lives inside the sheet, so what was typed is forgotten when that closes. */
function ComboboxPanel({
  label, items, current, size, searchLabel, searchPlaceholder, noMatchesLabel, moreLabel, onQueryChange, loading, listClass, testId, onSelect,
}: PanelProps) {
  const query = useLocal('');
  const typed = query.value.trim().toLowerCase();
  const matches = onQueryChange ? items : ranked(items, typed);
  const shown = matches.slice(0, maxShown);
  const first = shown.find(option => !option.disabled);
  return (
    <LayerContext.Provider value="overlay">
      <view className={r.list.box}>
        <TextInput
          label={searchLabel}
          labelHidden
          startIcon="search"
          enterKeyHint="search"
          size={size}
          placeholder={searchPlaceholder}
          value={query.value}
          onChange={text => { query.set(text); onQueryChange?.(text); }}
          // Return takes the first match, so a choice needs no pointer and no arrow keys.
          onSubmit={() => { if (first) onSelect(first.value); }}
          data-testid={testId && `${testId}-search`}
        />
        <scroll className={listClass}>
          {!loading && shown.length > 0 && <Options label={label} items={shown} current={current} size={size} testId={testId} onSelect={onSelect} />}
          {loading && <SpinnerMark className={r.spinner.base} />}
          {!loading && shown.length === 0 && <text role="status" className={r.note.base}>{noMatchesLabel}</text>}
          {!loading && matches.length > shown.length && moreLabel !== undefined && <text className={r.note.base}>{moreLabel}</text>}
        </scroll>
      </view>
    </LayerContext.Provider>
  );
}

// The field box's side padding and borders, in px: what its measured content width leaves out.
const boxEdges = 26;

interface TypeaheadProps {
  field?: ElementHandle;
  control: { 'aria-label': string; 'aria-describedby'?: string; 'aria-invalid'?: boolean; 'aria-required'?: boolean; disabled?: boolean };
  label: string;
  items: readonly ComboboxOption[];
  current: string | null;
  size: FieldSize;
  statusType?: 'error' | 'warning' | 'success';
  disabled: boolean;
  placeholder?: string;
  noMatchesLabel: string;
  moreLabel?: string;
  onQueryChange?: (query: string) => void;
  loading: boolean;
  testId?: string;
  /** The field's own `data-*` props, for the editor that carries its test id. */
  data: Record<string, unknown>;
  hasClear: boolean;
  clearLabel?: string;
  onChange: (value: string | null) => void;
  onBlur?: () => void;
}

/**
 * The field for a mouse and keyboard: the box is the editor. Typing narrows a list that hangs
 * under it while focus stays in the text; the arrow keys move through the list and Return chooses.
 */
function ComboboxTypeahead({
  control, label, items, current, size, statusType, disabled, placeholder, noMatchesLabel, moreLabel, onQueryChange, loading, testId, data, hasClear, clearLabel, onChange, onBlur, field: given,
}: TypeaheadProps) {
  const id = useId();
  const [boxId, listId, panelId] = [`${id}-box`, `${id}-list`, `${id}-panel`];
  const box = useElement();
  const own = useElement();
  const field = given ?? own;
  const open = useLocal(false);
  // What was typed since the list opened; `null` while the box still shows the choice, when the list shows every option.
  const query = useLocal<string | null>(null);
  const active = useLocal(-1);
  const chosen = items.find(option => option.value === current);
  const typed = (query.value ?? '').trim().toLowerCase();
  const matches = onQueryChange || query.value === null ? items : ranked(items, typed);
  const shown = matches.slice(0, maxShown);
  // An app matching on its own hears the query go, or it would show the old matches on the next opening.
  const close = () => { if (query.value) onQueryChange?.(''); open.set(false); query.set(null); active.set(-1); };
  const choose = (value: string | null) => { onChange(value); close(); };
  const show = (index: number) => { open.set(true); active.set(index); if (index >= 0) reveal(optionId(listId, index)); };
  // The next option that can be chosen, from `from` in `direction`, stopping at the ends; -1 when none is.
  const step = (from: number, direction: 1 | -1) => {
    for (let index = from + direction; index >= 0 && index < shown.length; index += direction) if (!shown[index].disabled) return index;
    return from >= 0 && from < shown.length ? from : -1;
  };
  const first = () => step(-1, 1);
  const last = () => step(shown.length, -1);
  const isShowing = open.value && !disabled;
  const keys: EditorKeys = {
    ArrowDown: event => {
      event.preventDefault();
      if (isShowing) return show(step(active.value, 1));
      const at = shown.findIndex(option => option.value === current && !option.disabled);
      show(at >= 0 ? at : first());
    },
    ArrowUp: event => { event.preventDefault(); show(isShowing && active.value >= 0 ? step(active.value, -1) : last()); },
    // Listed only while the list is open: closed, they belong to the text.
    ...(isShowing ? {
      Home: event => { event.preventDefault(); show(first()); },
      End: event => { event.preventDefault(); show(last()); },
      // Return takes the active option, or the first match of what was typed.
      Enter: event => { event.preventDefault(); const pick = shown[active.value] ?? (query.value !== null ? shown[first()] : undefined); if (pick && !pick.disabled) choose(pick.value); },
      Escape: event => { event.preventDefault(); close(); },
    } : {}),
  };
  return (
    <>
      <view id={boxId} ref={box} className={cx(r.trigger.base, r.trigger.size[size], r.trigger.editable, statusType && r.trigger.status[statusType], disabled && r.trigger.disabled)}>
        <input
          role="combobox"
          aria-autocomplete="list"
          aria-expanded={isShowing}
          aria-controls={listId}
          aria-activedescendant={isShowing && active.value >= 0 ? optionId(listId, active.value) : undefined}
          aria-label={control['aria-label']}
          aria-describedby={control['aria-describedby']}
          aria-invalid={control['aria-invalid']}
          aria-required={control['aria-required']}
          value={query.value ?? chosen?.label ?? ''}
          placeholder={placeholder}
          onChange={text => { query.set(text); open.set(true); active.set(-1); onQueryChange?.(text); }}
          onFocus={() => open.set(true)}
          // Leaving with the text emptied clears the choice; anything else typed and not chosen is dropped.
          onBlur={() => { if (query.value !== null && query.value.trim() === '' && current !== null) onChange(null); close(); onBlur?.(); }}
          keys={keys}
          disabled={control.disabled}
          ref={field}
          data-testid={testId} {...data}
          className={cx(r.editor.base, r.value.size[size])}
        />
        {hasClear && current !== null && !disabled && (
          <ClearButton label={label} clearLabel={clearLabel} onClear={() => choose(null)} field={field} testId={testId} className={r.clear.base} iconClassName={r.clear.icon} />
        )}
        <Glyph name="chevron-down" weight={chevronWeight} side={20} className={cx(r.chevron.base, disabled && r.chevron.disabled)} />
      </view>
      {/* A manual popover takes no focus and has no backdrop, so the text keeps the keys while the list is open. */}
      <popover
        id={panelId} mode="manual"
        anchor={boxId}
        open={isShowing}
        onOpenChange={value => { if (!value) close(); }}
        data-testid={testId && `${testId}-panel`}
        className={r.popover.typeahead}
        style={box.box ? { width: box.box.width + boxEdges } : undefined}
      >
        <LayerContext.Provider value="overlay">
          <scroll className={r.list.popover}>
            {!loading && shown.length > 0 && <Options label={label} items={shown} current={current} size={size} testId={testId} onSelect={choose} listId={listId} active={active.value} />}
            {loading && <SpinnerMark className={r.spinner.base} />}
            {!loading && shown.length === 0 && <text role="status" className={r.note.base}>{noMatchesLabel}</text>}
            {!loading && matches.length > shown.length && moreLabel !== undefined && <text className={r.note.base}>{moreLabel}</text>}
          </scroll>
        </LayerContext.Provider>
      </popover>
    </>
  );
}

/** One choice from a long list, found by typing: in the field itself with a keyboard, in a sheet with a finger. */
export function Combobox(props: ComboboxProps) {
  const {
    label, labelHidden, description, status, required, hasRequiredMark, optionalLabel, info, disabled = false, disabledMessage, size: ownSize,
    items, placeholder, hasClear = false, clearLabel, searchLabel = liuliText('@liuli.search'), searchPlaceholder, noMatchesLabel = liuliText('@liuli.noMatches'), moreLabel, hasCloseButton = false, closeLabel = liuliText('@liuli.close'), onQueryChange, loading = false, onBlur,
    className, 'data-testid': testId,
  } = props;
  const size = useControlSize(ownSize);
  const env = useEnv();
  // A finger gets a sheet with room for the keyboard; a mouse and keyboard type in the field itself.
  const isSheet = env.pointer === 'coarse';
  const open = useLocal(false);
  const id = useId();
  const valueId = `${id}-value`;
  const current = props.bind ? props.bind.value : props.value;
  const chosen = items.find(option => option.value === current);
  const set = (value: string | null) => {
    if (props.bind) props.bind.set(value);
    props.onChange?.(value);
  };
  const choose = (value: string | null) => { set(value); leave(); };
  // The sheet's search lives inside it and is forgotten when it closes; an app matching on its own hears that.
  const queried = useRef(false);
  const leave = () => {
    open.set(false);
    if (queried.current) { queried.current = false; onQueryChange?.(''); }
    onBlur?.();
  };
  // The sheet's trigger is a button, so the clear button lies over it, in the lane its value keeps free.
  const dock = useClearDock(20);
  const own = useElement();
  const field = props.ref ?? own;
  const withClear = (trigger: Child) => !hasClear ? trigger : (
    <view className={r.clear.wrap}>
      {trigger}
      {current !== null && !disabled && (
        <view className={cx(r.clear.dock, !dock && r.clear.dockEnd.chevron)} style={dock}>
          <ClearButton label={label} clearLabel={clearLabel} onClear={() => choose(null)} field={field} testId={testId} className={r.clear.base} iconClassName={r.clear.icon} />
        </view>
      )}
    </view>
  );
  return (
    <Field
      label={label}
      labelHidden={labelHidden}
      description={description}
      status={status}
      required={required}
      hasRequiredMark={hasRequiredMark}
      optionalLabel={optionalLabel}
      info={info}
      disabled={disabled}
      disabledMessage={disabledMessage}
      size={size}
      className={className}
    >
      {control => (!isSheet ? (
        <ComboboxTypeahead
          field={props.ref}
          control={control}
          data={dataOf(props)}
          label={label}
          items={items}
          current={current}
          size={size}
          statusType={status?.type}
          disabled={disabled}
          placeholder={placeholder}
          noMatchesLabel={noMatchesLabel}
          moreLabel={moreLabel}
          onQueryChange={onQueryChange}
          loading={loading}
          testId={testId}
          hasClear={hasClear}
          clearLabel={clearLabel}
          // Focus stays in the editor on a pick; its own blur is the one onBlur.
          onChange={set}
          onBlur={onBlur}
        />
      ) : (
        <>
          {withClear(
            <button
              onClick={() => open.set(true)}
              aria-label={control['aria-label']}
              // The chosen option is read after the name, as a field's value is, then the help text.
              aria-describedby={control['aria-describedby'] ? `${valueId} ${control['aria-describedby']}` : valueId}
              aria-expanded={open.value}
              disabled={control.disabled}
              ref={field}
              data-testid={testId} {...dataOf(props)}
              className={cx(r.trigger.base, r.trigger.size[size], r.trigger.pressable, status && r.trigger.status[status.type])}
            >
              <text id={valueId} className={cx(chosen ? r.value.base : r.value.placeholder, r.value.size[size], disabled && r.value.disabled, hasClear && r.clear.lane)}>
                {chosen?.label ?? placeholder ?? ''}
              </text>
              <Glyph name="chevron-down" weight={chevronWeight} side={20} className={cx(r.chevron.base, disabled && r.chevron.disabled)} />
            </button>
          )}
          <dialog
            open={open.value}
            onOpenChange={leave}
            closedBy="any"
            aria-label={label}
            data-testid={testId && `${testId}-panel`}
            className={r.sheet.base}
          >
            <view aria-hidden className={r.grabber.base} />
            <view className={r.header.base}>
              <text role="heading" aria-level={2} className={r.title.base}>{label}</text>
              {hasCloseButton && (
                <button aria-label={closeLabel} onClick={leave} data-testid={testId && `${testId}-close`} className={r.close.base}>
                  <Glyph name="close" className={r.close.icon} />
                </button>
              )}
            </view>
            <ComboboxPanel
              label={label}
              items={items}
              current={current}
              size={size}
              searchLabel={searchLabel}
              searchPlaceholder={searchPlaceholder}
              noMatchesLabel={noMatchesLabel}
              moreLabel={moreLabel}
              onQueryChange={onQueryChange && (text => { queried.current = text !== ''; onQueryChange(text); })}
              loading={loading}
              listClass={r.list.sheet}
              testId={testId}
              onSelect={choose}
            />
          </dialog>
        </>
      ))}
    </Field>
  );
}
