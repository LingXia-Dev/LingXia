import { cx, reveal, type Local } from '@lingxia/view';
import { liuliText } from '../i18n/text';
import { commitChoice } from '../internal/commitChoice';
import { dataOf } from '../internal/data';
import { outlineRecipe as r } from './Outline.recipe';

export type OutlineLevel = 1 | 2 | 3 | 4;
export type OutlineSectionStatus = 'done' | 'current' | 'locked';

export interface OutlineItem {
  /** The heading's element `id` on the page: pressing it scrolls there. */
  readonly id: string;
  readonly level: OutlineLevel;
  /** The heading's words. */
  readonly label: string;
}

/** The heading being read: a View-local cell, or a value with its change handler. */
export type OutlineCurrent =
  | {
      /** A View-local cell holding the heading being read; a press writes it, and the scroll's `onVisibleChange` can too. */
      bind: Local<string> | Local<string | null>;
      value?: never;
      onChange?: (id: string) => void;
    }
  | {
      bind?: never;
      /** The heading being read, tinted: the `current` of the scroll's `onVisibleChange`. `null` while none is. @default null */
      value?: string | null;
      /** Runs with a pressed heading's id, after it is scrolled into view. */
      onChange?: (id: string) => void;
    };

export type OutlineProps = OutlineCurrent & {
  /** The page's headings, in order. */
  items: readonly OutlineItem[];
  /** Each section's progress by heading id: `done`, `current` or `locked`, shown at the row's end. */
  status?: Readonly<Record<string, OutlineSectionStatus>>;
  /** The outline's heading and accessible name. Defaults to "Contents" in the page's language. */
  title?: string;
  /** Hides the drawn title, for a sheet or popover that already shows one; it stays the accessible name. @default false */
  titleHidden?: boolean;
  className?: string;
  /** On the root; each heading gets `<testid>-<id>`. */
  'data-testid'?: string;
};

const marks: Record<OutlineSectionStatus, string> = { done: '✓', current: '●', locked: '○' };

/** A page's headings as a contents list: pressing one scrolls to it, and the one being read is tinted. */
export function Outline({ items, bind, value: own = null, onChange: ownChange, status, title: ownTitle, titleHidden = false, className, 'data-testid': testId, ...attributes }: OutlineProps) {
  const title = ownTitle ?? liuliText('@liuli.outline.title');
  const value = bind ? bind.value : own;
  const onChange = bind ? (id: string) => commitChoice(bind, id, ownChange) : ownChange;
  if (items.length === 0) return null;
  return (
    <view role="group" aria-label={title} data-testid={testId} {...dataOf(attributes)} className={cx(r.root.base, className)}>
      {!titleHidden && <text className={r.title.base}>{title}</text>}
      {items.map(item => {
        const isActive = value === item.id;
        const state = status?.[item.id];
        const text = item.label || liuliText('@liuli.outline.untitled');
        return (
          <button
            key={item.id}
            aria-label={state ? liuliText('@liuli.outline.status', { heading: text, status: state }) : undefined}
            onClick={() => { reveal(item.id, { block: 'start' }); onChange?.(item.id); }}
            data-testid={testId && `${testId}-${item.id}`}
            className={cx(r.item.base, r.item.level[item.level], isActive ? r.item.active : r.item.idle)}
          >
            <text className={cx(r.itemText.base, isActive ? r.itemText.active : item.level === 1 ? r.itemText.top : r.itemText.nested)}>{text}</text>
            {state && <text aria-hidden className={cx(r.status.base, r.status.tone[state])}>{marks[state]}</text>}
          </button>
        );
      })}
    </view>
  );
}
