import { cx, useEnv, useLocal, type Local } from '@lingxia/view';
import { liuliText } from '../i18n/text';
import { CheckboxList } from '../CheckboxList/CheckboxList';
import { IconButton } from '../IconButton/IconButton';
import { SearchField } from '../SearchField/SearchField';
import { dataOf } from '../internal/data';
import { transferListRecipe as r } from './TransferList.recipe';

export interface TransferListItem {
  /** What `value` and `onChange` carry. */
  value: string;
  label: string;
  /** A second line under the label. */
  description?: string;
  /** Stays on its side, checked or not. @default false */
  disabled?: boolean;
}

export type TransferListBinding =
  | {
      /** A View-local cell holding the chosen values; use it or `value` with `onChange`. */
      bind: Local<readonly string[]>;
      value?: never;
      onChange?: (value: readonly string[]) => void;
    }
  | {
      bind?: never;
      /** The chosen items' values. */
      value: readonly string[];
      /** Runs with the chosen values after a move, in the items' order. */
      onChange: (value: readonly string[]) => void;
    };

export type TransferListProps = TransferListBinding & {
  /** Names the whole for assistive tech: "Team members". */
  label: string;
  /** Every item, chosen or not, in the order both panes list them. */
  items: readonly TransferListItem[];
  /** The pane of items not chosen. Defaults to "Available" in the page's language. */
  sourceLabel?: string;
  /** The pane of chosen items. Defaults to "Chosen" in the page's language. */
  targetLabel?: string;
  /** A search over each pane's labels, for long lists. @default false */
  hasSearch?: boolean;
  /** Disables both panes and the moves. @default false */
  disabled?: boolean;
  className?: string;
  /** On the root; the panes' lists are `<testid>-source` and `<testid>-target` (a box `<testid>-source-<value>`), their searches `-source-search` and `-target-search`, the moves `-add` and `-remove`. */
  'data-testid'?: string;
};

interface PaneProps {
  side: 'source' | 'target';
  title: string;
  items: readonly TransferListItem[];
  ticks: Local<readonly string[]>;
  query: Local<string>;
  hasSearch: boolean;
  disabled: boolean;
  isWide: boolean;
  testId: string | undefined;
}

function Pane({ side, title, items, ticks, query, hasSearch, disabled, isWide, testId }: PaneProps) {
  const needle = query.value.trim().toLowerCase();
  const shown = needle === '' ? items : items.filter(item => item.label.toLowerCase().includes(needle));
  const hidden = ticks.value.filter(value => !shown.some(item => item.value === value));
  const count = ticks.value.length === 0
    ? liuliText('@liuli.transfer.total', { count: items.length })
    : liuliText('@liuli.transfer.checked', { checked: ticks.value.length, total: items.length });
  const id = testId && `${testId}-${side}`;
  return (
    <view className={cx(r.pane.base, isWide && r.pane.wide)}>
      <view className={r.header.base}>
        <text role="heading" aria-level={3} className={r.title.base}>{title}</text>
        <text className={r.count.base} data-testid={id && `${id}-count`}>{count}</text>
      </view>
      {hasSearch && (
        <SearchField
          label={liuliText('@liuli.transfer.search', { list: title })}
          labelHidden
          placeholder={liuliText('@liuli.search')}
          bind={query}
          size="sm"
          disabled={disabled}
          className={r.search.base}
          data-testid={id && `${id}-search`}
        />
      )}
      <scroll className={r.scroll.base}>
        {shown.length === 0 ? (
          <text className={r.empty.base}>{items.length === 0 ? liuliText('@liuli.transfer.empty') : liuliText('@liuli.transfer.noMatch')}</text>
        ) : (
          <CheckboxList
            label={title}
            labelHidden
            items={shown}
            // Checks on items a search hides stay checked; "Select all" reaches only what is shown.
            value={ticks.value.filter(value => !hidden.includes(value))}
            onChange={next => ticks.set([...hidden, ...next])}
            hasSelectAll
            variant="divided"
            size="sm"
            disabled={disabled}
            className={r.list.base}
            data-testid={id}
          />
        )}
      </scroll>
    </view>
  );
}

/**
 * Two panes, what can be chosen and what is chosen: check items in either and move them across. Each
 * pane has its own search and select-all; checks hidden by a search are kept and move too.
 */
export function TransferList(props: TransferListProps) {
  const { label, items, sourceLabel, targetLabel, hasSearch = false, disabled = false, className, 'data-testid': testId } = props;
  const isWide = useEnv().sizeClass === 'regular';
  const chosen = props.bind ? props.bind.value : props.value;
  const sourceChecked = useLocal<readonly string[]>([]);
  const targetChecked = useLocal<readonly string[]>([]);
  const sourceQuery = useLocal('');
  const targetQuery = useLocal('');
  const source = items.filter(item => !chosen.includes(item.value));
  const target = items.filter(item => chosen.includes(item.value));
  // A check on an item that has since moved or gone does not count.
  const movable = (list: readonly TransferListItem[], checked: readonly string[]) => list.filter(item => !item.disabled && checked.includes(item.value)).map(item => item.value);
  const adding = movable(source, sourceChecked.value);
  const removing = movable(target, targetChecked.value);
  const commit = (next: readonly string[]) => {
    const ordered = items.map(item => item.value).filter(value => next.includes(value));
    if (props.bind) props.bind.set(ordered);
    props.onChange?.(ordered);
  };
  const [sourceTitle, targetTitle] = [sourceLabel ?? liuliText('@liuli.transfer.source'), targetLabel ?? liuliText('@liuli.transfer.target')];
  const pane = { hasSearch, disabled, isWide, testId };
  return (
    <view role="group" aria-label={label} className={cx(r.root.base, isWide && r.root.wide, className)} data-testid={testId} {...dataOf(props)}>
      <Pane side="source" title={sourceTitle} items={source} ticks={sourceChecked} query={sourceQuery} {...pane} />
      <view className={cx(r.moves.base, isWide && r.moves.wide)}>
        <IconButton
          label={liuliText('@liuli.transfer.move', { count: adding.length, list: targetTitle })}
          icon={isWide ? 'arrow-end' : 'arrow-down'}
          variant="secondary"
          size="sm"
          disabled={disabled || adding.length === 0}
          onClick={() => { commit([...chosen, ...adding]); sourceChecked.set([]); }}
          data-testid={testId && `${testId}-add`}
        />
        <IconButton
          label={liuliText('@liuli.transfer.move', { count: removing.length, list: sourceTitle })}
          icon={isWide ? 'arrow-start' : 'arrow-up'}
          variant="secondary"
          size="sm"
          disabled={disabled || removing.length === 0}
          onClick={() => { commit(chosen.filter(value => !removing.includes(value))); targetChecked.set([]); }}
          data-testid={testId && `${testId}-remove`}
        />
      </view>
      <Pane side="target" title={targetTitle} items={target} ticks={targetChecked} query={targetQuery} {...pane} />
    </view>
  );
}
