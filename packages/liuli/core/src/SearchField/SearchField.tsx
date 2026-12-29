import { cx, useElement, useEnv, useId, useLocal, useTimer, type Local, type Editor, type ElementHandle, type TextChangeEvent } from '@lingxia/view';
import { liuliText } from '../i18n/text';
import { useControlSize } from '../density';
import type { FieldInfo, FieldSize } from '../Field/Field';
import { TextInput } from '../TextInput/TextInput';
import { Button } from '../Button/Button';
import { Field } from '../Field/Field';
import { DateInput } from '../DateInput/DateInput';
import { Icon } from '../Icon/Icon';
import { IconButton } from '../IconButton/IconButton';
import { Menu } from '../Menu/Menu';
import { Popover } from '../Popover/Popover';
import { SegmentedControl } from '../SegmentedControl/SegmentedControl';
import { Select } from '../Select/Select';
import { Token } from '../Token/Token';
import { SpinnerMark } from '../internal/spinner';
import { ClearButton } from '../internal/ClearButton';
import { glyphGrowth, useTextGrowth } from '../internal/Glyph';
import { searchFieldRecipe as r } from './SearchField.recipe';
import { useRepeatedText } from '../internal/editing';
import { useInCluster } from '../internal/cluster';
import { dataOf } from '../internal/data';

// What a native search input holds at its natural width: 20 characters.
const natural = '0'.repeat(20);

export type SearchFieldBinding =
  | {
      /** A text cell (`useLocal('')`) the field reads and writes. */
      bind: Local<string>;
      value?: never;
      onChange?: (value: string) => void;
    }
  | {
      bind?: never;
      /** The search text; pass `onChange` with it. */
      value: string;
      /** Runs with each change of the text. */
      onChange: (value: string) => void;
    };

/** What a field holds, which sets its conditions and how its value is chosen. */
export type SearchFilterKind = 'text' | 'choice' | 'number' | 'date';

/**
 * How a filter compares: text `contains`, `is`, `is-not`; a choice `is`, `is-not`; a number `is`,
 * `greater`, `less`; a date `within` a span of days before today, `after` or `before` a day.
 */
export type SearchFilterOperator = 'contains' | 'is' | 'is-not' | 'greater' | 'less' | 'within' | 'after' | 'before';

/** A field people can filter by. */
export interface SearchFilterField {
  /** Identifies the field in each filter, as its `field`. */
  id: string;
  /** Its name in the menu and in each filter: "Status". */
  label: string;
  kind: SearchFilterKind;
  /** A choice field's values; typed text that matches one offers it as a filter. @default [] */
  options?: readonly { value: string; label: string }[];
  /** The spans in days a date filter offers, before today. @default [7, 30, 90, 365] */
  spans?: readonly number[];
}

/**
 * One filter: a field, how it compares, and the value, as text. A `within` value is a count of days,
 * `after` and `before` a day as `YYYY-MM-DD`; the app turns it into a range in its own time zone.
 */
export interface SearchFilter {
  field: string;
  operator: SearchFilterOperator;
  value: string;
}

/** Fields to filter by, and the filters: a View-local cell, or a value with its change handler. */
export type SearchFilters = {
  /** The fields that can be filtered by, in the order the menu lists them. */
  fields: readonly SearchFilterField[];
} & (
  | {
      /** A View-local cell holding the filters. */
      bind: Local<readonly SearchFilter[]>;
      value?: never;
      onChange?: (filters: readonly SearchFilter[]) => void;
    }
  | {
      bind?: never;
      /** The filters, in the order they were added. */
      value: readonly SearchFilter[];
      onChange: (filters: readonly SearchFilter[]) => void;
    }
);

export type SearchFieldProps = SearchFieldBinding & {
  /** A `useElement()` or `useEditor()` handle on the text field: to focus it, or edit its text, from code, as a Popover's `initialFocus`. */
  ref?: ElementHandle | Editor;
  /** The accessible name: what is searched ("Search notes"), drawn above the field unless `labelHidden`. */
  label: string;
  /** Reads the label without drawing it: a search field at the top of a list is usually named by its place and placeholder alone. @default false */
  labelHidden?: boolean;
  /** A hint shown while empty: "Search notes". */
  placeholder?: string;
  /** Help text under the field, read as its description: what can be searched. */
  description?: string;
  /** An info button after the label that opens a note. */
  info?: FieldInfo;
  /** The clear button's accessible name: "Clear search". The button shows while there is text, or a filter, which it clears too. Defaults to "Clear search" in the page's language. */
  clearLabel?: string;
  /**
   * Narrows by fields as well as text: each filter a token, "Status is Open", added from a menu and
   * edited in a small panel. Typed text that matches a choice offers it as a filter, three to a field.
   */
  filters?: SearchFilters;
  /** What the search found, as the app words it: "12 notes", "No notes match". Announced when it changes. */
  resultsLabel?: string;
  /** Keeps `resultsLabel` for assistive tech only, when the list under the field already shows it. @default false */
  resultsLabelHidden?: boolean;
  /** Shows a spinner in place of the magnifier while a search runs. @default false */
  loading?: boolean;
  /** Runs on the keyboard's search key, or Enter. */
  onSubmit?: (value: string) => void;
  /** Runs once typing pauses for `searchDelayMs`, and at once on submit or clear: the moment to fetch results. Not with `filters`, whose changes come through `onChange`. */
  onSearch?: (value: string) => void;
  /** The pause, in ms, before `onSearch` runs. @default 300 */
  searchDelayMs?: number;
  /** Focus it when it first appears. @default false */
  autoFocus?: boolean;
  /** @default 'md' */
  size?: FieldSize;
  /** @default false */
  disabled?: boolean;
  /** Draws the search capsule in Liquid Glass for floating bars and overlays. @default false */
  glass?: boolean;
  className?: string;
  /**
   * On the editor. With `filters`: the box is `<id>-box`, a filter `<id>-filter-<index>`, the menu button `<id>-add`,
   * a field in it `<id>-field-<field>`, the editor `<id>-editor`, its Apply and Remove `<id>-apply` and `<id>-remove`,
   * the matches `<id>-panel`, a match `<id>-match-<field>-<value>` and a field's More row `<id>-more-<field>`.
   */
  'data-testid'?: string;
};

/** A field for searching what is on the page: a magnifier, the text, a clear button, and a line that says what was found. */
export function SearchField(props: SearchFieldProps) {
  const {
    label, labelHidden = false, placeholder, description, info, clearLabel = liuliText('@liuli.clearSearch'), filters, resultsLabel, resultsLabelHidden = false, loading = false, onSubmit: ownSubmit,
    onSearch, searchDelayMs = 300,
    autoFocus = false, size: ownSize, disabled = false, glass = false, className, 'data-testid': testId,
  } = props;
  const size = useControlSize(ownSize);
  const mark = useTextGrowth(16, glyphGrowth);
  const pause = useTimer();
  // Typing waits for a pause; a submit or a clear searches at once.
  const isRepeated = useRepeatedText(props.bind ? props.bind.value : props.value);
  const change = (value: string, event: TextChangeEvent) => {
    const repeated = isRepeated(value, event);
    props.onChange?.(value);
    if (onSearch && !repeated) pause.after(searchDelayMs, () => onSearch(value));
  };
  const onClear = onSearch && (() => { pause.cancel(); onSearch(''); });
  const onSubmit = onSearch ? (value: string) => { pause.cancel(); onSearch(value); ownSubmit?.(value); } : ownSubmit;
  const spinner = loading ? <SpinnerMark style={mark} className={r.spinner.base} /> : undefined;
  const shared = {
    ref: props.ref,
    label,
    labelHidden,
    description,
    info,
    startIcon: 'search',
    enterKeyHint: 'search',
    placeholder,
    hasClear: true,
    clearLabel,
    loading,
    onSubmit,
    autoFocus,
    size,
    disabled,
    'data-testid': testId, ...dataOf(props),
    ...{ lxSearch: true, lxGlass: glass, lxOnClear: onClear },
  } as const;
  return (
    <view aria-busy={loading || undefined} className={cx(r.root.base, className)}>
      {filters ? <Filtered {...props} filters={filters} size={size} spinner={spinner} clearLabel={clearLabel} />
        : props.bind ? <TextInput {...shared} bind={props.bind} onChange={change} /> : <TextInput {...shared} value={props.value} onChange={change} />}
      <text aria-hidden style={mark && { paddingInlineStart: 21 + mark.width }} className={cx(r.natural.base, r.natural.size[size])}>{natural}</text>
      {/* Always mounted: a status region announces a change, not its first appearance. */}
      <text role="status" data-testid={testId && `${testId}-results`} className={cx(r.results.base, (resultsLabelHidden || resultsLabel === undefined) && r.results.hidden)}>
        {resultsLabel ?? ''}
      </text>
    </view>
  );
}

const operatorWord = {
  contains: '@liuli.filter.contains', is: '@liuli.filter.is', 'is-not': '@liuli.filter.isNot', greater: '@liuli.filter.greater',
  less: '@liuli.filter.less', within: '@liuli.filter.within', after: '@liuli.filter.after', before: '@liuli.filter.before',
} as const satisfies Record<SearchFilterOperator, `@liuli.${string}`>;

const conditions: Record<SearchFilterKind, readonly SearchFilterOperator[]> = {
  text: ['contains', 'is', 'is-not'],
  choice: ['is', 'is-not'],
  number: ['is', 'greater', 'less'],
  date: ['within', 'after', 'before'],
};
const defaultSpans = [7, 30, 90, 365];
// Value-only matches offered for one field before its More row.
const matchesPerField = 3;

interface Editing {
  /** The filter edited, or `-1` for a new one. */
  at: number;
  field: string;
  operator: SearchFilterOperator;
  value: string;
}

type FilteredProps = SearchFieldProps & {
  filters: SearchFilters;
  size: FieldSize;
  spinner: ReturnType<typeof SpinnerMark> | undefined;
  clearLabel: string;
};

/** The filter box: the filters as tokens, then the text taking the rest of the line, then the button that adds a filter. */
function Filtered(props: FilteredProps) {
  const { label, placeholder, description, info, clearLabel, filters: own, loading = false, onSubmit, autoFocus = false, size, spinner, disabled = false, glass = false, labelHidden = false, 'data-testid': testId } = props;
  const { fields } = own;
  const isClustered = useInCluster();
  const { language } = useEnv();
  const baseId = useId();
  const boxId = `${baseId}-box`;
  const editing = useLocal<Editing | null>(null);
  const active = useLocal(-1);
  // Escape hides the matches until the text changes.
  const dismissed = useLocal(false);
  const ownEditor = useElement();
  const editor = props.ref ?? ownEditor;
  const filters = own.bind ? own.bind.value : own.value;
  const set = (next: readonly SearchFilter[]) => { own.bind?.set(next); own.onChange?.(next); };
  const query = props.bind ? props.bind.value : props.value;
  const setQuery = (next: string) => { props.bind?.set(next); props.onChange?.(next); };
  const isRepeated = useRepeatedText(query);
  const typeQuery = (next: string, event: TextChangeEvent) => {
    if (!isRepeated(next, event)) { active.set(-1); dismissed.set(false); }
    setQuery(next);
  };
  const id = (part: string) => (testId === undefined ? undefined : `${testId}-${part}`);
  const fieldOf = (key: string) => fields.find(each => each.id === key);
  const day = new Intl.DateTimeFormat(language, { dateStyle: 'medium', timeZone: 'UTC' });

  const valueText = (field: SearchFilterField, filter: { operator: SearchFilterOperator; value: string }) => {
    if (field.kind === 'choice') return field.options?.find(option => option.value === filter.value)?.label ?? filter.value;
    if (filter.operator === 'within') return liuliText('@liuli.filter.days', { count: Number(filter.value) });
    const match = field.kind === 'date' ? /^(\d{4})-(\d{2})-(\d{2})$/.exec(filter.value) : null;
    return match ? day.format(Date.UTC(Number(match[1]), Number(match[2]) - 1, Number(match[3]))) : filter.value;
  };
  const words = (filter: SearchFilter) => {
    const field = fieldOf(filter.field);
    return field ? liuliText('@liuli.filter.token', { field: field.label, operator: liuliText(operatorWord[filter.operator]), value: valueText(field, filter) }) : filter.value;
  };
  const begin = (field: SearchFilterField) => editing.set({ at: -1, field: field.id, operator: conditions[field.kind][0], value: field.kind === 'date' ? String((field.spans ?? defaultSpans)[0]) : '' });
  const apply = () => {
    const draft = editing.value;
    if (!draft || draft.value.trim() === '') return;
    const filter = { field: draft.field, operator: draft.operator, value: draft.value.trim() };
    set(draft.at < 0 ? [...filters, filter] : filters.map((each, index) => (index === draft.at ? filter : each)));
    editing.set(null);
  };

  // Typed text that names a choice offers "Field is Choice", a few to a field, then a row for the rest.
  const typed = query.trim().toLowerCase();
  const offered = typed === '' || dismissed.value || editing.value !== null ? [] : fields.flatMap(field => {
    if (field.kind !== 'choice') return [];
    const found = (field.options ?? []).filter(option => option.label.toLowerCase().includes(typed)
      && !filters.some(each => each.field === field.id && each.operator === 'is' && each.value === option.value));
    const rows = found.slice(0, matchesPerField).map(option => ({ kind: 'match' as const, field, option }));
    return found.length > matchesPerField ? [...rows, { kind: 'more' as const, field, option: undefined }] : rows;
  });
  const choose = (row: (typeof offered)[number]) => {
    active.set(-1);
    if (row.kind === 'more') {
      editing.set({ at: -1, field: row.field.id, operator: 'is', value: '' });
      return;
    }
    set([...filters, { field: row.field.id, operator: 'is', value: row.option.value }]);
    setQuery('');
  };
  const at = active.value >= 0 && active.value < offered.length ? active.value : -1;
  const rowId = (index: number) => `${baseId}-match-${index}`;
  const listId = `${baseId}-match-list`;

  const draft = editing.value;
  const field = draft && fieldOf(draft.field);
  const change = (next: Partial<Editing>) => draft && editing.set({ ...draft, ...next });
  const valueInput = () => {
    if (!draft || !field) return null;
    const named = { label: field.label, labelHidden: true, value: draft.value, onChange: (value: string) => change({ value }) };
    // A choice or a day is `null` until picked; the draft keeps `''`.
    const picked = { ...named, value: draft.value === '' ? null : draft.value, onChange: (value: string | null) => change({ value: value ?? '' }) };
    if (field.kind === 'choice') return <Select {...picked} items={field.options ?? []} placeholder={field.label} data-testid={id('value')} />;
    if (field.kind === 'date' && draft.operator === 'within') {
      return <SegmentedControl label={field.label} value={draft.value} onChange={value => change({ value })} size="sm" data-testid={id('value')}
        items={(field.spans ?? defaultSpans).map(span => ({ value: String(span), label: liuliText('@liuli.filter.days', { count: span }) }))} />;
    }
    if (field.kind === 'date') return <DateInput {...picked} data-testid={id('value')} />;
    return <TextInput {...named} type={field.kind === 'number' ? 'number' : 'text'} inputMode={field.kind === 'number' ? 'decimal' : undefined} onSubmit={apply} data-testid={id('value')} />;
  };
  const switchTo = (operator: string) => {
    if (!draft || !field) return;
    // A date's span and its day are different values: the other kind starts empty, or at the first span.
    const isSpan = (each: string) => each === 'within';
    const value = isSpan(operator) === isSpan(draft.operator) ? draft.value : isSpan(operator) ? String((field.spans ?? defaultSpans)[0]) : '';
    change({ operator: operator as SearchFilterOperator, value });
  };
  const hasSomething = query !== '' || filters.length > 0;

  return (
    <>
      <Field label={label} labelHidden={labelHidden} description={description} info={info} disabled={disabled} size={size}>
        {control => (
      <view id={boxId} role="group" aria-label={control['aria-label']} aria-describedby={control['aria-describedby']} data-testid={id('box')} className={cx(r.box.base, glass && r.box.glass, isClustered && r.box.clustered, r.box.size[size], disabled && r.box.disabled)}>
        {spinner ?? <Icon name="search" size="sm" className={r.icon.base} />}
        <view className={r.entries.base}>
          {filters.map((filter, index) => (
            <Token
              key={`${filter.field}-${index}`}
              label={words(filter)}
              size="sm"
              disabled={disabled}
              onClick={() => editing.set({ at: index, ...filter })}
              removeLabel={liuliText('@liuli.removeNamed', { name: words(filter) })}
              onRemove={() => set(filters.filter((_, other) => other !== index))}
              data-testid={id(`filter-${index}`)}
            />
          ))}
          <input
            ref={editor}
            type="search"
            // Naming the list keeps focus and the phone keyboard in the editor when a match is tapped.
            role="combobox"
            aria-controls={listId}
            aria-expanded={offered.length > 0}
            aria-label={label}
            aria-busy={loading || undefined}
            aria-activedescendant={at >= 0 ? rowId(at) : undefined}
            value={query}
            placeholder={filters.length === 0 ? placeholder : undefined}
            enterKeyHint="search"
            autoFocus={autoFocus || undefined}
            disabled={disabled}
            onChange={typeQuery}
            onSubmit={() => onSubmit?.(query)}
            keys={{
              ArrowDown: event => { if (offered.length === 0) return; event.preventDefault(); active.set((at + 1) % offered.length); },
              ArrowUp: event => { if (offered.length === 0) return; event.preventDefault(); active.set(at <= 0 ? offered.length - 1 : at - 1); },
              Enter: event => { if (at < 0) return; event.preventDefault(); choose(offered[at]); },
              Escape: event => { if (offered.length === 0) return; event.preventDefault(); dismissed.set(true); },
              // With nothing typed, Backspace takes the last filter back.
              Backspace: event => {
                if (query !== '' || filters.length === 0) return;
                event.preventDefault();
                set(filters.slice(0, -1));
              },
            }}
            data-testid={testId} {...dataOf(props)}
            className={r.editor.base}
          />
        </view>
        {hasSomething && !disabled && (
          <ClearButton label={label} clearLabel={clearLabel} onClear={() => { setQuery(''); set([]); }} field={editor} testId={testId} className={r.clear.base} iconClassName={r.clear.icon} />
        )}
        <Menu label={liuliText('@liuli.filter.add')} items={fields.map(each => ({ id: each.id, label: each.label, onClick: () => begin(each), 'data-testid': id(`field-${each.id}`) }))}>
          <IconButton icon="filter" label={liuliText('@liuli.filter.add')} size="sm" disabled={disabled} data-testid={id('add')} />
        </Menu>
      </view>
        )}
      </Field>
      {/* A manual popover takes no focus, so the text keeps the keys while the matches show. */}
      <popover id={`${baseId}-matches`} mode="manual" anchor={boxId} open={offered.length > 0} onOpenChange={open => { if (!open) active.set(-1); }} data-testid={id('panel')} className={r.matches.base}>
        <view id={listId} role="listbox" aria-label={liuliText('@liuli.filter.matches')} className={r.matches.list}>
          {offered.map((row, index) => (
            <button
              key={row.kind === 'match' ? `${row.field.id}-${row.option.value}` : `${row.field.id}-more`}
              id={rowId(index)}
              role="option"
              aria-selected={index === at}
              onClick={() => choose(row)}
              data-testid={row.kind === 'match' ? id(`match-${row.field.id}-${row.option.value}`) : id(`more-${row.field.id}`)}
              className={cx(r.match.base, index === at && r.match.active)}
            >
              <text className={r.match.label}>
                {row.kind === 'match'
                  ? liuliText('@liuli.filter.token', { field: row.field.label, operator: liuliText('@liuli.filter.is'), value: row.option.label })
                  : liuliText('@liuli.filter.more', { field: row.field.label })}
              </text>
            </button>
          ))}
        </view>
      </popover>
      <Popover
        anchor={boxId}
        open={draft !== null}
        onOpenChange={open => { if (!open) editing.set(null); }}
        {...(field ? { title: field.label } : { label })}
        modal
        panelClassName={r.panel.width}
        data-testid={id('editor')}
        content={draft && field ? (
          <view className={r.panel.base}>
            <SegmentedControl label={liuliText('@liuli.filter.condition')} value={draft.operator} onChange={switchTo} size="sm" data-testid={id('condition')}
              items={conditions[field.kind].map(operator => ({ value: operator, label: liuliText(operatorWord[operator]) }))} />
            {valueInput()}
            <view className={r.actions.base}>
              {draft.at >= 0 && (
                <Button label={liuliText('@liuli.filter.remove')} variant="ghost" size="sm"
                  onClick={() => { set(filters.filter((_, index) => index !== draft.at)); editing.set(null); }} data-testid={id('remove')} />
              )}
              <Button label={liuliText('@liuli.filter.apply')} variant="primary" size="sm" disabled={draft.value.trim() === ''} onClick={apply} data-testid={id('apply')} />
            </view>
          </view>
        ) : <view />}
      />
    </>
  );
}
