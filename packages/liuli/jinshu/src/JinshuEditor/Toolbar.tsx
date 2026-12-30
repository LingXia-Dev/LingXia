/** The editor's tools: the pill at the foot, and the bar beside selected words. */
import { cx, reveal, useAbortSignal, useElement, useLocal, useRef, type ElementHandle, type JSX, type KeyCommandName, type Local } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Dialog } from '@liulidesign/core/Dialog';
import { Icon } from '@liulidesign/core/Icon';
import { IconButton, type IconButtonProps } from '@liulidesign/core/IconButton';
import { Menu, type MenuEntry } from '@liulidesign/core/Menu';
import { Popover } from '@liulidesign/core/Popover';
import { ToggleButton } from '@liulidesign/core/ToggleButton';
import { Tooltip } from '@liulidesign/core/Tooltip';
import { newBlockId } from '../schema/helpers';
import { formatAllows } from '../schema/profile';
import type { JinshuBlock, JinshuFormat } from '../schema/types';
import { MathFormulaView } from '../internal/MathView';
import { nameOf } from '../internal/names';
import { pasteWords } from '../internal/textTools';
import { jinshuText } from '../i18n/text';
import { BlockMenu, type EditorContext } from './BlockEditors';
import { LinkPanel, type LinkPanelProps } from './LinkPanel';
import { SLASH_ITEMS, TypeMarkView, blockOfKind, blockTypeLabel, type SlashChoice, type TypeMark } from './kinds';
import { bareLatex } from './fields';
import { withKeys } from './words';
import type { LinkTarget, ShorthandMark } from './inlineMarkdown';
import { jinshuEditorRecipe as e } from './JinshuEditor.recipe';

/** The open link panel: what it opened on, and whether it hangs from the pill's button or the one beside the selection. */
export interface LinkAt {
  readonly place: 'toolbar' | 'bubble';
  readonly target: LinkTarget;
}

export interface TableSize {
  readonly rows: number;
  readonly columns: number;
}

/** The editor as its tools reach it: one object that lasts across renders, so typing renders none of them. */
export interface ToolbarContext {
  readonly fieldId: string;
  /** The editor's test id, under which the tools' own hang. */
  readonly testId?: string;
  readonly format: JinshuFormat;
  readonly hasMedia: boolean;
  readonly isCoarse: boolean;
  /** Custom blocks available. */
  readonly customKinds: readonly SlashChoice[];
  /** `1|** *`: whether words are selected in the open field, then the marks on them. */
  readonly marks: Local<string>;
  readonly link: Local<LinkAt | null>;
  readonly math: Local<boolean>;
  readonly linkText: ElementHandle;
  readonly linkAddress: ElementHandle;

  readonly undo: () => void;
  readonly redo: () => void;
  /** Moves the open list item, or the lines selected in open code, one level in or out. */
  readonly indent: (step: 1 | -1) => void;
  readonly formatText: (mark: ShorthandMark) => void;
  readonly openLink: (place: LinkAt['place']) => void;
  readonly openMath: () => boolean;
  readonly applyLink: LinkPanelProps['onApply'];
  readonly removeLink: () => void;
  /** What a link can go to. During render only. */
  readonly linkPlaces: () => Pick<LinkPanelProps, 'sections' | 'allowedLxApps' | 'hasTarget'>;
  readonly selectedText: () => string;
  readonly insertInlineMath: (latex: string) => void;
  /** As a block of its own, under `id`. */
  readonly insertMath: (latex: string, id: string) => void;
  /** Every letter typed in a panel passes here: what its button would put in, or null as it closes. */
  readonly typeForm: (form: TypedForm | null, abandoned?: boolean) => void;
  /** Inserts a block of a menu kind; `after` names the block it goes below, else it goes where the caret is. */
  readonly insertKind: (kind: string, after?: string | null, size?: TableSize) => void;
  /** What the block worked in can become. During render only. */
  readonly turnIntoItems: () => MenuEntry[];
  /** Back to the field being edited, once a menu closes. */
  readonly focusField: (menuOf?: string) => void;
}

/** What is typed in the panel of a formula, or of a link: `href` with the words it shows, or only words while the address is none. */
export type TypedForm =
  | { readonly latex: string; readonly id: string }
  | { readonly href?: string; readonly words: string; readonly pending: string };

const allows = (tools: ToolbarContext, what: Parameters<typeof formatAllows>[1]) => formatAllows(tools.format, what);
const testIdOf = (tools: ToolbarContext, part: string) => tools.testId && `${tools.testId}-${part}`;

/** Marks a heading does not take. */
export const HEADING_LESS: readonly ShorthandMark[] = ['**', '^', '~'];

/** What the open field takes: every mark, a heading's few, or none as no text is open. */
export type MarksTaken = 'all' | 'heading' | 'none';

/** Non-text blocks the wide pill offers in one tap; text block types live in the turn-into menu, and all blocks in `+`. */
const QUICK_INSERTS: readonly { readonly id: string; readonly icon: IconButtonProps['icon'] }[] = [
  { id: 'image', icon: 'image' },
  { id: 'table', icon: 'table' },
];

const TABLE_COLUMNS = [1, 2, 3, 4, 5, 6];
const TABLE_ROWS = [2, 3, 4, 5, 6, 7, 8];

function ToolbarSep() {
  return <view aria-hidden className={e.toolbarSep.base} />;
}

/** One kind of block in the insert panel. */
function PaletteButton({ mark, label, onClick }: { readonly mark: TypeMark; readonly label: string; readonly onClick: () => void }) {
  return (
    <button aria-label={nameOf(label)} onClick={onClick} className={e.insertPanel.item}>
      <TypeMarkView mark={mark} look={e.insertPanel} />
      <text className={e.insertPanel.label}>{label}</text>
    </button>
  );
}

function DesktopTablePicker({ onInsert }: { readonly onInsert: (size: TableSize) => void }) {
  const size = useLocal({ rows: 3, columns: 3 });
  const picker = e.tablePicker;
  return (
    <view className={picker.base}>
      <view className={picker.header}>
        <text className={picker.title}>{blockTypeLabel('table')}</text>
        <text role="status" className={picker.size}>{jinshuText('@jinshu.editor.insert.tableDimensions', size.value)}</text>
      </view>
      <view className={picker.grid}>
        <view aria-hidden className={picker.row}>
          {TABLE_COLUMNS.map(col => <view key={col} className={cx(picker.headerCell, col <= size.value.columns ? picker.headerLit : picker.cellIdle)} />)}
        </view>
        {TABLE_ROWS.map(rows => (
          <view key={rows} className={picker.row}>
            {TABLE_COLUMNS.map(columns => {
              const preview = () => size.set({ rows, columns });
              return (
                <button
                  key={columns}
                  aria-label={jinshuText('@jinshu.editor.insert.tableSize', { rows, columns })}
                  onPointerEnter={preview}
                  onFocus={event => { if (event.focusVisible) preview(); }}
                  onClick={() => onInsert({ rows: rows - 1, columns })}
                  className={cx(picker.cell, rows <= size.value.rows && columns <= size.value.columns ? picker.cellLit : picker.cellIdle)}
                />
              );
            })}
          </view>
        ))}
      </view>
    </view>
  );
}

export function TableSizeDialog({ onInsert, onCancel }: { readonly onInsert: (size: TableSize) => void; readonly onCancel: () => void }) {
  const size = useLocal({ rows: 3, columns: 3 });
  const { rows, columns } = size.value;
  const picker = e.tablePicker;
  return (
    <Dialog
      open
      label={jinshuText('@jinshu.editor.insert.quick', { kind: blockTypeLabel('table') })}
      onOpenChange={open => { if (!open) onCancel(); }}
      actions={
        <>
          <Button label={jinshuText('@jinshu.editor.insert.tableCancel')} variant="secondary" onClick={onCancel} />
          <Button label={jinshuText('@jinshu.editor.insert')} onClick={() => onInsert({ rows: rows - 1, columns })} />
        </>
      }
    >
      <view className={picker.touch}>
        <text role="status" className={picker.dimensions}>{jinshuText('@jinshu.editor.insert.tableDimensions', size.value)}</text>
        <text className={picker.hint}>{jinshuText('@jinshu.editor.insert.tableHint')}</text>
        <view className={picker.gridTouch}>
          <view aria-hidden className={picker.row}>
            {TABLE_COLUMNS.map(col => (
              <view key={col} className={cx(picker.headerCell, col <= columns ? picker.headerLit : picker.cellIdle)} />
            ))}
          </view>
          {TABLE_ROWS.map(row => (
            <view key={row} className={picker.row}>
              {TABLE_COLUMNS.map(col => (
                <button
                  key={col}
                  aria-label={jinshuText('@jinshu.editor.insert.tableSelect', { rows: row, columns: col })}
                  aria-pressed={row === rows && col === columns}
                  onClick={() => size.set({ rows: row, columns: col })}
                  className={cx(picker.touchCell, row <= rows && col <= columns ? picker.cellLit : picker.cellIdle)}
                >
                  {row === rows && col === columns && <Icon name="check" size="sm" className={picker.check} />}
                </button>
              ))}
            </view>
          ))}
        </view>
      </view>
    </Dialog>
  );
}

/** Every kind of block: text and structure, media through the app's picker, and with a mouse a table sized on a grid. */
function InsertPanel({ tools, onPick }: { readonly tools: ToolbarContext; readonly onPick: (kind: string, size?: TableSize) => void }) {
  const shown = SLASH_ITEMS.filter(item => allows(tools, { block: blockOfKind(item.id) }) && item.id !== 'paragraph');
  const blocks = shown.filter(item => !item.media && (tools.isCoarse || item.id !== 'table'));
  const media = tools.hasMedia ? shown.filter(item => item.media) : [];
  const named = (items: typeof shown): readonly SlashChoice[] => items.map(item => ({ item, label: blockTypeLabel(item.id) }));
  const section = (heading: string, items: readonly SlashChoice[]) => (
    <view className={e.insertPanel.section}>
      <text className={e.insertPanel.heading}>{heading}</text>
      <view className={e.insertPanel.grid}>
        {items.map(({ item, label }) => <PaletteButton key={item.id} mark={item} label={label} onClick={() => onPick(item.id)} />)}
      </view>
    </view>
  );
  return (
    <view className={e.insertPanel.base}>
      {section(jinshuText('@jinshu.editor.insert.blocks'), [...named(blocks), ...tools.customKinds])}
      {media.length > 0 && section(jinshuText('@jinshu.editor.insert.media'), named(media))}
      {!tools.isCoarse && allows(tools, { block: 'table' }) && <DesktopTablePicker onInsert={size => onPick('table', size)} />}
    </view>
  );
}

/** The `+` button and its panel: in the gutter, for below block `after`; in the pill, for where the caret is. */
export function InsertButton({ tools, after, disabled, onOpenChange }: {
  readonly tools: ToolbarContext;
  readonly after?: string;
  readonly disabled?: boolean;
  readonly onOpenChange?: (open: boolean) => void;
}) {
  const isOpen = useLocal(false);
  const setOpen = (open: boolean) => {
    isOpen.set(open);
    onOpenChange?.(open);
  };
  const label = after === undefined ? jinshuText('@jinshu.editor.insert') : jinshuText('@jinshu.editor.insert.below');
  return (
    <Popover
      label={label}
      placement={after === undefined ? 'top' : 'bottom'}
      open={isOpen.value}
      onOpenChange={open => { setOpen(open); if (!open) tools.focusField(after); }}
      panelClassName={e.insertPanel.panel}
      content={isOpen.value && (
        <InsertPanel
          tools={tools}
          onPick={(kind, size) => {
            setOpen(false);
            tools.insertKind(kind, after, size);
          }}
        />
      )}
    >
      <Tooltip content={label} placement={after === undefined ? 'top' : 'bottom'}>
        <IconButton label={label} icon="add" size="sm" disabled={disabled} data-testid={after === undefined ? testIdOf(tools, 'toolbar-add') : undefined} />
      </Tooltip>
    </Popover>
  );
}

function QuickInsert({ tools, id, icon, disabled }: { readonly tools: ToolbarContext; readonly id: string; readonly icon: IconButtonProps['icon']; readonly disabled: boolean }) {
  const isOpen = useLocal(false);
  const label = jinshuText('@jinshu.editor.insert.quick', { kind: blockTypeLabel(id) });
  const sizes = id === 'table' && !tools.isCoarse;
  const button = (
    <Tooltip content={label} placement="top">
      <IconButton label={label} icon={icon} size="sm" disabled={disabled} onClick={sizes ? undefined : () => tools.insertKind(id)} data-testid={testIdOf(tools, `quick-${id}`)} />
    </Tooltip>
  );
  if (!sizes) return button;
  return (
    <Popover
      label={label}
      placement="top"
      open={isOpen.value}
      onOpenChange={open => { isOpen.set(open); if (!open) tools.focusField(); }}
      content={isOpen.value && (
        <DesktopTablePicker
          onInsert={size => {
            isOpen.set(false);
            tools.insertKind(id, undefined, size);
          }}
        />
      )}
    >
      {button}
    </Popover>
  );
}

function MarkButton({ tools, icon, label, mark, taken, tip, keys }: {
  readonly tools: ToolbarContext;
  readonly icon: IconButtonProps['icon'];
  readonly label: string;
  readonly mark: ShorthandMark;
  readonly taken: MarksTaken;
  readonly tip: 'top' | 'bottom';
  readonly keys?: KeyCommandName;
}) {
  const canMark = taken === 'all' || (taken === 'heading' && !HEADING_LESS.includes(mark));
  const isOn = canMark && (tools.marks.value.split('|')[1] ?? '').split(' ').includes(mark);
  return (
    <Tooltip content={keys ? withKeys(label, keys) : label} placement={tip}>
      <ToggleButton label={label} icon={icon} labelHidden variant="ghost" size="sm" disabled={!canMark} value={isOn} keepFocus onChange={() => tools.formatText(mark)} />
    </Tooltip>
  );
}

function LinkButton({ tools, place, disabled }: { readonly tools: ToolbarContext; readonly place: LinkAt['place']; readonly disabled: boolean }) {
  const at = tools.link.value?.place === place ? tools.link.value : null;
  const title = jinshuText('@jinshu.editor.link.title');
  return (
    <Popover
      placement="top"
      open={at !== null}
      initialFocus={at?.target.label ? tools.linkAddress : tools.linkText}
      onOpenChange={open => {
        if (open) return tools.openLink(place);
        tools.link.set(null);
        tools.typeForm(null);
        tools.focusField();
      }}
      title={title}
      content={at && (
        <LinkPanel
          target={at.target}
          textField={tools.linkText}
          addressField={tools.linkAddress}
          {...tools.linkPlaces()}
          onTyped={tools.typeForm}
          onApply={(href, label) => {
            tools.applyLink(href, label);
          }}
          onRemove={() => {
            tools.removeLink();
          }}
        />
      )}
    >
      <Tooltip content={withKeys(title, 'Mod+K')} placement="top">
        <IconButton label={title} icon="link" size="sm" disabled={disabled} disabledMessage={jinshuText('@jinshu.editor.link.needsText')} />
      </Tooltip>
    </Popover>
  );
}

/** An equation written in a panel, for the line the caret is in or as a block of its own. */
function MathButton({ tools, canInline, disabled }: { readonly tools: ToolbarContext; readonly canInline: boolean; readonly disabled: boolean }) {
  const isOpen = tools.math;
  const draft = useLocal('');
  const formula = useElement();
  const id = useRef<string | null>(null);
  const latex = bareLatex(draft.value).trim();
  const typed = (text: string) => {
    if (draft.value !== text) draft.set(text);
    tools.typeForm({ latex: bareLatex(text).trim(), id: id.current! });
  };
  const insert = (run: (latex: string, id: string) => void) => {
    isOpen.set(false);
    draft.set('');
    run(latex, id.current!);
  };
  const gone = useAbortSignal();
  if (id.current === null) {
    id.current = newBlockId('m');
    gone.addEventListener('abort', () => { if (isOpen.value) tools.typeForm(null, true); }, { once: true });
  }
  const title = blockTypeLabel('math');
  return (
    <Popover
      placement="top"
      open={isOpen.value}
      initialFocus={formula}
      onOpenChange={open => {
        if (!open) {
          isOpen.set(false);
          tools.typeForm(null);
          return tools.focusField();
        }
        if (!tools.openMath()) return;
        id.current = newBlockId('m');
        // What was typed and never put in is there again.
        draft.set(tools.selectedText().trim() || draft.value);
      }}
      title={title}
      content={isOpen.value && (
        <view className={e.math.base}>
          {latex !== '' && <view className={e.math.preview}><MathFormulaView latex={latex} /></view>}
          <textarea
            aria-label={jinshuText('@jinshu.editor.math.source')}
            ref={formula}
            bind={draft}
            rows={2}
            maxRows={5}
            placeholder={jinshuText('@jinshu.editor.math.sourcePlaceholder', { example: '\\frac{a}{b}' })}
            onChange={text => typed(text)}
            onPaste={event => pasteWords(event, draft.value, typed, false)}
            className={e.math.source}
          />
          <view className={e.math.actions}>
            <Button label={jinshuText('@jinshu.editor.math.inline')} size="sm" variant="secondary" disabled={!canInline || latex === ''} onClick={() => insert(tools.insertInlineMath)} />
            <Button label={jinshuText('@jinshu.editor.math.block')} size="sm" variant="primary" onClick={() => insert(tools.insertMath)} />
          </view>
        </view>
      )}
    >
      <Tooltip content={title} placement="top"><IconButton label={title} icon="formula" size="sm" disabled={disabled} /></Tooltip>
    </Popover>
  );
}

/** The marks the document's format holds, and the link button among them. */
function marksOf(tools: ToolbarContext, taken: MarksTaken, place: LinkAt['place']): JSX.Element {
  const mark = (icon: IconButtonProps['icon'], label: string, shorthand: ShorthandMark, keys?: KeyCommandName) => (
    <MarkButton tools={tools} icon={icon} label={label} mark={shorthand} taken={taken} tip={place === 'bubble' ? 'bottom' : 'top'} keys={keys} />
  );
  return (
    <>
      {allows(tools, { mark: 'bold' }) && mark('bold', jinshuText('@jinshu.editor.format.bold'), '**', 'Mod+B')}
      {allows(tools, { mark: 'italic' }) && mark('italic', jinshuText('@jinshu.editor.format.italic'), '*', 'Mod+I')}
      {allows(tools, { mark: 'code' }) && mark('code', jinshuText('@jinshu.editor.format.code'), '`', 'Mod+E')}
      {allows(tools, { mark: 'strike' }) && mark('strikethrough', jinshuText('@jinshu.editor.format.strike'), '~~')}
      {allows(tools, { mark: 'underline' }) && mark('underline', jinshuText('@jinshu.editor.format.underline'), '++', 'Mod+U')}
      {allows(tools, { mark: 'highlight' }) && mark('highlight', jinshuText('@jinshu.editor.format.highlight'), '==')}
      {allows(tools, { mark: 'link' }) && <LinkButton tools={tools} place={place} disabled={taken === 'none'} />}
      {allows(tools, { mark: 'script' }) && mark('superscript', jinshuText('@jinshu.editor.format.superscript'), '^')}
      {allows(tools, { mark: 'script' }) && mark('subscript', jinshuText('@jinshu.editor.format.subscript'), '~')}
    </>
  );
}

/** With a mouse the marks also float beside the selected words; touch keeps its own selection menu. */
export function FormatBubble({ tools, taken }: { readonly tools: ToolbarContext; readonly taken: MarksTaken }): JSX.Element | null {
  if (!tools.marks.value.startsWith('1') && tools.link.value?.place !== 'bubble') return null;
  return (
    <popover id={`${tools.fieldId}-format`} mode="manual" open anchor={`${tools.fieldId}:selection`} autoFocus={false} style={{ positionArea: 'top' }} className={e.bubbleBar.panel}>
      <view role="toolbar" aria-label={jinshuText('@jinshu.editor.format.toolbar')} className={e.bubbleBar.base} data-testid={testIdOf(tools, 'format-bubble')}>
        {marksOf(tools, taken, 'bubble')}
      </view>
    </popover>
  );
}

/** The kind of the block worked in, and what it can become. */
function TurnInto({ tools, kind, disabled }: { readonly tools: ToolbarContext; readonly kind: string; readonly disabled: boolean }) {
  const isOpen = useLocal(false);
  return (
    <Menu label={jinshuText('@jinshu.editor.format.turnInto')} placement="top" size="sm" open={isOpen.value} onOpenChange={open => { isOpen.set(open); if (!open) tools.focusField(); }} items={isOpen.value ? tools.turnIntoItems() : []}>
      <Button label={blockTypeLabel(kind)} endIcon="chevron-down" size="sm" variant="ghost" keepFocus disabled={disabled} data-testid={testIdOf(tools, 'turn-into')} />
    </Menu>
  );
}

/** Lines beside an arrow, drawn as Liuli's own icons are; its set has none. */
const INDENT_ICON = { paths: ['M3 5h18', 'M11 12h10', 'M3 19h18', 'M3 9l3 3-3 3'] };
const OUTDENT_ICON = { paths: ['M3 5h18', 'M11 12h10', 'M3 19h18', 'M6 9l-3 3 3 3'] };

/** The levels the open list item or code can go. */
export type IndentsOffered = 'both' | 'in' | 'out' | 'neither';

export interface ToolbarPillProps {
  readonly tools: ToolbarContext;
  readonly ed: EditorContext;
  /** On top of the keyboard, sharing its row with Done. */
  readonly isKeyboardBar: boolean;
  /** Something beside it needs the room more. */
  readonly givesWay: boolean;
  /** Whether there is room for the formats, or text being edited that wants them. */
  readonly showFormats: boolean;
  /** Off while the document is edited as source. */
  readonly isBlocks: boolean;
  readonly taken: MarksTaken;
  readonly turnIntoKind: string;
  readonly canTurnInto: boolean;
  /** Undo and redo; without them the app has its own. */
  readonly hasUndo: boolean;
  readonly canUndo: boolean;
  readonly canRedo: boolean;
  /** For the open list item or code above a keyboard with no Tab. */
  readonly indents: IndentsOffered | null;
  /** The block worked in, whose actions are here where no gutter holds them. */
  readonly block: JinshuBlock | null;
}

/** The floating pill: undo, inserts, the block's kind, marks and `+`; short of room it scrolls, with a way to each end. */
export function ToolbarPill({ tools, ed, isKeyboardBar, givesWay, showFormats, isBlocks, taken, turnIntoKind, canTurnInto, hasUndo, canUndo, canRedo, indents, block }: ToolbarPillProps) {
  // Which scroll edges the row rests at: a chevron stands at the one tools hide under.
  const edges = useLocal<{ start: boolean; end: boolean }>({ start: true, end: true });
  // The edges are told only as they change, so whether the row fits is read from its laid-out width.
  const widths = useLocal<{ frame: number; row: number }>({ frame: 0, row: 0 });
  const overflows = widths.value.row > widths.value.frame + 0.5;
  const under = !overflows ? null : edges.value.start ? 'end' : edges.value.end ? 'start' : 'both';
  const jump = (edge: 'start' | 'end') => {
    if (under !== edge && under !== 'both') return null;
    const label = jinshuText(edge === 'start' ? '@jinshu.editor.toolbarStart' : '@jinshu.editor.toolbarEnd');
    return (
      <Tooltip content={label} placement="top">
        <IconButton label={label} icon={edge === 'start' ? 'chevron-start' : 'chevron-end'} size="sm" keepFocus onClick={() => reveal(`${tools.fieldId}-tools-${edge}`)} />
      </Tooltip>
    );
  };
  const quick = showFormats ? QUICK_INSERTS.filter(item => (item.id !== 'image' || tools.hasMedia) && allows(tools, { block: item.id })) : [];
  return (
    <view role="toolbar" aria-label={jinshuText('@jinshu.editor.toolbar')} className={isKeyboardBar ? e.toolbar.keyboard : cx(e.toolbar.base, givesWay && e.toolbar.givesWay)}>
      {jump('start')}
      <scroll
        className={e.toolbarScroll.base}
        scrollEdgeAction={({ edge, at }) => edges.set({ ...edges.value, [edge]: at })}
        onLayout={({ width }) => { if (width !== widths.value.frame) widths.set({ ...widths.value, frame: width }); }}
      >
        <view className={e.toolbarRow.base} onLayout={({ width }) => { if (width !== widths.value.row) widths.set({ ...widths.value, row: width }); }}>
          <view id={`${tools.fieldId}-tools-start`} aria-hidden className={e.toolbarRow.marker} />
          {hasUndo && <>
          <Tooltip content={withKeys(jinshuText('@jinshu.editor.undo'), 'Mod+Z')} placement="top"><IconButton label={jinshuText('@jinshu.editor.undo')} icon="undo" size="sm" keepFocus disabled={!canUndo} onClick={() => tools.undo()} /></Tooltip>
          <Tooltip content={withKeys(jinshuText('@jinshu.editor.redo'), 'Mod+Shift+Z')} placement="top"><IconButton label={jinshuText('@jinshu.editor.redo')} icon="redo" size="sm" keepFocus disabled={!canRedo} onClick={() => tools.redo()} /></Tooltip>
          <ToolbarSep />
          </>}
          {indents && (
            <>
              <Tooltip content={jinshuText('@jinshu.editor.blockMenu.outdent')} placement="top"><IconButton label={jinshuText('@jinshu.editor.blockMenu.outdent')} icon={OUTDENT_ICON} size="sm" keepFocus disabled={indents === 'in' || indents === 'neither'} onClick={() => tools.indent(-1)} /></Tooltip>
              <Tooltip content={jinshuText('@jinshu.editor.blockMenu.indent')} placement="top"><IconButton label={jinshuText('@jinshu.editor.blockMenu.indent')} icon={INDENT_ICON} size="sm" keepFocus disabled={indents === 'out' || indents === 'neither'} onClick={() => tools.indent(1)} /></Tooltip>
              <ToolbarSep />
            </>
          )}
          {quick.length > 0 && (
            <>
              {quick.map(item => <QuickInsert key={item.id} tools={tools} id={item.id} icon={item.icon} disabled={!isBlocks} />)}
              <ToolbarSep />
            </>
          )}
          {showFormats && (
            <>
              <TurnInto tools={tools} kind={turnIntoKind} disabled={!canTurnInto} />
              <ToolbarSep />
              {marksOf(tools, isBlocks ? taken : 'none', 'toolbar')}
              <MathButton tools={tools} canInline={isBlocks && taken !== 'none' && allows(tools, { mark: 'math' })} disabled={!isBlocks} />
              <ToolbarSep />
            </>
          )}
          <InsertButton tools={tools} disabled={!isBlocks} />
          <view id={`${tools.fieldId}-tools-end`} aria-hidden className={e.toolbarRow.marker} />
        </view>
      </scroll>
      {jump('end')}
      {block && <BlockMenu block={block} ed={ed} placement="top" />}
    </view>
  );
}
