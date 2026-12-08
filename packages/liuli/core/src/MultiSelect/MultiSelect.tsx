import { cx, useLocal, type Local, type ElementHandle } from '@lingxia/view';
import { liuliText } from '../i18n/text';
import { useControlSize } from '../density';
import { Menu, type MenuEntry } from '../Menu/Menu';
import { SearchField } from '../SearchField/SearchField';
import { IconButton } from '../IconButton/IconButton';
import { Field, type FieldOwnProps } from '../Field/Field';
import { Token } from '../Token/Token';
import type { IconRef } from '../Icon/Icon';
import { multiSelectRecipe as r } from './MultiSelect.recipe';
import { dataOf } from '../internal/data';

export interface MultiSelectOption {
  /** What `value` and `onChange` carry. */
  value: string;
  /** The text on the token and in the list. */
  label: string;
  /** A second, quieter line in the list, read as the option's description. */
  description?: string;
  /** An icon by name from the set, or a definition, before the label in the list; hidden from assistive tech. */
  icon?: IconRef;
  /** @default false */
  isDisabled?: boolean;
}

export type MultiSelectBinding =
  | {
      /** A View-local cell holding the chosen values; use it or `value` with `onChange`. */
      bind: Local<readonly string[]>;
      value?: never;
      onChange?: never;
    }
  | {
      bind?: never;
      /** The chosen options' values. */
      value: readonly string[];
      /** Runs with the chosen values, in the options' order. */
      onChange: (value: readonly string[]) => void;
    };

export type MultiSelectProps = FieldOwnProps & MultiSelectBinding & {
  /** A `useElement()` handle on the button that opens the options: to focus it from code, as a Popover's `initialFocus`. */
  ref?: ElementHandle;
  /** The choices, in order. */
  items: readonly MultiSelectOption[];
  /** Shown in the box while nothing is chosen. */
  placeholder?: string;
  /** The name of the button that opens the list: "Add a label". Defaults to "Add" in the page's language. */
  addLabel?: string;
  /** Each token's remove button, named with what it removes: `label => \`Remove ${label}\``. Defaults to "Remove <label>" in the page's language. */
  removeLabel?: (label: string) => string;
  /** A search field over the list that narrows it by label, for a long list. @default false */
  hasSearch?: boolean;
  /** A first row that chooses every option the list shows, or clears them, half-checked while some are chosen. @default false */
  hasSelectAll?: boolean;
  /** Names the row for all. Defaults to "Select all" in the page's language. */
  selectAllLabel?: string;
  /** Past this many tokens the rest are counted, "+3", in place of their tokens. */
  maxTokens?: number;
  className?: string;
  /** On the box; the add button gets `<testid>-add`, each option `<testid>-<value>`. */
  'data-testid'?: string;
};

/** Several choices from a list, shown as tokens in the field, with Field\'s label, help text and status. */
export function MultiSelect(props: MultiSelectProps) {
  const {
    label, isLabelHidden, description, status, isRequired, hasRequiredMark, optionalLabel, info, isDisabled = false, disabledMessage, size: ownSize,
    items, placeholder, addLabel = liuliText('@liuli.add'), removeLabel = (label: string) => liuliText('@liuli.removeNamed', { name: label }), className, 'data-testid': testId,
    hasSearch = false, hasSelectAll = false, selectAllLabel = liuliText('@liuli.selectAll'), maxTokens,
  } = props;
  const query = useLocal('');
  const size = useControlSize(ownSize);
  const chosen = props.bind ? props.bind.value : props.value;
  // Kept in the options' order, whatever order they were chosen in; values no option names
  // (still loading, archived) are kept after them rather than dropped on the next toggle.
  const set = (next: readonly string[]) => {
    const known = new Set(items.map(option => option.value));
    const ordered = [
      ...items.filter(option => next.includes(option.value)).map(option => option.value),
      ...new Set(next.filter(value => !known.has(value))),
    ];
    if (props.bind) props.bind.set(ordered);
    else props.onChange(ordered);
  };
  const toggle = (value: string, isOn: boolean) => set(isOn ? [...chosen, value] : chosen.filter(each => each !== value));
  const picked = items.filter(option => chosen.includes(option.value));
  const shown = maxTokens === undefined ? picked : picked.slice(0, Math.max(0, maxTokens));
  const counted = picked.length - shown.length;
  const needle = query.value.trim().toLocaleLowerCase();
  const listed = needle === '' ? items : items.filter(option => option.label.toLocaleLowerCase().includes(needle));
  // Select all reaches the options listed and open to change; the rest keep what they are.
  const open = listed.filter(option => !option.isDisabled);
  const onCount = open.filter(option => chosen.includes(option.value)).length;
  const isAll = open.length > 0 && onCount === open.length;
  const isNone = listed.length === 0;
  return (
    <Field
      label={label}
      isLabelHidden={isLabelHidden}
      description={description}
      status={status}
      isRequired={isRequired}
      hasRequiredMark={hasRequiredMark}
      optionalLabel={optionalLabel}
      info={info}
      isDisabled={isDisabled}
      disabledMessage={disabledMessage}
      size={size}
      className={className}
    >
      {control => (
        <view
          role="group"
          aria-label={control['aria-label']}
          aria-describedby={control['aria-describedby']}
          data-testid={testId} {...dataOf(props)}
          className={cx(r.box.base, r.box.size[size], status && r.box.status[status.type], isDisabled && r.box.disabled)}
        >
          {shown.map(option => (
            <Token
              key={option.value}
              label={option.label}
              size="sm"
              isDisabled={isDisabled || option.isDisabled}
              removeLabel={removeLabel(option.label)}
              onRemove={() => toggle(option.value, false)}
              data-testid={testId && `${testId}-token-${option.value}`}
            />
          ))}
          {counted > 0 && (
            <text aria-label={liuliText('@liuli.multiSelect.more', { count: counted })} data-testid={testId && `${testId}-more`} className={cx(r.more.base, isDisabled && r.more.disabled)}>
              {`+${counted}`}
            </text>
          )}
          {picked.length === 0 && placeholder !== undefined && <text aria-hidden className={r.placeholder.base}>{placeholder}</text>}
          <Menu
            label={addLabel}
            size="sm"
            alignment="end"
            hasCloseOnSelect={false}
            // A list that closes starts over: the next opening shows every option.
            onOpenChange={next => { if (!next) query.set(''); }}
            items={[
              ...(hasSelectAll && open.length > 0 ? [
                {
                  type: 'checkbox',
                  id: '__all',
                  label: selectAllLabel,
                  value: isAll,
                  isIndeterminate: onCount > 0,
                  onChange: isOn => set(isOn ? [...chosen, ...open.map(option => option.value)] : chosen.filter(value => !open.some(option => option.value === value))),
                  'data-testid': testId && `${testId}-all`,
                },
                { type: 'divider' },
              ] satisfies MenuEntry[] : []),
              ...listed.map((option): MenuEntry => ({
                type: 'checkbox',
                id: option.value,
                label: option.label,
                description: option.description,
                icon: option.icon,
                value: chosen.includes(option.value),
                isDisabled: option.isDisabled,
                onChange: isOn => toggle(option.value, isOn),
                'data-testid': testId && `${testId}-${option.value}`,
              })),
            ]}
            header={hasSearch || isNone ? (
              <>
                {hasSearch && <SearchField bind={query} label={liuliText('@liuli.search')} isLabelHidden placeholder={liuliText('@liuli.search')} size="sm" data-testid={testId && `${testId}-search`} />}
                {isNone && <text role="status" className={r.none.base}>{liuliText('@liuli.noMatches')}</text>}
              </>
            ) : undefined}
          >
            <IconButton ref={props.ref} label={addLabel} icon="add" size="sm" isDisabled={isDisabled} className={r.add.base} data-testid={testId && `${testId}-add`} />
          </Menu>
        </view>
      )}
    </Field>
  );
}
