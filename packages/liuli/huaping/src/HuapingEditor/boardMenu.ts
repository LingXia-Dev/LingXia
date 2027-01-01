import type { Child } from '@lingxia/view';
import type { IconRef } from '@liulidesign/core/Icon';
import type { MenuEntry } from '@liulidesign/core/Menu';
import type { AlignTo, OrderMove } from '../edit/edit';
import { huapingText } from '../i18n/text';
import { PAPERS } from '../schema/defaults';
import { brushIcon, cropIcon, cutIcon, duplicateIcon, shelfIcon } from './icons';

/** What can be done with what is picked, or with the board when nothing is. A missing one is not offered. */
export interface BoardActions {
  readonly connect?: () => void;
  readonly cut?: () => void;
  readonly editText?: () => void;
  /** For a single picture. */
  readonly crop?: () => void;
  /** The words of a shape become a text of their own, and the other way round. */
  readonly wordsOut?: () => void;
  readonly shapeAround?: () => void;
  readonly wordsIn?: () => void;
  readonly copy?: () => void;
  readonly paste?: () => void;
  readonly duplicate?: () => void;
  /** Gives the look of what is picked to all that is pressed next. */
  readonly brush?: () => void;
  readonly copyStyle?: () => void;
  readonly pasteStyle?: () => void;
  readonly copyWords?: () => void;
  readonly copyPicture?: () => void;
  readonly copySvg?: () => void;
  readonly savePicture?: () => void;
  /** The paper's color. */
  readonly paper?: { readonly color: string; readonly onChange: (color: string) => void };
  /** Whether the grid shows. */
  readonly grid?: { readonly value: boolean; readonly onChange: (value: boolean) => void };
  readonly flip?: (axis: 'x' | 'y') => void;
  readonly align?: (to: AlignTo) => void;
  readonly distribute?: (axis: 'x' | 'y') => void;
  readonly order?: (move: OrderMove) => void;
  readonly group?: () => void;
  readonly ungroup?: () => void;
  readonly frame?: () => void;
  readonly lock?: () => void;
  readonly unlock?: () => void;
  readonly unlockAll?: () => void;
  readonly link?: () => void;
  readonly openLink?: () => void;
  /** The app's own rows. */
  readonly own?: readonly MenuEntry[];
  /** Adds the selection to My shapes or opens My shapes. */
  readonly keepShape?: () => void;
  readonly openShelf?: () => void;
  readonly remove?: () => void;
  readonly selectAll?: () => void;
  /** What is in the frame that is picked. */
  readonly selectInside?: () => void;
  /** All of the kind and colors of what is picked. */
  readonly selectAlike?: () => void;
  readonly find?: () => void;
  readonly fit?: () => void;
  /** Looks for something to do by its name. */
  readonly commands?: () => void;
}

const ALIGNS = ['left', 'center', 'right', 'top', 'middle', 'bottom'] as const;
const MOVES = ['front', 'forward', 'backward', 'back'] as const;
const ORDER_KEYS = { front: 'Shift+]', forward: ']', backward: '[', back: 'Shift+[' } as const;

/** The rows of the board's menu. With `isShort`, only those that have no button beside it; `hint` draws a row's keys. */
export function boardMenu(actions: BoardActions, testId?: string, isShort = false, hint?: (chord: string) => Child): MenuEntry[] {
  const row = (id: Exclude<keyof BoardActions, 'own' | 'paper' | 'grid'>, label: string, { keys, ...more }: { icon?: IconRef; variant?: 'destructive'; keys?: string } = {}): MenuEntry[] => {
    const run = actions[id] as (() => void) | undefined;
    return run ? [{ id, label, onClick: run, ...more, ...(hint && keys ? { endContent: hint(keys) } : {}), ...(testId ? { 'data-testid': `${testId}-${id}` } : {}) }] : [];
  };
  const { align, distribute, order, flip, paper, grid } = actions;
  const sections: MenuEntry[][] = [
    [
      ...row('connect', huapingText('@huaping.connect')),
      ...(isShort ? [] : row('editText', huapingText('@huaping.editText'), { icon: 'text-input', keys: 'Enter' })),
      ...row('wordsOut', huapingText('@huaping.wordsOut')),
      ...row('wordsIn', huapingText('@huaping.wordsIn')),
      ...row('shapeAround', huapingText('@huaping.shapeAround')),
      ...(isShort ? [] : row('crop', huapingText('@huaping.crop'), { icon: cropIcon })),
      ...row('openLink', huapingText('@huaping.openLink'), { icon: 'external-link' }),
      ...row('cut', huapingText('@huaping.cut'), { icon: cutIcon, keys: 'Mod+X' }),
      ...row('copy', huapingText('@huaping.copy'), { icon: 'copy', keys: 'Mod+C' }),
      ...row('paste', huapingText('@huaping.paste'), { keys: 'Mod+V' }),
      ...(isShort ? [] : row('duplicate', huapingText('@huaping.duplicate'), { icon: duplicateIcon, keys: 'Mod+D' })),
      ...row('keepShape', huapingText('@huaping.keepShape')),
      ...row('openShelf', huapingText('@huaping.myShapes'), { icon: shelfIcon }),
      ...row('copyWords', huapingText('@huaping.copyWords')),
      ...row('copyPicture', huapingText('@huaping.copyPicture'), { keys: 'Mod+Shift+P' }),
      ...row('copySvg', huapingText('@huaping.copySvg')),
      ...(paper ? [] : row('savePicture', huapingText('@huaping.savePicture'))),
    ],
    [...row('brush', huapingText('@huaping.brush'), { icon: brushIcon }), ...row('copyStyle', huapingText('@huaping.copyStyle'), { keys: 'Mod+Shift+C' }), ...row('pasteStyle', huapingText('@huaping.pasteStyle'), { keys: 'Mod+Shift+V' })],
    [
      ...(align
        ? [{
            id: 'align', label: huapingText('@huaping.align'), items: [
              ...ALIGNS.map(to => ({ id: to, label: huapingText('@huaping.alignTo', { to }), onClick: () => align(to), ...(hint && (to === 'top' || to === 'bottom') ? { endContent: hint(`Mod+Shift+Arrow${to === 'top' ? 'Up' : 'Down'}`) } : {}), ...(testId ? { 'data-testid': `${testId}-align-${to}` } : {}) })),
              ...(distribute ? [{ type: 'divider' } as const, ...(['x', 'y'] as const).map(axis => ({ id: axis, label: huapingText('@huaping.distribute', { axis }), onClick: () => distribute(axis), ...(testId ? { 'data-testid': `${testId}-distribute-${axis}` } : {}) }))] : []),
            ],
          }]
        : []),
      ...(order ? [{ id: 'order', label: huapingText('@huaping.orderMenu'), items: MOVES.map(move => ({ id: move, label: huapingText('@huaping.order', { move }), onClick: () => order(move), ...(hint ? { endContent: hint(ORDER_KEYS[move]) } : {}), ...(testId ? { 'data-testid': `${testId}-${move}` } : {}) })) }] : []),
      ...(flip ? (['x', 'y'] as const).map(axis => ({ id: `flip-${axis}`, label: huapingText('@huaping.flip', { axis }), onClick: () => flip(axis), ...(hint ? { endContent: hint(axis === 'x' ? 'Shift+H' : 'Shift+V') } : {}), ...(testId ? { 'data-testid': `${testId}-flip-${axis}` } : {}) })) : []),
      ...row('group', huapingText('@huaping.group'), { keys: 'Mod+G' }),
      ...row('ungroup', huapingText('@huaping.ungroup'), { keys: 'Mod+Shift+G' }),
      ...row('frame', huapingText('@huaping.frameAround')),
      ...row('selectInside', huapingText('@huaping.selectInside')),
      ...row('selectAlike', huapingText('@huaping.selectAlike')),
    ],
    [...row('link', huapingText('@huaping.editLink'), { icon: 'link', keys: 'Mod+K' }), ...row('lock', huapingText('@huaping.lock'), { icon: 'lock', keys: 'Mod+Shift+L' }), ...(isShort ? [] : row('unlock', huapingText('@huaping.unlock'), { icon: 'unlock', keys: 'Mod+Shift+L' }))],
    [...row('selectAll', huapingText('@huaping.selectAll'), { keys: 'Mod+A' }), ...row('unlockAll', huapingText('@huaping.unlockAll'), { icon: 'unlock' }), ...row('find', huapingText('@huaping.find'), { icon: 'search', keys: 'Mod+F' }), ...row('fit', huapingText('@huaping.zoomFit'), { keys: 'Mod+1' }), ...(isShort ? [] : row('commands', huapingText('@huaping.commands'), { keys: 'Mod+/' }))],
    paper
      ? [
          { id: 'paper', label: huapingText('@huaping.paper'), items: [{ type: 'radio', label: huapingText('@huaping.paper'), value: paper.color.toLowerCase(), onChange: paper.onChange, options: Object.entries(PAPERS).map(([color, value]) => ({ value, label: huapingText('@huaping.paperColor', { color }), ...(testId ? { 'data-testid': `${testId}-paper-${color}` } : {}) })) }] },
          ...(grid ? [{ type: 'checkbox', id: 'grid', label: huapingText('@huaping.grid'), keepOpen: false, ...grid, ...(testId ? { 'data-testid': `${testId}-grid` } : {}) } as const] : []),
          ...row('savePicture', huapingText('@huaping.savePicture')),
        ]
      : [],
    // An app's row may have the name of one of these.
    (actions.own ?? []).map(entry => ('id' in entry ? { ...entry, id: `own-${entry.id}` } : entry)),
    isShort ? [] : row('remove', huapingText('@huaping.delete'), { icon: 'delete', variant: 'destructive', keys: 'Backspace' }),
  ];
  return sections.filter(section => section.length).flatMap((section, i) => (i ? [{ type: 'divider' } as const, ...section] : section));
}
