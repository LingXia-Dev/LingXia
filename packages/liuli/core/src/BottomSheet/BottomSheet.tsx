import { cx, useId, useLocal, type Child } from '@lingxia/view';
import type { DialogDismissOn } from '../Dialog/Dialog';
import { liuliText } from '../i18n/text';
import { Glyph } from '../internal/Glyph';
import { warnOnce } from '../internal/warn';
import { LayerContext } from '../internal/layer';
import { bottomSheetRecipe as r } from './BottomSheet.recipe';
import { dataOf } from '../internal/data';
import { Footer, useBodyEdges } from '../internal/footer';

/** `fit` is as tall as its content; `expandable` opens halfway and drags up to nearly full height. */
export type BottomSheetDetents = 'fit' | 'expandable';

export interface BottomSheetProps {
  /** Whether it is shown. A closed sheet renders nothing, so local state inside starts over. */
  isOpen: boolean;
  /** Called with `false` on a close request: Escape, back, the backdrop or a drag off screen per `dismissOn`, the close button. */
  onOpenChange: (isOpen: boolean) => void;
  /** The title, and the sheet's accessible name. */
  label: string;
  /** Keeps `label` as the name without drawing it as a title. @default false */
  isLabelHidden?: boolean;
  /** One or two sentences under the title, read as the sheet's description. */
  description?: string;
  /** The body; it scrolls when the sheet reaches its height. */
  children?: Child;
  /** Beside the title, before the close button: one small control that acts on the whole sheet, such as Refresh. */
  headerAction?: Child;
  /** The footer, typically Buttons, the main action last. */
  actions?: Child;
  /** Shows a close button. Without it Escape, a click or tap outside, Back or a drag closes the sheet, so a mouse and keyboard on a wide window still have a way out. @default false */
  hasCloseButton?: boolean;
  /** Names the close button. Defaults to "Close" in the page's language. */
  closeLabel?: string;
  /** Which requests close it; with `none` it cannot be dragged off either. @default 'any' */
  dismissOn?: DialogDismissOn;
  /** @default 'fit' */
  detents?: BottomSheetDetents;
  /** Where an `expandable` sheet opens: `full` when its working field sits at its bottom (a composer, a form), which `half` would hide. @default 'half' */
  initialDetent?: 'full' | 'half';
  /** Classes for the panel. */
  className?: string;
  'data-testid'?: string;
}

const closedBy = { any: 'any', closeRequest: 'closerequest', none: 'none' } as const satisfies Record<DialogDismissOn, string>;

// Offsets down from where the sheet sits, as a share of its height; the last is off screen.
const points = {
  fit: { stay: [0], leave: [0, '100%'], open: 0 },
  expandable: { stay: [0, '45%'], leave: [0, '45%', '100%'], open: 1 },
} as const;

/**
 * A modal panel on the bottom edge. It follows a drag between its detents, and a drag off screen
 * closes it. Assistive tech reads it as a dialog whose position can be stepped.
 */
export function BottomSheet({
  isOpen,
  onOpenChange,
  label,
  isLabelHidden = false,
  description,
  children,
  actions,
  headerAction,
  hasCloseButton = false,
  closeLabel = liuliText('@liuli.close'),
  dismissOn = 'any',
  detents = 'fit',
  initialDetent = 'half',
  className,
  'data-testid': testId, ...attributes
}: BottomSheetProps) {
  if (!hasCloseButton && dismissOn !== 'any' && actions === undefined) {
    warnOnce(`BottomSheet "${label}" has no way out: no close button, no tap outside, no actions. Set hasCloseButton, or dismissOn="any", or give it an action that closes it.`);
  }
  const bodyEdges = useBodyEdges();
  const descriptionId = `${useId()}-description`;
  const shape = points[detents];
  const opening = detents === 'expandable' && initialDetent === 'full' ? 0 : shape.open;
  const detent = useLocal(`detent-${detents}-${opening}`, opening);
  const close = () => {
    // The next open starts at the opening detent and fresh scroll edges, however this one ended.
    detent.set(opening);
    bodyEdges.reset();
    onOpenChange(false);
  };
  return (
    <dialog
      open={isOpen}
      onClose={close}
      closedBy={closedBy[dismissOn]}
      aria-label={label}
      aria-describedby={description !== undefined ? descriptionId : undefined}
      drag="y"
      dragSnapPoints={dismissOn === 'none' ? shape.stay : shape.leave}
      snapBind={detent}
      data-testid={testId} {...dataOf(attributes)}
      className={cx(r.panel.base, r.panel.detents[detents], className)}
    >
      <view aria-hidden className={r.grabber.base} />
      {(!isLabelHidden || hasCloseButton || headerAction !== undefined) && (
        <view className={cx(r.header.base, isLabelHidden && r.header.bare)}>
          {!isLabelHidden && <text role="heading" headingLevel={2} className={r.title.base}>{label}</text>}
          {headerAction !== undefined && <view className={r.headerAction.base}>{headerAction}</view>}
          {hasCloseButton && (
            <button aria-label={closeLabel} onClick={close} data-testid={testId && `${testId}-close`} className={r.close.base}>
              <Glyph name="close" className={r.closeIcon.base} />
            </button>
          )}
        </view>
      )}
      {description !== undefined && <text id={descriptionId} className={r.description.base}>{description}</text>}
      {children !== undefined && <LayerContext.Provider value="overlay"><scroll className={cx(r.body.base, bodyEdges.className)} onScrollEdge={bodyEdges.onScrollEdge}>{children}</scroll></LayerContext.Provider>}
      {actions !== undefined && <Footer className={r.footer.base}>{actions}</Footer>}
    </dialog>
  );
}
