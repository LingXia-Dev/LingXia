import { cx, type Child } from '@lingxia/view';
import { metadataListRecipe as r } from './MetadataList.recipe';
import { dataOf } from '../internal/data';
import { dataDirection } from '../internal/direction';

export type MetadataListLayout = 'rows' | 'stacked';

export interface MetadataItem {
  /** Identifies the pair; its value carries the test id `<id>-<key>`. */
  key: string;
  /** What the value is: "Owner", "Created". */
  label: string;
  /**
   * The value. Text is read with its label as one phrase, "Owner: Ana Lima"; anything else (a Badge,
   * an Avatar with a name) is read as itself after the label.
   */
  value: Child;
}

export interface MetadataListProps {
  /** Names the list for assistive tech: "Details". */
  label: string;
  items: readonly MetadataItem[];
  /** `rows` puts each label beside its value; `stacked` puts it above, in `columns`. @default 'rows' */
  layout?: MetadataListLayout;
  /** With `stacked`: how many pairs share a line. @default 2 */
  columns?: 1 | 2 | 3;
  className?: string;
  'data-testid'?: string;
}

/** What is known about one thing, as labels and their values. */
export function MetadataList({ label, items, layout = 'rows', columns = 2, className, 'data-testid': testId, ...attributes }: MetadataListProps) {
  return (
    <view role="list" aria-label={label} data-testid={testId} {...dataOf(attributes)} className={cx(r.root.layout[layout], layout === 'stacked' && r.root.columns[columns], className)}>
      {items.map(item => {
        const id = testId && `${testId}-${item.key}`;
        // Text reads as one pair, "Owner: Ana Lima"; a drawn value keeps its own semantics.
        const isText = typeof item.value === 'string' || typeof item.value === 'number';
        return (
          <view key={item.key} role="listitem" aria-label={isText ? `${item.label}: ${item.value}` : undefined} className={r.item.layout[layout]}>
            <text aria-hidden={isText} className={cx(r.label.base, r.label.layout[layout])}>{item.label}</text>
            {isText
              ? <text aria-hidden dir={dataDirection(String(item.value))} data-testid={id} className={cx(r.value.base, r.value.layout[layout])}>{item.value}</text>
              : <view data-testid={id} className={r.content.layout[layout]}>{item.value}</view>}
          </view>
        );
      })}
    </view>
  );
}
