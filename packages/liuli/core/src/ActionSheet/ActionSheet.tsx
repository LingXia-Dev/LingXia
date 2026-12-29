import { cx, useEnv, useId, useLocal } from '@lingxia/view';
import type { IconRef } from '../Icon/Icon';
import type { MenuItemData, MenuItemVariant } from '../Menu/Menu';
import { FirstLine } from '../internal/firstLine';
import { useBodyEdges, useOpenings } from '../internal/footer';
import { Glyph, useTextGrowth } from '../internal/Glyph';
import { liuliText } from '../i18n/text';
import { actionSheetRecipe as r } from './ActionSheet.recipe';
import { dataOf } from '../internal/data';
import { useFloatingSheet } from '../internal/floatingSheet';

// Where the sheet sits, then off screen, past the gap it keeps under it.
const sheetPoints: readonly (number | `${number}%`)[] = [0, '115%'];

/** One action in the sheet: a Menu's action row, which always runs something and closes the sheet first. */
export type ActionSheetItem = Pick<MenuItemData, 'id' | 'label' | 'icon' | 'variant' | 'disabled' | 'data-testid'> & Required<Pick<MenuItemData, 'onClick'>>;

export interface ActionSheetProps {
  /** Whether it is shown. */
  open: boolean;
  /** Called with `false` on Cancel, Escape, back, a tap outside or a drag off, and when an action is chosen. */
  onOpenChange: (open: boolean) => void;
  /** The title, and the sheet's accessible name: what the actions act on ("This photo"). */
  label: string;
  /** Keeps `label` as the name without drawing it. @default false */
  labelHidden?: boolean;
  /** One or two sentences under the title, read as the sheet's description. */
  description?: string;
  /** The actions, in order. */
  items: readonly ActionSheetItem[];
  /** Names the cancel row. Defaults to "Cancel" in the page's language. */
  cancelLabel?: string;
  'data-testid'?: string;
}

/**
 * A short list of actions about one thing, with Cancel apart from them. On a phone it is a sheet on the bottom
 * edge; on a wide window a small panel in the middle. Escape, back, a tap outside and a drag off all cancel.
 */
export function ActionSheet({
  open,
  onOpenChange,
  label,
  labelHidden = false,
  description,
  items,
  cancelLabel = liuliText('@liuli.cancel'),
  'data-testid': testId, ...attributes
}: ActionSheetProps) {
  const form = useEnv().sizeClass === 'compact' ? 'sheet' : 'floating';
  const hasIcons = items.some(item => item.icon !== undefined);
  const blankIcon = useTextGrowth(hasIcons ? 20 : undefined, 1.5);
  const descriptionId = `${useId()}-description`;
  const edges = useBodyEdges(useOpenings(open));
  // On a phone the sheet sits at its one detent, or leaves by a drag; the next open starts in place.
  const detent = useLocal(0);
  const close = () => {
    detent.set(0);
    onOpenChange(false);
  };
  const row = (key: string, text: string, onClick: () => void, variant: MenuItemVariant, icon: IconRef | undefined, disabled: boolean, id: string | undefined) => (
    <button key={key} disabled={disabled} onClick={onClick} data-testid={id} className={cx(r.item.base, r.item.size[form], r.item.variant[variant])}>
      <view className={r.itemContent.base}>
        {hasIcons && (
          <FirstLine strut={r.itemLabel.type}>
            {icon === undefined ? <view aria-hidden style={blankIcon} className={r.itemIcon.base} /> : <Glyph name={icon} side={20} className={r.itemIcon.base} />}
          </FirstLine>
        )}
        <text className={cx(r.itemLabel.base, r.itemLabel.type)}>{text}</text>
      </view>
    </button>
  );
  const content = (
    <>
      {form === 'sheet' && <view aria-hidden className={r.grabber.base} />}
      {!labelHidden && (
        <view className={cx(r.header.base, description !== undefined && r.header.described)}>
          <text role="heading" aria-level={2} className={r.title.base}>{label}</text>
        </view>
      )}
      {description !== undefined && (
        <scroll className={cx(r.message.base, form === 'sheet' && r.message.sheet, edges.className)} scrollEdgeAction={edges.scrollEdgeAction}>
          <text id={descriptionId} className={cx(r.description.base, labelHidden && r.description.first)}>{description}</text>
        </scroll>
      )}
      <scroll className={cx(r.body.base, form === 'sheet' && r.body.sheet)}>
        <view className={r.actions.base}>
          {items.map((item, index) => row(item.id ?? String(index), item.label, () => { close(); item.onClick(); }, item.variant ?? 'default', item.icon, item.disabled ?? false, item['data-testid']))}
        </view>
      </scroll>
      <view className={r.cancel.base}>
        {row('cancel', cancelLabel, close, 'default', undefined, false, testId && `${testId}-cancel`)}
      </view>
    </>
  );
  const describedBy = description !== undefined ? descriptionId : undefined;
  const inset = useFloatingSheet(form === 'sheet', 12);
  const className = cx(r.panel.base, r.panel[form]);
  // On a phone it follows a drag, and a drag off screen cancels it.
  return form === 'sheet'
    ? (
      <dialog open={open} onOpenChange={close} closedBy="any" aria-label={label} aria-describedby={describedBy}
        drag="y" dragSnapPoints={sheetPoints} snapBind={detent} style={inset} data-testid={testId} {...dataOf(attributes)} className={className}>
        {content}
      </dialog>
    )
    : (
      <dialog open={open} onOpenChange={close} closedBy="any" aria-label={label} aria-describedby={describedBy}
        data-testid={testId} {...dataOf(attributes)} className={className}>
        {content}
      </dialog>
    );
}
