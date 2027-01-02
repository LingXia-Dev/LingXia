import { cx, useLocal, type Child } from '@lingxia/view';
import { Glyph } from '../internal/Glyph';
import { liuliText } from '../i18n/text';
import { metadataListRecipe as r } from './MetadataList.recipe';
import { dataOf } from '../internal/data';
import { dataDirection } from '../internal/direction';

export type MetadataListLayout = 'rows' | 'stacked';

export interface MetadataItem {
  /** Identifies the pair; its value carries the test id `<testid>-<id>`. */
  id: string;
  /** What the value is: "Owner", "Created". */
  label: string;
  /**
   * The value. Text is read with its label as one phrase, "Owner: Ana Lima"; anything else (a Badge,
   * an Avatar with a name) is read as itself after the label. Text lies on the page's side whatever its
   * language; anything else keeps its own side.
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
  /** Shows this many pairs and a "Show all" for the rest; never hides a single pair. Unset shows all. */
  maxItems?: number;
  className?: string;
  'data-testid'?: string;
}

/** What is known about one thing, as labels and their values. */
export function MetadataList({ label, items, layout = 'rows', columns = 2, maxItems, className, 'data-testid': testId, ...attributes }: MetadataListProps) {
  const open = useLocal(false);
  // Hiding one pair saves no room: the button would take its line.
  const isFoldable = maxItems !== undefined && items.length > maxItems + 1;
  const shown = isFoldable && !open.value ? items.slice(0, maxItems) : items;
  const list = (
    <view role="list" aria-label={label} data-testid={testId} {...dataOf(attributes)} className={cx(r.root.layout[layout], layout === 'stacked' && r.root.columns[columns], className)}>
      {shown.map(item => {
        const id = testId && `${testId}-${item.id}`;
        // Text reads as one pair, "Owner: Ana Lima"; a drawn value keeps its own semantics.
        const isText = typeof item.value === 'string' || typeof item.value === 'number';
        return (
          <view key={item.id} role="listitem" aria-label={isText ? `${item.label}: ${item.value}` : undefined} className={r.item.layout[layout]}>
            <text aria-hidden={isText} className={cx(r.label.base, r.label.layout[layout])}>{item.label}</text>
            {isText
              ? <text aria-hidden dir={dataDirection(String(item.value))} data-testid={id} className={cx(r.value.base, r.value.layout[layout])}>{item.value}</text>
              : <view data-testid={id} className={r.content.layout[layout]}>{item.value}</view>}
          </view>
        );
      })}
    </view>
  );
  if (!isFoldable) return list;
  return (
    <view className={r.fold.base}>
      {list}
      <button
        aria-expanded={open.value}
        onClick={() => open.set(!open.value)}
        data-testid={testId && `${testId}-more`}
        className={r.more.base}
      >
        <text className={r.moreLabel.base}>{open.value ? liuliText('@liuli.showFewer') : liuliText('@liuli.showAll', { count: items.length })}</text>
        <Glyph name={open.value ? 'chevron-up' : 'chevron-down'} side={16} className={r.moreIcon.base} />
      </button>
    </view>
  );
}
