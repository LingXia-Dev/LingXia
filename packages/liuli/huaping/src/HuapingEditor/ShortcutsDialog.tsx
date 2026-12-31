import type { Child } from '@lingxia/view';
import { Dialog } from '@liulidesign/core/Dialog';
import { Kbd } from '@liulidesign/core/Kbd';
import type { Tool } from '../edit/act';
import type { OrderMove } from '../edit/edit';
import { huapingText } from '../i18n/text';
import { huapingEditorRecipe as r } from './HuapingEditor.recipe';
import { caps, letterOf } from './keys';
import { digitOf, nameOf } from './ToolBar';

const own = (name: string, chord: string) => [huapingText(`@huaping.${name}`), caps(chord)] as const;
/** `others` are keys that do the same another way: the other arrows. */
const more = (name: string, chord: string, ...others: string[]) => [huapingText('@huaping.shortcut', { name }), [...caps(chord), ...others.flatMap(caps)]] as const;

const order = (move: OrderMove, chord: string) => [huapingText('@huaping.order', { move }), caps(chord)] as const;

/** What belongs together stands side by side, two to a line. */
const editing = () => [
  own('undo', 'Mod+Z'), own('redo', 'Mod+Shift+Z'),
  own('cut', 'Mod+X'), own('copy', 'Mod+C'),
  own('paste', 'Mod+V'), own('duplicate', 'Mod+D'),
  own('copyStyle', 'Mod+Shift+C'), own('pasteStyle', 'Mod+Shift+V'),
  own('copyPicture', 'Mod+Shift+P'), own('delete', 'Backspace'),
  more('largerWords', 'Mod+Shift+.'), more('smallerWords', 'Mod+Shift+,'),
  [huapingText('@huaping.flip', { axis: 'x' }), caps('Shift+H')] as const, [huapingText('@huaping.flip', { axis: 'y' }), caps('Shift+V')] as const,
  own('editText', 'Enter'), more('endWords', 'Mod+Enter'),
  more('deselect', 'Escape'), more('linePoints', 'Shift'),
  more('placeShape', 'Enter'), more('shapeBelow', 'Shift+Enter'),
  more('nextShape', 'Tab'), more('previousShape', 'Shift+Tab'),
  own('group', 'Mod+G'), own('ungroup', 'Mod+Shift+G'),
  more('alignTop', 'Mod+Shift+ArrowUp'), more('alignBottom', 'Mod+Shift+ArrowDown'),
  order('forward', ']'), order('backward', '['),
  order('front', 'Shift+]'), order('back', 'Shift+['),
  own('selectAll', 'Mod+A'), own('lock', 'Mod+Shift+L'),
  own('editLink', 'Mod+K'), more('oneOfGroup', 'Mod'),
  more('strokeColor', 'S'), more('fillColor', 'G'),
  more('takeColor', 'I'), more('takeFill', 'Shift+I'),
  more('nudge', 'ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown'), more('dragCopy', 'Alt'),
  more('nudgeFar', 'Shift+ArrowUp', 'ArrowDown'),
  more('straight', 'Shift'), more('free', 'Mod'),
  more('zoomIn', '+'), more('zoomOut', '-'),
  more('actual', 'Mod+0'), more('fit', 'Mod+1'),
  more('toSelection', 'Mod+2'), own('find', 'Mod+F'),
  own('grid', '#'), own('save', 'Mod+S'),
  own('commands', 'Mod+/'), more('shortcuts', '?'),
];

function Group({ title, children }: { title: string; children: Child }) {
  return (
    <view role="group" aria-label={title} className={r.shortcuts.group}>
      <text role="heading" aria-level={3} className={r.shortcuts.title}>{title}</text>
      <view className={r.shortcuts.rows}>{children}</view>
    </view>
  );
}

/** One or two ways to do the same, each a chord. */
function Row({ label, ways }: { label: string; ways: readonly (readonly string[])[] }) {
  return (
    <view className={r.shortcuts.row}>
      <text className={r.shortcuts.label}>{label}</text>
      <view className={r.shortcuts.keys}>
        {ways.flatMap((keys, i) => [i > 0 && <text key={`or-${i}`} className={r.shortcuts.or}>{huapingText('@huaping.or')}</text>, <Kbd key={keys.join('+')} keys={keys} label={keys.join(' ')} />])}
      </view>
    </view>
  );
}

/** Every key the board takes. */
export function ShortcutsDialog({ offered, onOpenChange, testId }: { offered: readonly Tool[]; onOpenChange: (open: boolean) => void; testId?: string }) {
  return (
    <Dialog open onOpenChange={onOpenChange} size="lg" label={huapingText('@huaping.shortcuts')} data-testid={testId}>
      <view className={r.shortcuts.base}>
        <Group title={huapingText('@huaping.tools')}>
          {offered.map(tool => <Row key={tool} label={nameOf(tool)} ways={[digitOf(offered, tool), letterOf(tool)].flatMap(key => (key ? [[key]] : []))} />)}
          <Row key="keep" label={huapingText('@huaping.shortcut', { name: 'keepTool' })} ways={[['Q']]} />
          <Row key="space" label={huapingText('@huaping.shortcut', { name: 'hand' })} ways={[['Space']]} />
        </Group>
        <Group title={huapingText('@huaping.editing')}>
          {editing().map(([label, keys]) => <Row key={label} label={label} ways={[keys]} />)}
        </Group>
      </view>
    </Dialog>
  );
}
