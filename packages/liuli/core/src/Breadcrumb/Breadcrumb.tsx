import { cx, useElement, type LinkTarget } from '@lingxia/view';
import { liuliText } from '../i18n/text';
import type { IconRef } from '../Icon/Icon';
import { Menu, type MenuEntry } from '../Menu/Menu';
import { IconButton } from '../IconButton/IconButton';
import { Glyph } from '../internal/Glyph';
import { breadcrumbRecipe as r } from './Breadcrumb.recipe';
import { dataOf } from '../internal/data';

interface BreadcrumbLevel {
  /** Identifies the level: its test id is `<testid>-<id>`. */
  id: string;
  /** The level's name. */
  label: string;
  /** An icon by name from the set, or a definition, before the label: a home, a drive. Hidden from assistive tech. */
  icon?: IconRef;
  /** Places beside this level to switch to: another project, another branch, as a radio set with the current one checked. A button after the level opens them; folded, the level is a submenu of them. */
  menu?: readonly MenuEntry[];
}

/** A level: opened by `onClick`, or a link to its page with `to`, never both. The last item is where the person is, and takes neither. */
export type BreadcrumbItem = BreadcrumbLevel & (
  | { /** Opens the level. */ onClick?: () => void; to?: never }
  | { /** The level's page: `{ page, params }`, `{ tab }`, `{ back: 1 }`. Read as a link. */ to: LinkTarget; onClick?: never }
);

export interface BreadcrumbProps {
  /** Names the trail for assistive tech: "Breadcrumb", "You are in". */
  label: string;
  /** The levels from the top down; the last is the current page. */
  items: readonly BreadcrumbItem[];
  /** Past this many levels, or once the trail is wider than its room, the middle ones fold into a menu. @default 4 */
  maxItems?: number;
  /** Names the menu that holds the folded levels. Defaults to "More levels", in the page's language. */
  moreLabel?: string;
  className?: string;
  'data-testid'?: string;
}


/** Where a page sits: the levels above it, each a way back up. */
export function Breadcrumb({ label, items, maxItems = 4, moreLabel = liuliText('@liuli.breadcrumb.more'), className, 'data-testid': testId, ...attributes }: BreadcrumbProps) {
  // The whole trail on one line, measured from an unread copy, against the room it has.
  const room = useElement();
  const whole = useElement();
  const isMeasured = items.length > 3 && items.length <= maxItems;
  const isTooWide = isMeasured && room.box !== null && whole.box !== null && whole.box.maxContentWidth > room.box.width + 0.5;
  // Folded, the first level and the last two stay; the rest go into the menu, in order.
  const isFolded = items.length > 3 && (items.length > maxItems || isTooWide);
  const folded = isFolded ? items.slice(1, -2) : [];
  const shown = isFolded ? [items[0], ...items.slice(-2)] : items;
  const level = (item: BreadcrumbItem, isCurrent: boolean) => {
    const id = testId && `${testId}-${item.id}`;
    const icon = item.icon !== undefined && <Glyph name={item.icon} className={r.icon.base} />;
    const name = <text className={cx(r.label.base, r.label.link)}>{item.label}</text>;
    if (!isCurrent && item.to !== undefined) return <button to={item.to} data-testid={id} className={r.link.base}>{icon}{name}</button>;
    if (!isCurrent && item.onClick !== undefined) return <button onClick={item.onClick} data-testid={id} className={r.link.base}>{icon}{name}</button>;
    const text = <text data-testid={id} aria-current={isCurrent ? 'location' : undefined} className={cx(r.label.base, isCurrent ? r.label.current : r.label.plain, !icon && r.label.inset)}>{item.label}</text>;
    return icon ? <view className={r.still.base}>{icon}{text}</view> : text;
  };
  const separator = <Glyph name="chevron-end" className={r.separator.base} />;
  return (
    <view role="list" aria-label={label} ref={room} data-testid={testId} {...dataOf(attributes)} className={cx(r.root.base, className)}>
      {isMeasured && (
        <view aria-hidden ref={whole} data-testid={testId && `${testId}-whole`} className={r.measure.base}>
          {items.map((item, index) => (
            <view key={item.id} className={r.item.base}>
              {index > 0 && separator}
              <view className={r.still.base}>
                {item.icon !== undefined && <Glyph name={item.icon} className={r.icon.base} />}
                <text className={cx(r.label.base, index === items.length - 1 && r.label.current)}>{item.label}</text>
              </view>
              {item.menu !== undefined && <view className={cx(r.switch.base, r.switch.room)} />}
            </view>
          ))}
        </view>
      )}
      {shown.map((item, index) => (
        <view key={item.id} role="listitem" className={r.item.base}>
          {index > 0 && separator}
          {isFolded && index === 1 && (
            <>
              <Menu
                label={moreLabel}
                size="sm"
                items={folded.map(each => ({
                  id: each.id,
                  label: each.label,
                  icon: each.icon,
                  ...(each.menu !== undefined ? { items: each.menu } : each.to !== undefined ? { to: each.to } : { onClick: each.onClick ?? (() => {}), isDisabled: !each.onClick }),
                  'data-testid': testId && `${testId}-${each.id}`,
                }))}
              >
                <IconButton label={moreLabel} icon="more" size="sm" className={r.more.base} data-testid={testId && `${testId}-more`} />
              </Menu>
              {separator}
            </>
          )}
          {level(item, index === shown.length - 1)}
          {item.menu !== undefined && (
            <Menu label={item.label} size="sm" items={item.menu}>
              <IconButton label={liuliText('@liuli.breadcrumb.switch', { label: item.label })} icon="chevron-down" size="sm" className={r.switch.base} data-testid={testId && `${testId}-${item.id}-menu`} />
            </Menu>
          )}
        </view>
      ))}
    </view>
  );
}
