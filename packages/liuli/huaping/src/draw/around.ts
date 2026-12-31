import { labelIn, nearIn } from '../schema/near.ts';
import type { DrawingElement, FrameElement, TextElement } from '../schema/types.ts';

/** What an element's look depends on besides itself. */
export interface Around {
  /** The frame it stands in, whose opacity it shares. */
  readonly frame?: FrameElement;
  /** Not cut at the frame's edge: arrows and their labels lead out of it. */
  readonly isUncut?: boolean;
  /** An arrow's label, which the line makes room for. */
  readonly label?: TextElement;
}

const isFrame = (element: DrawingElement | undefined): element is FrameElement => element?.type === 'frame' || element?.type === 'magicframe';
const said = (label: TextElement | undefined) => (label?.text.trim() ? label : undefined);

/** What is around an element of `elements`, some of which `over` shows as they are now, with new ones. */
export function aroundOf(elements: readonly DrawingElement[], over: readonly DrawingElement[] = []): (element: DrawingElement) => Around {
  const near = nearIn({ elements });
  const now = new Map(over.map(element => [element.id, element]));
  const nowOn = new Map(over.flatMap(element => (element.type === 'text' && element.containerId && !element.isDeleted ? [[element.containerId, element] as const] : [])));
  const find = (id: string) => {
    const element = now.get(id) ?? near.get(id);
    return element?.isDeleted ? undefined : element;
  };
  const labelOf = (id: string) => {
    const label = labelIn({ elements }, id);
    return said(nowOn.get(id)) ?? (label && !now.has(label.id) ? said(label) : undefined);
  };
  return element => {
    const holder = element.frameId ? find(element.frameId) : undefined;
    const frame = isFrame(holder) ? holder : undefined;
    const label = element.type === 'arrow' || element.type === 'line' ? labelOf(element.id) : undefined;
    const isUncut = element.type === 'arrow' || (element.type === 'text' && element.containerId !== null && find(element.containerId)?.type === 'arrow');
    return { ...(frame ? { frame, ...(isUncut ? { isUncut } : {}) } : {}), ...(label ? { label } : {}) };
  };
}
