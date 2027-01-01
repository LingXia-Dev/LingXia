import type { Child } from '@lingxia/view';
import { ButtonGroup } from '@liulidesign/core/ButtonGroup';
import { IconButton } from '@liulidesign/core/IconButton';
import { Menu, type MenuEntry } from '@liulidesign/core/Menu';
import { Popover } from '@liulidesign/core/Popover';
import { ToggleButton } from '@liulidesign/core/ToggleButton';
import { Tooltip } from '@liulidesign/core/Tooltip';
import type { Tool } from '../edit/act';
import { huapingText } from '../i18n/text';
import { type BoardActions, boardMenu } from './boardMenu';
import { huapingEditorRecipe as r } from './HuapingEditor.recipe';
import { shelfIcon, toolIcons } from './icons';
import { letterOf } from './keys';

/** In the order of their digit keys, 1 to 9 and 0; the last ones have only a letter. */
export const tools: readonly Tool[] = ['select', 'rectangle', 'diamond', 'ellipse', 'arrow', 'line', 'pen', 'text', 'stickynote', 'eraser', 'frame', 'hand', 'laser'];
const DIGITS = '1234567890';

/** The digit that picks a tool: its place among those offered. */
export const digitOf = (offered: readonly Tool[], tool: Tool): string | undefined => DIGITS[offered.indexOf(tool)];

/** Tools of one kind stand together. */
const KINDS: readonly (readonly Tool[])[] = [['select'], ['rectangle', 'diamond', 'ellipse', 'arrow', 'line'], ['pen', 'text', 'stickynote'], ['eraser', 'frame', 'hand', 'laser']];
const kindOf = (tool: Tool) => KINDS.findIndex(kind => kind.includes(tool));

export const nameOf = (tool: Tool | 'image') => huapingText('@huaping.tool', { tool });

/** Something that is on or off beside the tools. */
export interface Option {
  readonly value: boolean;
  readonly onChange: (value: boolean) => void;
}

export interface ToolBarProps {
  readonly tool: Tool;
  readonly offered: readonly Tool[];
  readonly onTool: (tool: Tool) => void;
  /** Without it the app offers no pictures. */
  readonly onImage?: () => void;
  /** Opens My shapes when the board can keep shapes. */
  readonly onShelf?: () => void;
  /** Whether a tool stays after it made something. */
  readonly keep: Option;
  /** Whether a finger draws; there once a pen has drawn, which otherwise leaves fingers to move the paper. */
  readonly finger?: Option;
  readonly testId?: string;
}

export interface WideToolBarProps extends ToolBarProps {
  /** Which way its hints and its menu open. */
  readonly placement: 'top' | 'bottom';
  readonly hasDigits: boolean;
  /** For fingers: what can be done with the board, behind More with the options. A pointer has the board's own menu. */
  readonly board?: BoardActions;
  readonly boardId?: string;
  /** The frame and the hand go behind More too, where the laser is for fingers at any width. */
  readonly isTight: boolean;
}

/** Every tool in a row, for a board with the room. */
export function ToolBar({ tool, offered, onTool, onImage, onShelf, keep, finger, placement, hasDigits, board, boardId, isTight, testId }: WideToolBarProps) {
  const behind: readonly Tool[] = board ? offered.filter(each => each === 'laser' || (isTight && (each === 'frame' || each === 'hand'))) : [];
  const shown = offered.filter(each => !behind.includes(each));
  const own = behind.includes(tool) ? tool : undefined;
  // The row then fits, and nothing is cut at its end; the shapes kept are among the rows of the board.
  const hasRoom = !board || !isTight;
  const more = huapingText('@huaping.more');
  return (
    <view className={r.tools.base} data-testid={testId}>
      <scroll className={r.tools.scroll}>
        <view className={r.tools.row}>
          <ButtonGroup label={huapingText('@huaping.tools')} variant="ghost" className={r.tools.group}>
            {shown.flatMap((each, i) => {
              const digit = digitOf(offered, each);
              return [
                i > 0 && kindOf(each) !== kindOf(shown[i - 1]) && <view key={`${each}-divider`} aria-hidden className={r.tool.divider} />,
                <view key={each} className={r.tool.base}>
                  <Tooltip content={[nameOf(each), [digit, letterOf(each)].filter(Boolean).join(' / ')].filter(Boolean).join(' · ')} placement={placement}>
                    <ToggleButton keepFocus label={nameOf(each)} icon={toolIcons[each]} labelHidden variant="ghost" value={tool === each} onChange={() => onTool(each)} data-testid={testId && `${testId}-${each}`} />
                  </Tooltip>
                  {hasDigits && digit && <text aria-hidden className={r.tool.digit}>{digit}</text>}
                </view>,
              ];
            })}
            {hasRoom && onImage && <IconButton key="image" label={nameOf('image')} icon={toolIcons.image} onClick={onImage} data-testid={testId && `${testId}-image`} />}
            {hasRoom && onShelf && <IconButton key="shelf" label={huapingText('@huaping.myShapes')} icon={shelfIcon} onClick={onShelf} data-testid={testId && `${testId}-my-shapes`} />}
            {!board && <view key="options" aria-hidden className={r.tool.divider} />}
            {!board && <Toggle key="keep" placement={placement} name="keepTool" icon="lock" option={keep} testId={testId && `${testId}-keep`} />}
            {!board && finger && <Toggle key="finger" placement={placement} name="fingerDraws" icon="click" option={finger} testId={testId && `${testId}-finger`} />}
          </ButtonGroup>
        </view>
      </scroll>
      {board && (
        <view className={r.tools.more}>
          <view aria-hidden className={r.tool.divider} />
          <Menu label={more} items={[...toolRows(behind, onTool, testId), ...(hasRoom ? [] : imageRow(onImage, testId)), ...(behind.length ? [{ type: 'divider' } as const] : []), ...boardMenu(board, boardId), ...optionsOf(keep, finger, testId)]} placement={placement} alignment="end">
            <IconButton keepFocus label={own ? `${more}: ${nameOf(own)}` : more} icon={own ? toolIcons[own] : 'more'} variant={own ? 'secondary' : 'ghost'} data-testid={testId && `${testId}-more`} />
          </Menu>
        </view>
      )}
    </view>
  );
}

function Toggle({ name, icon, option, placement, testId }: { placement: 'top' | 'bottom'; name: 'keepTool' | 'fingerDraws'; icon: 'lock' | 'click'; option: Option; testId?: string }) {
  const label = huapingText(`@huaping.${name}`);
  return (
    <Tooltip content={label} placement={placement}>
      <ToggleButton keepFocus label={label} icon={icon} labelHidden variant="ghost" value={option.value} onChange={option.onChange} data-testid={testId} />
    </Tooltip>
  );
}

const toolRows = (list: readonly Tool[], onTool: (tool: Tool) => void, testId: string | undefined): MenuEntry[] =>
  list.map(each => ({ id: each, label: nameOf(each), icon: toolIcons[each], onClick: () => onTool(each), ...(testId ? { 'data-testid': `${testId}-${each}` } : {}) }));

const imageRow = (onImage: (() => void) | undefined, testId: string | undefined): MenuEntry[] =>
  onImage ? [{ id: 'image', label: nameOf('image'), icon: toolIcons.image, onClick: onImage, ...(testId ? { 'data-testid': `${testId}-image` } : {}) }] : [];

const optionsOf = (keep: Option, finger: Option | undefined, testId: string | undefined): MenuEntry[] => [
  { type: 'divider' },
  { type: 'checkbox', id: 'keep', label: huapingText('@huaping.keepTool'), keepOpen: false, ...keep, ...(testId ? { 'data-testid': `${testId}-keep` } : {}) },
  ...(finger ? [{ type: 'checkbox', id: 'finger', label: huapingText('@huaping.fingerDraws'), keepOpen: false, ...finger, ...(testId ? { 'data-testid': `${testId}-finger` } : {}) } as const] : []),
];

const SHAPES: readonly Tool[] = ['rectangle', 'diamond', 'ellipse'];
const LINES: readonly Tool[] = ['arrow', 'line'];
const REST: readonly Tool[] = ['stickynote', 'frame', 'hand', 'laser'];

export interface PhoneToolBarProps extends ToolBarProps {
  /** The style rows, for what is picked or drawn next. */
  readonly panel?: Child;
  /** What can be done with the board itself: a press that is held, which opens its menu, is easily missed. */
  readonly board: BoardActions;
  readonly boardId?: string;
  /** Without it there is no button for the panel either. */
  readonly hasPanel: boolean;
  readonly panelHeight: number;
  /** The panel is about to cover the board above the bar. */
  readonly onPanel: () => void;
  /** The panel has another height: a keyboard came or went. */
  readonly onPanelSize: () => void;
  /** Text goes behind More too, where eight buttons do not fit. */
  readonly isTight: boolean;
  readonly styleTestId?: string;
}

/** One row that fits the narrowest phone: what is drawn most at hand, the rest behind their kind. */
export function PhoneToolBar({ tool, offered, onTool, onImage, keep, finger, board, boardId, panel, hasPanel, panelHeight, onPanel, onPanelSize, isTight, testId, styleTestId }: PhoneToolBarProps) {
  const has = (each: Tool) => offered.includes(each);
  const one = (each: Tool) =>
    has(each) && <ToggleButton key={each} keepFocus label={nameOf(each)} icon={toolIcons[each]} labelHidden variant="ghost" value={tool === each} onChange={() => onTool(each)} data-testid={testId && `${testId}-${each}`} />;
  const several = (id: string, label: string, icon: (typeof toolIcons)[Tool] | 'more', list: readonly Tool[], more: readonly MenuEntry[] = []) => {
    const rows = [...toolRows(list.filter(has), onTool, testId), ...more];
    if (!rows.length) return null;
    const own = list.includes(tool) ? tool : undefined;
    // The button wears the tool in use, so a glance tells it.
    return (
      <Menu key={id} label={label} items={rows} placement="top" alignment="center">
        <IconButton keepFocus label={own ? `${label}: ${nameOf(own)}` : label} icon={own ? toolIcons[own] : icon} variant={own ? 'secondary' : 'ghost'} data-testid={testId && `${testId}-${id}`} />
      </Menu>
    );
  };
  return (
    <view role="group" aria-label={huapingText('@huaping.tools')} className={r.tools.phone} data-testid={testId}>
      {hasPanel && <StyleButton key="style" panel={panel} height={panelHeight} onOpen={onPanel} onSize={onPanelSize} testId={styleTestId} />}
      {one('select')}
      {one('pen')}
      {one('eraser')}
      {several('shapes', huapingText('@huaping.shapes'), toolIcons.rectangle, SHAPES)}
      {several('lines', huapingText('@huaping.lines'), toolIcons.arrow, LINES)}
      {!isTight && one('text')}
      {several('more', huapingText('@huaping.moreTools'), 'more', isTight ? ['text', ...REST] : REST, [...imageRow(onImage, testId), { type: 'divider' }, ...boardMenu(board, boardId), ...optionsOf(keep, finger, testId)])}
    </view>
  );
}

/** The style rows behind a button, where there is no room for a panel of their own. It stays put, so the tools beside it never shift. */
function StyleButton({ panel, height, onOpen, onSize, testId }: { panel?: Child; height: number; onOpen: () => void; onSize: () => void; testId?: string }) {
  const button = <IconButton keepFocus label={huapingText('@huaping.style')} icon="palette" variant="ghost" disabled={!panel} data-testid={testId} />;
  if (!panel) return button;
  return (
    <Popover label={huapingText('@huaping.style')} placement="top" alignment="start" panelClassName={r.style.popover} onOpenChange={isOpen => { if (isOpen) onOpen(); }} content={<scroll className={r.style.scroll} style={{ maxHeight: height }} onLayout={onSize}>{panel}</scroll>}>
      {button}
    </Popover>
  );
}
