import { cx, useAbortSignal, useElement, useEnv, useLocal, useRef, type Child, type ClickEvent, type Editor, type EditorKeys, type EditorSelection, type JSX, type Local, type PasteEvent, type TextChangeEvent, type RunChild, useEditor } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Dialog } from '@liulidesign/core/Dialog';
import { Field } from '@liulidesign/core/Field';
import { Icon } from '@liulidesign/core/Icon';
import { Menu, type MenuEntry } from '@liulidesign/core/Menu';
import { Progress } from '@liulidesign/core/Progress';
import { Tooltip } from '@liulidesign/core/Tooltip';
import { ToggleButton } from '@liulidesign/core/ToggleButton';
import { IconButton } from '@liulidesign/core/IconButton';
import { newBlockId, paragraph, plainText, tableColumnCount } from '../schema/helpers';
import { formatAllows } from '../schema/internal';
import type { NoteWord, WordedOp as AnyJinshuOp } from '../schema/noteWords';
import type {
  AudioBlock,
  CalloutBlock,
  CalloutTone,
  CodeBlock,
  ColumnsBlock,
  DetailsBlock,
  FileBlock,
  HeadingBlock,
  ImageBlock,
  Inline,
  JinshuBlock,
  JinshuFormat,
  ListBlock,
  ListItem,
  MathBlock,
  ParagraphBlock,
  TableAlign,
  TableBlock,
  TableRow,
  VideoBlock,
} from '../schema/types';
import { drawText } from '../internal/InlineRuns';
import { BlockBody, calloutName, drawRuns, drawTaskBox, renderTextLine, runsIn, withSmall, CodeFrame, CodeLineNumbers, blockTopSpacing, mediaBlockName, type BlockRenderContext } from '../internal/Blocks';
import { isMany, shapeOf } from '../internal/cost';
import { ALL_SMALL, sizesOf, type SmallParts } from '../internal/plan';
import { press } from '../internal/presses';
import { cellElement } from '../internal/landing';
import { drawRows, Rows } from '../internal/Rows';
import { drawColumns, tableColumnFlex, TableFrame, type ColumnSpan } from '../internal/TableFrame';
import { jinshuViewRecipe as r } from '../JinshuView/JinshuView.recipe';
import type { FailedUploadAnswer } from '../source/types';
import { jinshuText } from '../i18n/text';
import { blockElementId } from '../nav';
import { blockEditorsRecipe as b } from './BlockEditors.recipe';
import { jinshuEditorRecipe as e } from './JinshuEditor.recipe';
import { BlockKeys, type FieldCommands, type HistoryCommands } from './BlockKeys';
import { captionField, cellPart, type FieldPart } from './fields';
import { holdsItem, listRows } from './listTree';
import { stableCallbacks } from '../internal/stable';
import { holdsBlock, type PickedRun } from './places';
import { isTightTitle } from '@liulidesign/core/internal/title';
import { nameOf } from '../internal/names';
import { spokenMath } from '../internal/spokenMath';
import { headOf } from '../internal/wholeText';
import { pasteFieldWords } from './blockClipboard';
import { breakCode, foundRuns, indentCode, type CodeEdit, type FindHit } from '../internal/textTools';

const sel = e.selectionBar;

/** An upload as a block shows it: how far it got, a replacement's new file, or that it failed. */
export interface UploadShown {
  readonly ratio: number;
  readonly previewSrc?: string;
  readonly failed?: boolean;
  /** The app closed before it was uploaded, so only the person has the file. */
  readonly cutOff?: boolean;
}

/** Text typed in a field; the document's title has `doc` as its block. */
export interface DraftText {
  readonly blockId: string;
  readonly fieldId: string | null;
  readonly text: string;
  readonly runs: readonly Inline[];
}

/** What saving a field came to: nothing to write, on its way to the source, or not taken. */
export type FlushResult = 'clean' | 'sent' | 'refused';

/** What typed text would write, and the revision it was typed over. */
export interface TypedOps {
  readonly base: number | undefined;
  readonly ops: readonly AnyJinshuOp[];
}

/** A field a block holds itself, as the editor saves it: writes what is typed, and tells it when it was not taken. */
export interface HeldField {
  /** Null while nothing in it is new. */
  readonly typed: () => TypedOps | null;
  readonly follow: () => boolean;
  /** Whether words typed here stand over a change to the same text. */
  readonly isOverChange: () => boolean;
  readonly save: () => FlushResult;
  readonly drafts: () => DraftText[];
}

/** The open text field: its text, and what the editor does as it is typed in. */
export interface OpenText {
  readonly id: string;
  readonly text: Local<string>;
  readonly editor: Editor;
  readonly keys: EditorKeys;
  /** The menu row the arrows are on, while the slash menu is open. */
  readonly optionId: string | undefined;
  readonly runs: readonly RunChild[];
  readonly commands: ReturnType<FieldCommands>;
  readonly onChange: (text: string, event: TextChangeEvent) => void;
  readonly onPaste: (event: PasteEvent) => void;
  readonly onSelectionChange: (selection: EditorSelection) => void;
  readonly onBlur: () => void;
  /** What floats at it: the slash menu, the marks beside selected words. */
  readonly beside: Child;
  /** The caret's line, which typewriter scrolling centers. */
  readonly caretLine: { readonly id: string; readonly top: number; readonly height: number } | undefined;
  readonly onLayout: ((box: { readonly height: number }) => void) | undefined;
}

/**
 * The editor as its blocks reach it: one object that lasts across renders, whose functions always run
 * the latest render's version. A block that keeps its other props keeps its last render.
 */
export interface CodeCaret {
  readonly start: number;
  readonly end: number;
  indent?: (step: 1 | -1) => void;
}

export interface EditorContext {
  /** Scopes block element ids, so in-page `#id` links and `nav.scrollTo` find edited blocks. */
  readonly scope: string;
  /** The editor's test id, under which the blocks' own hang. */
  readonly testScope?: string;
  readonly format: JinshuFormat;
  readonly isCoarse: boolean;
  readonly isDesktop: boolean;
  /** The open code block's text field. */
  readonly codeEditor: Editor;
  readonly codeFocus: { current: Editor | null };
  /** What is selected in open code, and how to indent those lines. */
  readonly codeCaret: { current: CodeCaret };
  readonly renderCtx: BlockRenderContext;
  /** On touch, a block not yet selected: the reader's, taking no presses. */
  readonly coarseViewCtx: BlockRenderContext;
  /** With a mouse, media not yet selected: a press selects it. */
  readonly pressCtx: BlockRenderContext;

  /** Opens a text field of block `id`; `pressed` is the shown text a press landed on, where the caret goes. */
  readonly openField: (id: string, part: FieldPart, event?: Pick<ClickEvent, 'text' | 'shiftKey'>) => void;
  /** The open text field. During render only. */
  readonly openText: () => OpenText | null;
  /** The open formula: its preview over its LaTeX. During render only. */
  readonly renderMath: (block: MathBlock, isSmall: boolean) => JSX.Element;
  /** Makes block `id` the one being edited, with no text field of it open: a code block, or a table's selected line. */
  readonly holdBlock: (id: string) => void;
  /** Ends editing, the caret gone. */
  readonly endEditing: () => void;
  /** Escape in a field: the block it is in is selected whole. */
  readonly stepOut: () => void;
  /** Selects an object block; with Shift, the blocks up to it. */
  readonly pressBlock: (id: string, event?: Pick<ClickEvent, 'shiftKey'>) => void;
  /** A field of the block's own hands over how to save it; `null` once closed. For `useHeldField` alone. */
  readonly holdSave: (id: string, held: HeldField | null) => void;
  readonly mergeDraft: (was: string, now: string, draft: DraftText, leaving: boolean) => string | null;
  readonly closeHeld: (id: string, held: HeldField) => void;
  /** What a field that was open in block `id` holds unsaved, as its row is drawn anew. */
  readonly heldField: (id: string) => HeldField | undefined;
  /** Whether a toggle stood open, as its row is drawn anew; undefined for one not drawn yet. */
  readonly wasOpen: (id: string) => boolean | undefined;
  /** The open field was built, for the first time or anew: the caret goes where it was. */
  readonly onFieldBuilt: () => void;
  /** A toggle hands over how to show or hide what it holds. */
  readonly holdToggle: (id: string, toggle: { readonly isOpen: () => boolean; readonly set: (open: boolean) => void }) => void;
  /** Moves the caret out of block `id`, to what comes before or after it. */
  readonly leaveBlock: (id: string, step: -1 | 1) => boolean;
  /** Backspace at the start of block `id` when it is empty: it becomes a paragraph to type in. */
  readonly emptyToText: (id: string) => void;
  /** Around each input of a field the block holds itself, `field` naming it. For `useHeldField` alone. */
  readonly composing: (key: string) => boolean;
  readonly beforeTyping: (field: string, composing?: boolean) => void;
  readonly noteTyping: () => void;
  /** What is typed next in it is a step of its own. */
  readonly beginStep: () => boolean;
  readonly endStep: () => void;
  /** Writes what is typed in such a field; false when it was refused. */
  readonly writeTyped: (field: string, ops: readonly AnyJinshuOp[], base: number | undefined, draft: DraftText) => boolean;

  /** Writes what a menu, a box or a drag does, after what is typed. */
  readonly command: (ops: readonly AnyJinshuOp[]) => string | false | undefined;
  readonly getRevision: () => number | undefined;
  /** The block as the document has it now. */
  readonly blockNow: (id: string) => JinshuBlock | undefined;

  readonly selectBlock: (id: string | null) => void;
  readonly renderSelectionBar: (block: JinshuBlock, place: 'float' | 'dock') => JSX.Element;
  readonly openCaption: (id: string) => void;
  readonly closeCaption: (id: string) => void;
  readonly selectionKeys: (block: JinshuBlock) => EditorKeys;
  readonly historyCommands: () => HistoryCommands;
  readonly fieldCommands: FieldCommands;
  readonly copyPicked: () => void;
  readonly cutPicked: () => void;
  readonly reachObject: (id: string, to: -1 | 1 | 'all') => void;
  readonly deleteSelected: (id: string) => void;
  readonly selectionSpace: (block: JinshuBlock) => void;
  readonly pasteTooLong: () => void;
  readonly pasteInText: (event: PasteEvent, id: string, put: () => void) => boolean;
  readonly pasteOnSelection: (block: JinshuBlock, event: PasteEvent) => void;
  /** The buttons of an upload that failed; without them the page asks. */
  readonly asksUploads: boolean;
  readonly answerUpload: (id: string, answer: FailedUploadAnswer) => void;
  /** The actions on a block, at any depth. During render only. */
  readonly blockMenu: (block: JinshuBlock) => MenuEntry[];
  /** Back to the field being edited, once a menu closes. */
  readonly focusField: (menuOf?: string) => void;
  /** While selecting on touch, what takes the taps on block or item `id`. */
  readonly renderPickCover: (id: string, isPicked: boolean, of?: 'item') => JSX.Element;
}

/** What of the editor's state lies in one block, flat so a block it does not touch keeps its last render. */
export interface BlockState {
  /** The block whose field is open, when it is this one or inside it. */
  readonly activeId: string | null;
  readonly activePart: FieldPart;
  readonly selectedId: string | null;
  /** The selected image whose alt text is open in place, where the format holds no caption. */
  readonly altOpenId: string | null;
  /** Bumped to hand focus back to the selected block, its key target mounting afresh. */
  readonly keysTurn: string;
  /** Blocks selected together inside another block; the top-level ones their rows know themselves. */
  readonly picked: PickedRun | undefined;
  readonly uploads: Readonly<Record<string, UploadShown>> | undefined;
  /** The current match of Find, when it is in this block. */
  readonly hit: FindHit | undefined;
}

const uploadsCache = new WeakMap<object, WeakMap<JinshuBlock, Readonly<Record<string, UploadShown>> | undefined>>();
/** The uploads into `block` and the blocks inside it, the same object while neither changes; none when there are none. */
export function uploadsIn(uploads: Readonly<Record<string, UploadShown>> | undefined, block: JinshuBlock): Readonly<Record<string, UploadShown>> | undefined {
  if (!uploads) return undefined;
  let byBlock = uploadsCache.get(uploads);
  if (!byBlock) uploadsCache.set(uploads, (byBlock = new WeakMap()));
  if (byBlock.has(block)) return byBlock.get(block);
  let found: Record<string, UploadShown> | undefined;
  for (const id of Object.keys(uploads)) if (holdsBlock(block, id)) (found ??= {})[id] = uploads[id];
  byBlock.set(block, found);
  return found;
}

/** Whether `hit` is in `block`: in a field of its own, of its items, or of a block inside it. */
function holdsHit(block: JinshuBlock, id: string): boolean {
  if (holdsBlock(block, id)) return true;
  if (block.type === 'list') return listRows(block).some(({ item }) => item.id === id || item.blocks?.some(child => child.type !== 'list' && holdsHit(child, id)));
  if (block.type === 'columns') return block.columns.some(col => col.blocks.some(child => holdsHit(child, id)));
  return (block.type === 'quote' || block.type === 'callout' || block.type === 'details') && block.blocks.some(child => holdsHit(child, id));
}

/** What of `state` lies in `block`. */
export function stateIn(block: JinshuBlock, state: BlockState): BlockState {
  const isActive = holdsBlock(block, state.activeId);
  const isSelected = holdsBlock(block, state.selectedId);
  return {
    activeId: isActive ? state.activeId : null,
    activePart: isActive ? state.activePart : null,
    selectedId: isSelected ? state.selectedId : null,
    altOpenId: isSelected ? state.altOpenId : null,
    keysTurn: isSelected ? state.keysTurn : '',
    picked: state.picked?.parent && holdsBlock(block, state.picked.parent.id) ? state.picked : undefined,
    uploads: uploadsIn(state.uploads, block),
    hit: state.hit && holdsHit(block, state.hit.field.target.blockId) ? state.hit : undefined,
  };
}

const elemId = (ed: EditorContext, id: string): string => blockElementId(ed.scope, id);

/** Whether the document's format holds `field` on a block of `type`. */
const holds = (ed: EditorContext, type: string, field: string) => formatAllows(ed.format, { block: type, field });

/** One level of a nested block's selection: the selected one has no `onSelect`. */
export interface SelectionLevel {
  readonly type: string;
  readonly onSelect?: () => void;
}

/** A nested block's bar leads with its two levels, the block around it and the block itself; the one not selected switches to it. */
export function SelectionPath({ levels }: { readonly levels: readonly SelectionLevel[] }) {
  return (
    <view role="list" aria-label={jinshuText('@jinshu.editor.selection.level')} className={sel.path}>
      {levels.map((level, index) => {
        const name = jinshuText('@jinshu.blockType', { type: level.type });
        return (
          <view key={level.type + index} role="listitem" className={sel.path}>
            {index > 0 && <Icon name="chevron-end" size="sm" className={sel.pathSep} />}
            {level.onSelect ? (
              <button aria-label={jinshuText('@jinshu.editor.selection.selectLevel', { type: name })} onClick={level.onSelect} className={sel.pathWay}>
                <text className={sel.pathName}>{name}</text>
              </button>
            ) : (
              <text aria-current="location" className={sel.pathCurrent}>{name}</text>
            )}
          </view>
        );
      })}
    </view>
  );
}

// ---------------------------------------------------------------------------
// Text
// ---------------------------------------------------------------------------

/** The open text field, drawn in its own component: a keystroke renders it and what is around it, not its neighbors. */
function OpenField({ ed, label, placeholder, className, isTitle = false, maxRows = 24 }: {
  readonly ed: EditorContext;
  readonly label: string;
  readonly placeholder?: string;
  readonly className: string;
  /** Spaced as a title of what is typed. */
  readonly isTitle?: boolean;
  readonly maxRows?: number;
}) {
  const field = ed.openText();
  if (!field) return null;
  const { caretLine } = field;
  return (
    <view className={e.textEditor.base} onLayout={field.onLayout}>
      <view aria-hidden onLayout={ed.onFieldBuilt} className={e.textEditor.built} />
      {caretLine && <view aria-hidden id={caretLine.id} className={e.textEditor.caretLine} style={{ top: caretLine.top, height: caretLine.height }} />}
      <textarea
        key="text-field"
        id={field.id}
        aria-label={label}
        aria-activedescendant={field.optionId}
        {...field.commands}
        bind={field.text}
        ref={field.editor}
        autoFocus
        rows={1}
        maxRows={maxRows}
        placeholder={placeholder}
        onChange={field.onChange}
        onPaste={field.onPaste}
        onSelectionChange={field.onSelectionChange}
        onBlur={field.onBlur}
        keys={field.keys}
        className={cx(className, isTitle && isTightTitle(field.text.value || (placeholder ?? '')) && r.heading.tight)}
      >
        {field.runs}
      </textarea>
      {field.beside}
    </view>
  );
}

function OpenMath({ ed, block }: { readonly ed: EditorContext; readonly block: MathBlock }) {
  return ed.renderMath(block, ed.renderCtx.small?.has(block.id) === true);
}

/** A block that is one line of text to type in. */
export type TextLineBlock = ParagraphBlock | HeadingBlock | MathBlock;
/** Selected whole, with a bar of its own; the caret goes into any other block. */
export const isObject = (block: JinshuBlock): boolean => !isTextLine(block) && !['list', 'quote', 'callout', 'details', 'code'].includes(block.type);
export const isTextLine = (block: JinshuBlock): block is TextLineBlock => block.type === 'paragraph' || block.type === 'heading' || block.type === 'math';

/** The first words of a text, enough to know it by. */
const startOf = (text: string): string => nameOf(headOf(text.trim(), 60));

/** What the button over a field is called: the field's name and how what it holds starts. */
function fieldName(name: string, runs: readonly Inline[] | undefined): string {
  const text = runs ? startOf(plainText(runs)) : '';
  return text ? jinshuText('@jinshu.editor.edit.holding', { name, text }) : name;
}

/** What an object is called: media by its words, a table by its first row, any other by its kind. */
function objectName(block: JinshuBlock): string {
  if (isMediaBlock(block)) return mediaBlockName(block);
  const name = jinshuText('@jinshu.blockType', { type: block.type.startsWith('x-') ? 'custom' : block.type });
  const row = block.type === 'table' ? block.rows[0]?.cells ?? [] : [];
  const text = startOf(row.map(({ runs }) => plainText(runs).trim()).filter(cell => cell !== '').join(jinshuText('@jinshu.format.separator')));
  return text ? jinshuText('@jinshu.editor.edit.holding', { name, text }) : name;
}

/** What the button over a line of text is called: its kind and how it starts. */
export function editName(block: TextLineBlock): string {
  const start = startOf(block.type === 'math' ? spokenMath(block.latex) : plainText(block.runs));
  return start ? jinshuText('@jinshu.editor.edit.block', { type: block.type, text: start }) : jinshuText('@jinshu.editor.edit.emptyBlock', { type: block.type });
}

/** A line of text at rest, as the reader draws it, under the button that opens it. A function, not a component: a row of a long document is a few nodes. */
export function drawIdleText({ block, hit, placeholder, ed }: { readonly block: TextLineBlock; readonly hit: FindHit | undefined; readonly placeholder?: string; readonly ed: EditorContext }): JSX.Element {
  const isEmpty = block.type === 'paragraph' && block.runs.length === 0;
  return (
    <>
      {block.type === 'math' ? (
        <BlockBody block={block} ctx={ed.renderCtx} />
      ) : isEmpty && placeholder ? (
        <text id={elemId(ed, block.id)} className={cx(r.paragraph.base, b.container.placeholder)}>{placeholder}</text>
      ) : (
        renderTextLine(hit ? { ...block, runs: foundRuns(block.runs, hit, { blockId: block.id }) } : block, ed.renderCtx)
      )}
      <button aria-label={editName(block)} onClick={event => ed.openField(block.id, null, event)} className={e.textBlock.hit} />
    </>
  );
}

function TextBlock({ block, isOpen, hit, placeholder, ed }: {
  readonly block: TextLineBlock;
  readonly isOpen: boolean;
  readonly hit: FindHit | undefined;
  /** Shown while it is empty and closed, where nothing else says a block can be typed in. */
  readonly placeholder?: string;
  readonly ed: EditorContext;
}) {
  if (isOpen) {
    if (block.type === 'math') return <OpenMath ed={ed} block={block} />;
    return (
      <view id={elemId(ed, block.id)} className={e.textEditor.base}>
        <OpenField
          ed={ed}
          isTitle={block.type === 'heading'}
          label={jinshuText('@jinshu.editor.edit.source', { type: block.type })}
          placeholder={block.type === 'paragraph' ? jinshuText('@jinshu.editor.text.placeholder') : jinshuText('@jinshu.editor.heading.placeholder')}
          className={block.type === 'heading' ? cx(e.textEditor.field, r.heading.base, r.heading.level[block.level]) : cx(e.textEditor.field, r.paragraph.base)}
        />
      </view>
    );
  }
  return <view className={e.textBlock.base}>{drawIdleText({ block, hit, placeholder, ed })}</view>;
}

// ---------------------------------------------------------------------------
// Any block
// ---------------------------------------------------------------------------

/** A block as the editor draws it, at any depth: the reader's geometry, its texts edited in place. */
export function EditableBlock({ block, placeholder, ed, ...state }: BlockState & { readonly block: JinshuBlock; readonly placeholder?: string; readonly ed: EditorContext }) {
  switch (block.type) {
    case 'paragraph':
    case 'heading':
    case 'math':
      return <TextBlock block={block} isOpen={state.activeId === block.id} hit={state.hit} placeholder={placeholder} ed={ed} />;
    case 'list':
      return <ListEditor block={block} ed={ed} {...state} />;
    case 'quote':
      return (
        <view id={elemId(ed, block.id)} className={r.quote.base}>
          <ChildBlocks blocks={block.blocks} ed={ed} {...state} />
        </view>
      );
    case 'callout':
      return <CalloutEditor block={block} ed={ed} {...state} />;
    case 'details':
      return <DetailsEditor block={block} ed={ed} {...state} />;
    case 'code':
      return <CodeEditor block={block} isOpen={state.activeId === block.id} ed={ed} />;
    default:
      return <ObjectFrame block={block} ed={ed} {...state} />;
  }
}

const lowered = new WeakMap<EditorContext, WeakMap<SmallParts, EditorContext>>();
/** `ed` with these parts small; the same one each time, so a row that did not change is kept. */
export function edWith(ed: EditorContext, small: SmallParts | undefined): EditorContext {
  if (small === undefined || small === ed.renderCtx.small) return ed;
  let known = lowered.get(ed);
  if (!known) lowered.set(ed, (known = new WeakMap()));
  let own = known.get(small);
  if (!own) known.set(small, (own = { ...ed, renderCtx: withSmall(ed.renderCtx, small), coarseViewCtx: withSmall(ed.coarseViewCtx, small), pressCtx: withSmall(ed.pressCtx, small) }));
  return own;
}

/** The blocks a quote, callout, toggle or column holds, each as the editor draws any block. */
function ChildBlocks({ blocks, ed, ...state }: BlockState & { readonly blocks: readonly JinshuBlock[]; readonly ed: EditorContext }) {
  const { screen, isWhole, small, aim, load } = ed.renderCtx;
  const isLong = isMany(blocks, screen, isWhole);
  return (
    <Rows
      isLong={isLong}
      aim={aim}
      items={blocks}
      sizes={isLong ? sizesOf(blocks, screen, shapeOf, small) : undefined}
      load={load}
      isKept={child => stateIn(child, state).activeId !== null}
      keyOf={child => child.id}
      renderRow={(child, index, isAway) => (
        <ChildBlock
          key={child.id}
          block={child}
          spacing={blockTopSpacing(index > 0 ? blocks[index - 1].type : null, child.type)}
          placeholder={blocks.length === 1 ? jinshuText('@jinshu.editor.block.columnPlaceholder') : undefined}
          ed={isAway ? edWith(ed, ALL_SMALL) : ed}
          {...stateIn(child, state)}
        />
      )}
    />
  );
}

/** A nested block and, with a mouse, its actions at its end edge while it is pointed at or edited. */
function ChildBlock({ block, spacing, placeholder, ed, ...state }: BlockState & {
  readonly block: JinshuBlock;
  readonly spacing: string | undefined;
  readonly placeholder: string | undefined;
  readonly ed: EditorContext;
}) {
  const hovered = useLocal(false);
  const showMenu = ed.isDesktop && (hovered.value || state.activeId === block.id);
  // At rest a line of text is the child itself, with no view of its own around it.
  const isLine = state.activeId !== block.id && isTextLine(block);
  return (
    <view
      className={cx(spacing, isLine ? e.textBlock.base : b.container.child, state.picked?.ids.has(block.id) && e.block.picked)}
      onPointerEnter={ed.isDesktop ? () => hovered.set(true) : undefined}
      onPointerLeave={ed.isDesktop ? () => hovered.set(false) : undefined}
    >
      {isLine ? drawIdleText({ block, hit: state.hit, placeholder, ed }) : <EditableBlock block={block} placeholder={placeholder} ed={ed} {...state} />}
      {showMenu && (
        <view className={cx(b.container.menu, !hovered.value && e.gutter.quiet)}>
          <BlockMenu block={block} ed={ed} alignment="end" />
        </view>
      )}
    </view>
  );
}

/** The actions on a block, at any depth, in a menu that works them out only as it opens. */
export function BlockMenu({ block, ed, placement = 'bottom', alignment, onOpenChange }: { readonly block: JinshuBlock; readonly ed: EditorContext; readonly onOpenChange?: (open: boolean) => void; readonly placement?: 'top' | 'bottom'; readonly alignment?: 'end' }) {
  const isOpen = useLocal(false);
  const label = jinshuText('@jinshu.editor.blockMenu');
  return (
    <Menu label={label} size="sm" placement={placement} alignment={alignment} open={isOpen.value} onOpenChange={open => { isOpen.set(open); onOpenChange?.(open); if (!open) ed.focusField(block.id); }} items={isOpen.value ? ed.blockMenu(block) : []}>
      <Tooltip content={label} placement={placement}><IconButton label={label} icon="more-vertical" size="sm" keepFocus /></Tooltip>
    </Menu>
  );
}

// ---------------------------------------------------------------------------
// List
// ---------------------------------------------------------------------------

const numbersCache = new WeakMap<ListBlock, ReadonlyMap<string, number>>();
/** Each item's place among all the items of a list, the lists nested in it included, by which its field is named. */
function itemNumbers(list: ListBlock): ReadonlyMap<string, number> {
  let numbers = numbersCache.get(list);
  if (!numbers) numbersCache.set(list, (numbers = new Map(listRows(list).map((row, index) => [row.item.id, index + 1]))));
  return numbers;
}

const NO_STATE: BlockState = { activeId: null, activePart: null, selectedId: null, altOpenId: null, keysTurn: '', picked: undefined, uploads: undefined, hit: undefined };

/** What of `state` lies in one item: typing in an item renders no other. */
function itemState(rootId: string, item: ListItem, state: BlockState): BlockState {
  const blocks = item.blocks ?? [];
  const isOpen = state.activeId === rootId ? state.activePart !== null && holdsItem(item, state.activePart) : blocks.some(child => holdsBlock(child, state.activeId));
  const isSelected = blocks.some(child => holdsBlock(child, state.selectedId));
  const { hit } = state;
  const isHit = hit !== undefined && (holdsItem(item, hit.field.target.blockId) || blocks.some(child => holdsHit(child, hit.field.target.blockId)));
  const uploads = blocks.length > 0 ? state.uploads : undefined;
  const picked = state.picked && blocks.some(child => holdsBlock(child, state.picked!.parent!.id) || state.picked!.ids.has(child.id)) ? state.picked : undefined;
  if (!isOpen && !isSelected && !isHit && !uploads && !picked) return NO_STATE;
  return {
    activeId: isOpen ? state.activeId : null,
    activePart: isOpen ? state.activePart : null,
    selectedId: isSelected ? state.selectedId : null,
    altOpenId: isSelected ? state.altOpenId : null,
    keysTurn: isSelected ? state.keysTurn : '',
    picked,
    uploads,
    hit: isHit ? hit : undefined,
  };
}

/** Bulleted, numbered and task lists, the lists nested in their items included. */
function ListEditor({ block, ed, ...state }: BlockState & { readonly block: ListBlock; readonly ed: EditorContext }) {
  return drawItems(block, block.id, itemNumbers(block), ed, state);
}

/** The items of `list`; `rootId` is the outermost list, whose block the open field names. */
function drawItems(list: ListBlock, rootId: string, numbers: ReadonlyMap<string, number>, ed: EditorContext, state: BlockState): JSX.Element {
  const { screen, isWhole, small, aim, load } = ed.renderCtx;
  const isLong = isMany(list.items, screen, isWhole);
  const picked = state.picked?.list?.id === list.id ? state.picked.ids : undefined;
  return (
    <Rows
      isLong={isLong}
      id={elemId(ed, list.id)}
      role="list"
      className={r.list.base}
      aim={aim}
      items={list.items}
      sizes={isLong ? sizesOf(list.items, screen, shapeOf, small) : undefined}
      load={load}
      isKept={item => itemState(rootId, item, state).activeId !== null}
      keyOf={item => item.id}
      renderRow={(item, index, isAway) => (
        <ItemRow
          key={item.id}
          item={item}
          rootId={rootId}
          marker={list.style === 'task' ? null : list.style === 'ordered' ? `${(list.start ?? 1) + index}.` : '•'}
          number={numbers.get(item.id) ?? 0}
          numbers={item.blocks ? numbers : undefined}
          isPicked={picked?.has(item.id)}
          ed={isAway ? edWith(ed, ALL_SMALL) : ed}
          {...itemState(rootId, item, state)}
        />
      )}
    />
  );
}

function ItemRow({ item, rootId, marker, number, numbers, isPicked, ed, ...state }: BlockState & {
  readonly item: ListItem;
  readonly rootId: string;
  /** `null` for a task, which has its box. */
  readonly marker: string | null;
  readonly number: number;
  readonly numbers: ReadonlyMap<string, number> | undefined;
  /** Set while items of its list are selected. */
  readonly isPicked: boolean | undefined;
  readonly ed: EditorContext;
}) {
  const isOpen = state.activeId === rootId && state.activePart === item.id;
  const label = jinshuText('@jinshu.editor.block.editItem', { index: number, task: marker !== null ? 'no' : item.checked === true ? 'done' : 'open' });
  const isDone = item.checked === true;
  const { screen, isWhole, small, aim, load } = ed.renderCtx;
  const runs = runsIn(ed.renderCtx, item.id, foundRuns(item.runs, state.hit, { blockId: item.id }));
  const isLong = item.blocks !== undefined && isMany(item.blocks, screen, isWhole);
  const body = isOpen ? (
    <OpenField ed={ed} label={label} placeholder={jinshuText('@jinshu.editor.block.itemPlaceholder')} className={cx(b.list.input, r.paragraph.base)} />
  ) : (
    <button aria-label={fieldName(label, item.runs)} onClick={event => ed.openField(rootId, item.id, event)} className={item.blocks ? b.list.itemButton : b.list.itemAlone}>
      {drawRuns({ runs, opts: { blockId: item.id }, empty: jinshuText('@jinshu.editor.block.emptyItem'), className: cx(r.paragraph.base, isDone && b.list.checked, runs.length === 0 && b.list.empty) })}
    </button>
  );
  return (
    <view id={elemId(ed, item.id)} role="listitem" className={cx(b.list.item, isPicked && e.block.picked)}>
      {marker === null ? <TaskBox item={item} ed={ed} /> : <text aria-hidden={marker === '•'} className={r.list.marker}>{marker}</text>}
      {isOpen || item.blocks ? (
        <view className={b.list.body}>
          {body}
          {item.blocks && drawRows({
            aim,
            isLong,
            items: item.blocks,
            sizes: isLong ? sizesOf(item.blocks, screen, shapeOf, small) : undefined,
            load,
            isKept: child => stateIn(child, state).activeId !== null,
            keyOf: child => child.id,
            renderRow: (child, _, isAway) => (
              <view key={child.id} className={b.list.nested}>
                {child.type === 'list' && numbers ? drawItems(child, rootId, numbers, isAway ? edWith(ed, ALL_SMALL) : ed, state) : (
                  <ChildBlock block={child} spacing={undefined} placeholder={undefined} ed={isAway ? edWith(ed, ALL_SMALL) : ed} {...stateIn(child, state)} />
                )}
              </view>
            ),
          })}
        </view>
      ) : (
        body
      )}
      {isPicked !== undefined && ed.isCoarse && ed.renderPickCover(item.id, isPicked, 'item')}
    </view>
  );
}

function TaskBox({ item, ed }: { readonly item: ListItem; readonly ed: EditorContext }) {
  const checked = item.checked === true;
  return drawTaskBox({
    isDone: checked,
    label: nameOf(plainText(item.runs)) || jinshuText('@jinshu.editor.block.taskItem'),
    onToggle: next => ed.command([{ op: 'update', id: item.id, attributes: { checked: next }, noteWord: { key: '@jinshu.note.taskToggle' } }]),
  });
}

// ---------------------------------------------------------------------------
// Callout and toggle
// ---------------------------------------------------------------------------

const TONES: readonly CalloutTone[] = ['info', 'tip', 'warning', 'danger'];

/** A callout: its title and blocks edited in place, its tone in a menu at the title's end while it is worked in. */
function CalloutEditor({ block, ed, ...state }: BlockState & { readonly block: CalloutBlock; readonly ed: EditorContext }) {
  const hovered = useLocal(false);
  const toneName = jinshuText('@jinshu.calloutTone', { tone: block.tone });
  const titleClass = r.callout.title[block.tone];
  const hasTitle = holds(ed, 'callout', 'title');
  const showTones = state.activeId !== null || (ed.isDesktop && hovered.value);
  return (
    <view
      id={elemId(ed, block.id)}
      {...calloutName(block)}
      className={cx(r.callout.base, r.callout.tone[block.tone], b.callout.base)}
      onPointerEnter={ed.isDesktop ? () => hovered.set(true) : undefined}
      onPointerLeave={ed.isDesktop ? () => hovered.set(false) : undefined}
    >
      {!hasTitle ? (
        <text className={titleClass}>{toneName}</text>
      ) : state.activeId === block.id && state.activePart === 'title' ? (
        <OpenField ed={ed} label={jinshuText('@jinshu.editor.block.calloutTitle')} placeholder={toneName} className={cx(b.callout.title, titleClass)} />
      ) : (
        <button aria-label={fieldName(jinshuText('@jinshu.editor.block.calloutTitle'), block.title)} onClick={event => ed.openField(block.id, 'title', event)} className={b.callout.titleButton}>
          {/* As in the reader: without a title the tone names itself. */}
          {drawRuns({ runs: runsIn(ed.renderCtx, block.id, foundRuns(block.title ?? [], state.hit, { blockId: block.id, field: 'title' })), opts: { blockId: block.id }, className: titleClass, empty: toneName })}
        </button>
      )}
      <view className={r.callout.body}>
        <ChildBlocks blocks={block.blocks} ed={ed} {...state} />
      </view>
      {showTones && (
        <view className={b.callout.tones}>
          <Menu
            label={jinshuText('@jinshu.editor.block.calloutTone')}
            size="sm"
            alignment="end"
            items={[{
              type: 'radio',
              value: block.tone,
              keepOpen: false,
              options: TONES.map(tone => ({ value: tone, label: jinshuText('@jinshu.calloutTone', { tone }) })),
              onChange: tone => ed.command([{ op: 'update', id: block.id, attributes: { tone: tone as CalloutTone }, noteWord: { key: '@jinshu.note.editCallout' } }]),
            }]}
          >
            <Button label={toneName} endIcon="chevron-down" size="sm" variant="ghost" keepFocus />
          </Menu>
        </view>
      )}
    </view>
  );
}

/** A toggle, in the reader's geometry: the summary row with its chevron, then what it holds while it is open. */
function DetailsEditor({ block, ed, ...state }: BlockState & { readonly block: DetailsBlock; readonly ed: EditorContext }) {
  const open = useLocal(ed.wasOpen(block.id) ?? block.defaultOpen === true);
  const presses = ed.renderCtx.presses!;
  const show = (next: boolean) => {
    open.set(next);
    press(presses, block.id, next);
  };
  ed.holdToggle(block.id, { isOpen: () => open.value, set: show });
  // The caret, a selected block or a match inside shows it whatever the chevron says.
  const isWithin = (state.activeId !== null && state.activeId !== block.id) || (state.selectedId !== null && state.selectedId !== block.id) || (state.hit !== undefined && state.hit.field.target.field !== 'summary');
  const isOpen = open.value || isWithin;
  const summary = block.summary;
  return (
    <view id={elemId(ed, block.id)}>
      <view className={b.details.header}>
        {state.activeId === block.id && state.activePart === 'summary' ? (
          <view className={b.details.summary}>
            <OpenField ed={ed} label={jinshuText('@jinshu.editor.block.detailsSummary')} placeholder={jinshuText('@jinshu.editor.block.detailsSummaryPlaceholder')} className={b.details.summaryField} />
          </view>
        ) : (
          <button aria-label={fieldName(jinshuText('@jinshu.editor.block.detailsSummary'), summary)} onClick={event => ed.openField(block.id, 'summary', event)} className={b.details.summary}>
            {drawRuns({
              runs: runsIn(ed.renderCtx, block.id, foundRuns(summary, state.hit, { blockId: block.id, field: 'summary' })),
              opts: { blockId: block.id },
              className: cx(b.details.summaryText, summary.length === 0 && b.details.summaryEmpty),
              empty: jinshuText('@jinshu.editor.block.detailsSummaryPlaceholder'),
            })}
          </button>
        )}
        <button
          aria-label={jinshuText('@jinshu.editor.block.detailsToggle')}
          aria-expanded={isOpen}
          onClick={() => {
            if (isWithin && isOpen) ed.endEditing();
            show(!isOpen);
          }}
          className={b.details.toggle}
        >
          <Icon name="chevron-down" className={cx(b.details.chevron.base, isOpen && b.details.chevron.open)} />
        </button>
      </view>
      {isOpen && (
        <view className={cx(b.details.body, r.details.body)}>
          <ChildBlocks blocks={block.blocks} ed={ed} {...state} />
        </view>
      )}
    </view>
  );
}

// ---------------------------------------------------------------------------
// Code
// ---------------------------------------------------------------------------

/** A code block: the reader's frame until pressed, then its name, language and code as fields. */
function CodeEditor({ block, isOpen, ed }: { readonly block: CodeBlock; readonly isOpen: boolean; readonly ed: EditorContext }) {
  if (isOpen) return <OpenCode block={block} ed={ed} />;
  return (
    <view className={b.code.idle}>
      <CodeFrame block={block} id={elemId(ed, block.id)} testId={ed.testScope && `${ed.testScope}-block-${block.id}`} aim={ed.renderCtx.aim} isSmall={ed.renderCtx.small?.has(block.id)} />
      {/* Laid over the code: a press opens it wherever it lands. */}
      <button aria-label={jinshuText('@jinshu.editor.block.codeEdit')} onClick={() => ed.holdBlock(block.id)} className={b.code.hit} />
    </view>
  );
}

function OpenCode({ block, ed }: { readonly block: CodeBlock; readonly ed: EditorContext }) {
  const curFile = block.filename ?? '';
  const left = useLeft(block.id, ed);
  const langDraft = useFieldDraft(block.language, ed, block.id, left, 'language', text => text.trim() || 'text');
  const fileDraft = useFieldDraft(curFile, ed, block.id, left, 'filename', trimmed);
  const langEditor = useEditor();
  const fileEditor = useEditor();
  const codeDraft = useFieldDraft(block.code, ed, block.id, left, 'code');

  const { typed, alone, save } = useHeldField(ed, block.id, [langDraft, fileDraft, codeDraft], '@jinshu.note.editCode');
  const close = (event: { preventDefault(): void }) => {
    event.preventDefault();
    ed.stepOut();
  };
  const put = (edit: CodeEdit | null, isTyped = false) => {
    if (!edit) return;
    if (!isTyped && !alone()) return;
    ed.codeEditor.replaceRange(edit.start, edit.end, edit.text);
    ed.codeEditor.setSelection(edit.from, edit.to);
    ed.codeCaret.current = { ...ed.codeCaret.current, start: edit.from, end: edit.to };
  };
  ed.codeCaret.current.indent = step => put(indentCode(codeDraft.value, ed.codeCaret.current, step));
  return (
    <view id={elemId(ed, block.id)} className={cx(r.code.root, b.code.editing)}>
      <view className={r.code.header}>
        <view className={b.code.fields}>
          {holds(ed, 'code', 'filename') && (
            <>
              <input
                ref={fileEditor}
                onFocus={() => { ed.codeFocus.current = fileEditor; }}
                aria-label={jinshuText('@jinshu.editor.block.codeFilename')}
                value={fileDraft.value}
                {...ed.fieldCommands(() => fileDraft.value, alone)}
                placeholder={jinshuText('@jinshu.editor.block.codeFilenamePlaceholder')}
                onChange={(text, event) => typed(fileDraft, text, event)}
                onPaste={event => { ed.pasteInText(event, block.id, () => pasteFieldWords(event, () => fileDraft.value, text => typed(fileDraft, text), true, alone, ed.pasteTooLong)); }}
                onBlur={() => void save()}
                keys={{ Escape: close, Enter: event => { event.preventDefault(); ed.codeEditor.focus(); } }}
                className={b.code.filename}
              />
              <text aria-hidden className={r.code.lang}>·</text>
            </>
          )}
          {ed.format === 'markdown' && /\s/.test(langDraft.value.trim()) && (
            <text role="alert">{jinshuText('@jinshu.format.rule', { rule: 'codeLanguage' })}</text>
          )}
          <input
            ref={langEditor}
            onFocus={() => { ed.codeFocus.current = langEditor; }}
            aria-label={jinshuText('@jinshu.editor.block.codeLanguage')}
            value={langDraft.value}
            {...ed.fieldCommands(() => langDraft.value, alone)}
            placeholder={jinshuText('@jinshu.editor.block.codeLanguagePlaceholder')}
            onChange={(text, event) => typed(langDraft, text, event)}
            onPaste={event => { ed.pasteInText(event, block.id, () => pasteFieldWords(event, () => langDraft.value, text => typed(langDraft, text), true, alone, ed.pasteTooLong)); }}
            onBlur={() => void save()}
            keys={{ Escape: close, Enter: event => { event.preventDefault(); ed.codeEditor.focus(); } }}
            className={b.code.language}
          />
        </view>
      </view>
      <view className={b.code.body}>
        <view className={b.code.lines}>
          <view aria-hidden onLayout={ed.onFieldBuilt} className={e.textEditor.built} />
          <CodeLineNumbers count={codeDraft.value.split('\n').length} testId={ed.testScope && `${ed.testScope}-block-${block.id}-numbers`} />
          <textarea
            ref={ed.codeEditor}
            onFocus={() => { ed.codeFocus.current = ed.codeEditor; }}
            aria-label={jinshuText('@jinshu.editor.block.codeBody')}
            value={codeDraft.value}
            {...ed.fieldCommands(() => codeDraft.value, alone)}
            autoFocus
            rows={1}
            onChange={(text, event) => typed(codeDraft, text, event)}
            onPaste={event => { ed.pasteInText(event, block.id, () => pasteFieldWords(event, () => codeDraft.value, text => typed(codeDraft, text), false, alone, ed.pasteTooLong)); }}
            onSelectionChange={({ start, end }) => {
              ed.codeCaret.current = { ...ed.codeCaret.current, start, end };
            }}
            onBlur={() => void save()}
            keys={{
              Escape: close,
              ArrowUp: event => { if (event.edge === 'start' && ed.leaveBlock(block.id, -1)) event.preventDefault(); },
              ArrowDown: event => { if (event.edge === 'end' && ed.leaveBlock(block.id, 1)) event.preventDefault(); },
              Tab: event => { event.preventDefault(); put(indentCode(codeDraft.value, event.selection, 1)); },
              'Shift+Tab': event => { event.preventDefault(); put(indentCode(codeDraft.value, event.selection, -1)); },
              Enter: event => {
                const edit = breakCode(codeDraft.value, event.selection);
                if (!edit) return;
                event.preventDefault();
                put(edit, true);
              },
              Backspace: event => {
                if (codeDraft.value !== '') return;
                event.preventDefault();
                ed.emptyToText(block.id);
              },
            }}
            className={b.code.input}
          />
        </view>
      </view>
    </view>
  );
}

// ---------------------------------------------------------------------------
// Objects: selected as a whole before their own controls work
// ---------------------------------------------------------------------------

export type MediaBlockKind = 'image' | 'video' | 'audio' | 'file';
export const isMediaBlock = (block: JinshuBlock): block is Extract<JinshuBlock, { type: MediaBlockKind }> =>
  block.type === 'image' || block.type === 'video' || block.type === 'audio' || block.type === 'file';

const captionlessCache = new WeakMap<JinshuBlock, JinshuBlock>();
/** `block` without its caption, which the selected block's own caption field shows instead. */
function withoutCaption(block: JinshuBlock): JinshuBlock {
  if (!('caption' in block) || block.caption === undefined) return block;
  let shown = captionlessCache.get(block);
  if (!shown) {
    const { caption: _caption, ...rest } = block;
    captionlessCache.set(block, (shown = rest as JinshuBlock));
  }
  return shown;
}

/** Holds the keys of a block selected whole. */
function ObjectKeys({ block, ed, label }: { readonly block: JinshuBlock; readonly ed: EditorContext; readonly label: string }) {
  const field = useEditor();
  return (
    <BlockKeys
      field={field}
      label={label}
      keys={ed.selectionKeys(block)}
      history={ed.historyCommands()}
      canCopy
      onCopy={ed.copyPicked}
      onCut={ed.cutPicked}
      onReach={to => ed.reachObject(block.id, to)}
      onRemove={() => ed.deleteSelected(block.id)}
      onSpace={() => ed.selectionSpace(block)}
      onPaste={event => ed.pasteOnSelection(block, event)}
    />
  );
}

// Until the block is selected, a tap anywhere selects it so it cannot trigger a control.
// Once selected, its controls, caption and keyboard actions are available.
function ObjectFrame({ block, ed, ...state }: BlockState & { readonly block: JinshuBlock; readonly ed: EditorContext }) {
  const { isCoarse } = ed;
  const selected = state.selectedId === block.id;
  const upload = state.uploads?.[block.id];
  const media = isMediaBlock(block) ? block : null;
  const inPlace = media && selected ? captionField(block, ed.format) : null;
  const isCaptionOpen = selected && (state.altOpenId === block.id || (state.activeId === block.id && state.activePart === 'caption'));
  // A field of its own open: a table's cell.
  const isWithin = state.activeId === block.id;
  let body: JSX.Element;
  if (block.type === 'columns') {
    // A columns block's children stay editable whether or not it is selected.
    body = <ColumnsEditor block={block} ed={ed} {...state} />;
  } else if (!selected && isCoarse && !isWithin) {
    body = (
      <>
        <BlockBody block={block} ctx={ed.coarseViewCtx} />
        {/* Laid over the block, not around it: a table's scroll cannot sit inside a button. */}
        <button
          aria-label={objectName(block)}
          onClick={event => ed.pressBlock(block.id, event)}
          className={e.objectBlock.hit}
        />
      </>
    );
  } else if (block.type === 'table') {
    body = <TableEditor block={block} isActive={isWithin} activePart={isWithin ? state.activePart : null} hit={state.hit} ed={ed} />;
  } else if (!selected && media && block.type !== 'image') {
    body = <BlockBody block={block} ctx={ed.pressCtx} />;
  } else {
    body = <BlockBody block={inPlace === 'caption' ? withoutCaption(block) : block} ctx={ed.renderCtx} />;
  }
  const pct = upload ? Math.round(upload.ratio * 100) : 0;
  const replacing = upload !== undefined && upload.previewSrc !== undefined && !upload.failed;
  const previewSrc = replacing && ed.renderCtx.resolveSrc ? ed.renderCtx.resolveSrc(upload.previewSrc!) : upload?.previewSrc;
  return (
    <view className={e.objectBlock.base}>
      {/* First, so Tab goes on to the bar after it, and Shift+Tab comes back. */}
      {selected && !isCoarse && !isCaptionOpen && !isWithin && (
        <ObjectKeys
          key={`keys-${state.keysTurn}`}
          label={objectName(block)}
          block={block}
          ed={ed}
        />
      )}
      {selected && !isCoarse && (
        <view className={sel.anchor}>
          <view className={sel.float}>{ed.renderSelectionBar(block, 'float')}</view>
        </view>
      )}
      {body}
      {selected && <view aria-hidden className={e.objectBlock.selected} />}
      {replacing && (
        <view className={e.objectBlock.pending}>
          {block.type === 'image' && previewSrc && <image src={previewSrc} alt="" className={e.objectBlock.pendingPicture} />}
          <view aria-hidden className={e.objectBlock.pendingScrim} />
          <Progress label={jinshuText('@jinshu.editor.media.replacing')} value={pct} valueLabel={`${pct}%`} size="sm" className={e.objectBlock.pendingProgress} />
        </view>
      )}
      {inPlace && (block.type === 'image' || block.type === 'video') && (
        <MediaCaptionSlot block={block} field={inPlace} isOpen={isCaptionOpen} ed={ed} />
      )}
      {upload && !replacing && !upload.failed && (
        <Progress label={jinshuText('@jinshu.editor.uploading')} value={pct} valueLabel={`${pct}%`} size="sm" />
      )}
      {upload?.failed && (
        <view role="alert" className={e.objectBlock.failed}>
          <text className={e.objectBlock.failedText}>
            {jinshuText(upload.cutOff ? '@jinshu.editor.media.cutOff' : upload.previewSrc !== undefined ? '@jinshu.editor.media.replaceFailed' : '@jinshu.editor.media.uploadFailed')}
          </text>
          {ed.asksUploads && <Button label={jinshuText(upload.cutOff ? '@jinshu.editor.media.chooseAgain' : '@jinshu.view.retry')} size="sm" variant="tonal" onClick={() => ed.answerUpload(block.id, 'retry')} />}
          {ed.asksUploads && <Button label={jinshuText('@jinshu.editor.media.dismiss')} size="sm" variant="ghost" onClick={() => ed.answerUpload(block.id, 'leave-out')} />}
        </view>
      )}
    </view>
  );
}

// ---------------------------------------------------------------------------
// Columns
// ---------------------------------------------------------------------------

/** The column made wider than the rest, or null when they are equal (or widened some other way). */
export function wideColumnIndex(block: ColumnsBlock): number | null {
  const w = block.widths;
  if (!w || w.length !== block.columns.length) return null;
  const max = Math.max(...w);
  return w.filter(x => x === max).length === 1 && w.some(x => x !== max) ? w.indexOf(max) : null;
}

/** `block` with `count` columns; going down to two, the third column's blocks join the second, so nothing is lost. */
export function columnCountOps(block: ColumnsBlock, count: number): AnyJinshuOp[] {
  if (count === block.columns.length) return [];
  const cols =
    count > block.columns.length
      ? [...block.columns, { id: newBlockId('col'), blocks: [paragraph('')] }]
      : [block.columns[0], { ...block.columns[1], blocks: [...block.columns[1].blocks, ...block.columns.slice(2).flatMap(col => col.blocks)] }];
  const { widths: _widths, ...rest } = block;
  return [{ op: 'replace', id: block.id, blocks: [{ ...rest, columns: cols }], noteWord: { key: '@jinshu.note.columnCount', args: { count } } }];
}

/** Column `index` twice as wide as the others, or all equal for null. */
export function columnWidthOps(block: ColumnsBlock, index: number | null): AnyJinshuOp[] {
  return [{ op: 'update', id: block.id, attributes: { widths: index === null ? null : block.columns.map((_, i) => (i === index ? 2 : 1)) }, noteWord: { key: '@jinshu.note.columnWidths' } }];
}

/** Columns side by side, or stacked where there is no room, each holding blocks edited as anywhere else. */
function ColumnsEditor({ block, ed, ...state }: BlockState & { readonly block: ColumnsBlock; readonly ed: EditorContext }) {
  const env = useEnv();
  const isStacked = env.sizeClass === 'compact' || env.textScale >= 1.35;
  return (
    <view id={elemId(ed, block.id)} className={isStacked ? r.columns.stacked : r.columns.base}>
      {block.columns.map((col, index) => (
        <view key={col.id} id={elemId(ed, col.id)} className={r.columns.column} style={isStacked ? undefined : { flexGrow: block.widths?.[index] ?? 1, flexBasis: 0 }}>
          <ChildBlocks blocks={col.blocks} ed={ed} {...state} />
        </view>
      ))}
    </view>
  );
}

// ---------------------------------------------------------------------------
// Table
// ---------------------------------------------------------------------------

type LineSel = { readonly kind: 'row' | 'col'; readonly index: number } | null;
type LineLook = 'hidden' | 'idle' | 'selected' | 'doomed';

const ALIGN_ICON = {
  start: 'align-start',
  center: 'align-center',
  end: 'align-end',
} as const;

const lineOp = (id: string, kind: 'row' | 'col', rest: object, key: string): AnyJinshuOp =>
  ({ op: kind === 'row' ? 'table-row' : 'table-column', id, ...rest, noteWord: { key: `@jinshu.note.${key}` } }) as AnyJinshuOp;

/**
 * A table on the reader's frame and grid. A handle over each column and beside each row (on hover, or
 * always on touch) selects that line; a selected line, or an open cell, gets a compact toolbar floating
 * above the table, and hovering Delete tints the cells it would take.
 */
function TableEditor({ block, activePart, isActive, hit, ed }: {
  readonly block: TableBlock;
  readonly activePart: FieldPart;
  readonly isActive: boolean;
  readonly hit: FindHit | undefined;
  readonly ed: EditorContext;
}) {
  const root = useElement();
  const line = useLocal<LineSel>(null);
  const hovered = useLocal(false);
  const dangerHover = useLocal(false);
  const touch = ed.isCoarse;
  // Opening a cell, or editing elsewhere, lets go of the selected line.
  const selection = isActive && activePart === null ? line.value : null;
  const isDanger = dangerHover.value && selection !== null;
  const hasHeader = block.headerRow === true;
  const nCols = tableColumnCount(block);
  const nRows = block.rows.length;
  // Worded here, in render: the column is inserted from a handler, where `jinshuText` cannot run.
  const newColumnHeader = jinshuText('@jinshu.editor.seed.column', { column: nCols + 1 });

  const on = stableCallbacks(line, {
    selectLine: (kind: 'row' | 'col', index: number) => {
      ed.holdBlock(block.id);
      dangerHover.set(false);
      line.set(selection?.kind === kind && selection.index === index ? null : { kind, index });
    },
  });
  const insertCol = (index: number) => {
    ed.command([lineOp(block.id, 'col', { action: 'insert', index, header: hasHeader ? [{ text: newColumnHeader }] : [] }, 'columnInsert')]);
  };
  const insertRow = (index: number) => {
    const anchor = block.rows[index];
    ed.command([lineOp(block.id, 'row', { action: 'insert', ...(anchor ? { before: anchor.id } : {}) }, 'rowInsert')]);
  };
  const act = (run: () => unknown, next: LineSel) => () => {
    run();
    dangerHover.set(false);
    line.set(next);
    if (!next && !touch) root.focus();
  };
  const deleteButton = (label: string, op: AnyJinshuOp) => (
    <>
      <view aria-hidden className={b.table.toolbarSeparator} />
      <view onPointerEnter={() => dangerHover.set(true)} onPointerLeave={() => dangerHover.set(false)}>
        <Button label={label} startIcon="delete" size="sm" variant={isDanger ? 'destructive' : 'ghost'} onClick={act(() => ed.command([op]), null)} />
      </view>
    </>
  );

  let tools: JSX.Element | null = null;
  if (selection === null) {
    if (touch || activePart !== null) {
      tools = (
        <>
          <Button label={jinshuText('@jinshu.editor.block.addRowButton')} startIcon="add" size="sm" variant="ghost" keepFocus onClick={() => insertRow(nRows)} />
          <Button label={jinshuText('@jinshu.editor.block.addColumnButton')} startIcon="add" size="sm" variant="ghost" keepFocus onClick={() => insertCol(nCols)} />
        </>
      );
    }
  } else if (selection.kind === 'col') {
    const at = selection.index;
    const move = (to: number, key: string) => act(() => ed.command([lineOp(block.id, 'col', { action: 'move', index: at, toIndex: to }, key)]), { kind: 'col', index: to });
    tools = (
      <>
        <text className={b.table.toolbarLabel}>{jinshuText('@jinshu.editor.block.column', { index: at + 1 })}</text>
        {(['start', 'center', 'end'] as TableAlign[]).map(al => (
          <Tooltip key={al} content={jinshuText('@jinshu.editor.block.align', { align: al })} placement="bottom">
            <ToggleButton
              labelHidden
              label={jinshuText('@jinshu.editor.block.align', { align: al })}
              icon={ALIGN_ICON[al]}
              size="sm"
              variant="ghost"
              value={(block.align?.[at] ?? 'start') === al}
              onChange={() => {
                const align: TableAlign[] = Array.from({ length: nCols }, (_, i) => (i === at ? al : block.align?.[i] ?? 'start'));
                ed.command([{ op: 'update', id: block.id, attributes: { align }, noteWord: { key: '@jinshu.note.columnAlign' } }]);
              }}
            />
          </Tooltip>
        ))}
        <view aria-hidden className={b.table.toolbarSeparator} />
        <Button label={jinshuText('@jinshu.editor.block.insertLeft')} size="sm" variant="ghost" onClick={act(() => insertCol(at), { kind: 'col', index: at + 1 })} />
        <Button label={jinshuText('@jinshu.editor.block.insertRight')} size="sm" variant="ghost" onClick={act(() => insertCol(at + 1), selection)} />
        {at > 0 && <Button label={jinshuText('@jinshu.editor.block.moveLeft')} size="sm" variant="ghost" onClick={move(at - 1, 'columnBack')} />}
        {at < nCols - 1 && <Button label={jinshuText('@jinshu.editor.block.moveRight')} size="sm" variant="ghost" onClick={move(at + 1, 'columnForward')} />}
        {nCols > 1 && deleteButton(jinshuText('@jinshu.editor.block.deleteColumn'), lineOp(block.id, 'col', { action: 'delete', index: at }, 'columnDelete'))}
      </>
    );
  } else if (block.rows[selection.index]) {
    const at = selection.index;
    const row = block.rows[at];
    const isHeaderRow = hasHeader && at === 0;
    const first = hasHeader ? 1 : 0;
    const move = (to: number, beside: object, key: string) => act(() => ed.command([lineOp(block.id, 'row', { action: 'move', rowId: row.id, ...beside }, key)]), { kind: 'row', index: to });
    tools = (
      <>
        <text className={b.table.toolbarLabel}>{isHeaderRow ? jinshuText('@jinshu.editor.block.headerRow') : jinshuText('@jinshu.editor.block.row', { index: at - first + 1 })}</text>
        {!isHeaderRow && <Button label={jinshuText('@jinshu.editor.block.insertAbove')} size="sm" variant="ghost" onClick={act(() => insertRow(at), { kind: 'row', index: at + 1 })} />}
        <Button label={jinshuText('@jinshu.editor.block.insertBelow')} size="sm" variant="ghost" onClick={act(() => insertRow(at + 1), selection)} />
        {at > first && <Button label={jinshuText('@jinshu.editor.block.moveUp')} size="sm" variant="ghost" onClick={move(at - 1, { before: block.rows[at - 1].id }, 'rowUp')} />}
        {!isHeaderRow && at < nRows - 1 && <Button label={jinshuText('@jinshu.editor.block.moveDown')} size="sm" variant="ghost" onClick={move(at + 1, { after: block.rows[at + 1].id }, 'rowDown')} />}
        {!isHeaderRow && nRows - first > 1 && deleteButton(jinshuText('@jinshu.editor.block.deleteRow'), lineOp(block.id, 'row', { action: 'delete', rowId: row.id }, 'rowDelete'))}
      </>
    );
  }

  const resting: LineLook = touch || hovered.value || isActive ? 'idle' : 'hidden';
  const chosen: LineLook = isDanger ? 'doomed' : 'selected';
  const hitField = hit?.field.target.blockId === block.id ? hit.field.target.field : undefined;
  const hitRow = typeof hitField === 'object' ? hitField.cell[0] : undefined;
  return (
    <view
      ref={root}
      tabIndex={-1}
      role="group"
      aria-label={objectName(block)}
      className={b.table.root}
      onPointerEnter={touch ? undefined : () => hovered.set(true)}
      onPointerLeave={touch ? undefined : () => hovered.set(false)}
    >
      {tools && (
        <view className={b.table.toolbarDock}>
          <scroll className={b.table.toolbar}>
            <view role="toolbar" aria-label={jinshuText('@jinshu.blockType', { type: 'table' })} className={b.table.toolbarRow}>{tools}</view>
          </scroll>
        </view>
      )}
      <TableFrame
        table={block}
        role="grid"
        id={elemId(ed, block.id)}
        testId={ed.testScope && `${ed.testScope}-table-editor-${block.id}`}
        ctx={ed.renderCtx}
        isKept={row => activePart !== null && row.cells.some((_, col) => activePart === cellPart(row.id, col))}
        renderRow={(row, rowIndex, [from, to]) => {
          const isRowChosen = selection?.kind === 'row' && selection.index === rowIndex;
          const openAt = activePart === null ? -1 : row.cells.findIndex((_, col) => activePart === cellPart(row.id, col));
          return (
            <TableRowEditor
              key={row.id}
              table={block}
              row={row}
              rowIndex={rowIndex}
              from={from}
              to={to}
              openAt={openAt}
              rowLook={isRowChosen ? chosen : undefined}
              chosenColumn={selection?.kind === 'col' ? selection.index : -1}
              chosenLook={selection?.kind === 'col' ? chosen : undefined}
              resting={resting}
              hit={hitRow === row.id ? hit : undefined}
              foundAt={hitRow === row.id && typeof hitField === 'object' ? hitField.cell[1] : -1}
              onSelectLine={on.selectLine}
              ed={ed}
            />
          );
        }}
      />
    </view>
  );
}

/** One row, so typing in a cell renders no other row of a long table. */
function TableRowEditor({ table, row, rowIndex, from, to, openAt, rowLook, chosenColumn, chosenLook, resting, hit, foundAt, onSelectLine, ed }: {
  readonly table: TableBlock;
  readonly row: TableRow;
  readonly rowIndex: number;
  /** The columns drawn, `to` not among them. */
  readonly from: ColumnSpan[0];
  readonly to: ColumnSpan[1];
  /** The column whose cell is open, or -1. */
  readonly openAt: number;
  /** Set while the row is the selected line. */
  readonly rowLook: LineLook | undefined;
  readonly chosenColumn: number;
  readonly chosenLook: LineLook | undefined;
  readonly resting: LineLook;
  readonly hit: FindHit | undefined;
  /** The column of the match in it, or -1. */
  readonly foundAt: number;
  readonly onSelectLine: (kind: 'row' | 'col', index: number) => void;
  readonly ed: EditorContext;
}) {
  const isHeader = table.headerRow === true && rowIndex === 0;
  return (
    <view role="row" id={elemId(ed, row.id)} className={isHeader ? r.table.headerRow : r.table.row}>
      {drawColumns(table, row.cells.length, [from, to], col => {
        const cell = row.cells[col];
        const look = rowLook ?? (chosenColumn === col ? chosenLook : undefined);
        const flex = tableColumnFlex(table, col);
        return (
          <Cell
            key={col}
            id={col === foundAt ? elemId(ed, cellElement([row.id, col])) : undefined}
            tableId={table.id}
            part={cellPart(row.id, col)}
            runs={runsIn(ed.renderCtx, ed.renderCtx.small?.has(table.id) ? table.id : row.id, hit ? foundRuns(cell.runs, hit, { blockId: table.id, field: { cell: [row.id, col] } }) : cell.runs)}
            isHeader={isHeader}
            rowNumber={rowIndex + (table.headerRow === true ? 0 : 1)}
            column={col}
            align={table.align?.[col]}
            grow={flex.flexGrow}
            minWidth={flex.minWidth}
            isOpen={openAt === col}
            look={look}
            colHandle={rowIndex === 0 ? (chosenColumn === col && chosenLook ? chosenLook : resting) : undefined}
            rowHandle={col === 0 ? rowLook ?? resting : undefined}
            rowIndex={rowIndex}
            onSelectLine={onSelectLine}
            ed={ed}
          />
        );
      }, openAt, foundAt)}
    </view>
  );
}

/** The reader's cell, with the editor's handles laid over its padding so nothing moves. */
function Cell({ id, tableId, part, runs, isHeader, rowNumber, column, align, grow, minWidth, isOpen, look, colHandle, rowHandle, rowIndex, onSelectLine, ed }: {
  readonly id: string | undefined;
  readonly tableId: string;
  readonly part: string;
  readonly runs: readonly Inline[];
  readonly isHeader: boolean;
  readonly rowNumber: number;
  readonly column: number;
  readonly align: TableAlign | undefined;
  readonly grow: number;
  readonly minWidth: `${number}ch`;
  readonly isOpen: boolean;
  readonly look: LineLook | undefined;
  readonly colHandle: LineLook | undefined;
  readonly rowHandle: LineLook | undefined;
  readonly rowIndex: number;
  readonly onSelectLine: (kind: 'row' | 'col', index: number) => void;
  readonly ed: EditorContext;
}) {
  const at = { row: rowNumber, column: column + 1 };
  const role = isHeader ? 'columnheader' as const : 'gridcell' as const;
  const flex = { flexGrow: grow, flexBasis: 0, flexShrink: 0, minWidth };
  const closed = (own: { readonly id?: string; readonly style?: typeof flex; readonly className: string }) => (
    <button
      role={role}
      aria-selected={look !== undefined}
      aria-label={fieldName(jinshuText(isHeader ? '@jinshu.editor.block.editHeaderCell' : '@jinshu.editor.block.editCell', at), runs)}
      onClick={event => ed.openField(tableId, part, event)}
      {...own}
    >
      {drawRuns({
        runs,
        opts: { blockId: tableId },
        empty: isHeader ? jinshuText('@jinshu.editor.block.headerPlaceholder') : '\u200B',
        align,
        className: cx(isHeader ? r.table.cell.header : r.table.cell.text, runs.length === 0 && b.table.cellEmpty),
      })}
    </button>
  );
  // Most cells are only that, and a table has many.
  if (!isOpen && !look && !colHandle && !rowHandle) return closed({ id, style: flex, className: cx(r.table.cell.box, b.table.cellAlone) });
  return (
    <view
      role={isOpen ? role : undefined}
      id={id}
      style={flex}
      className={cx(r.table.cell.box, look && (look === 'doomed' ? b.table.cell.doomed : b.table.cell.selected), isOpen && b.table.cell.editing)}
    >
      {isOpen ? (
        <OpenField
          ed={ed}
          label={isHeader ? jinshuText('@jinshu.editor.block.headerCell', at) : jinshuText('@jinshu.editor.block.cell', at)}
          className={isHeader ? b.table.input.header : b.table.input.text}
          maxRows={6}
        />
      ) : (
        closed({ className: b.table.cellButton })
      )}
      {colHandle && (
        <button aria-pressed={colHandle === 'selected' || colHandle === 'doomed'} aria-label={jinshuText('@jinshu.editor.block.selectColumn', { index: column + 1 })} onClick={() => onSelectLine('col', column)} className={b.table.colHandle}>
          <view className={cx(b.table.handle.base, b.table.handle.col, b.table.handle[colHandle])} />
        </button>
      )}
      {rowHandle && (
        <button
          aria-pressed={rowHandle === 'selected' || rowHandle === 'doomed'}
          aria-label={isHeader ? jinshuText('@jinshu.editor.block.selectHeaderRow') : jinshuText('@jinshu.editor.block.selectRow', { index: rowNumber })}
          onClick={() => onSelectLine('row', rowIndex)}
          className={b.table.rowHandle}
        >
          <view className={cx(b.table.handle.base, b.table.handle.row, b.table.handle[rowHandle])} />
        </button>
      )}
    </view>
  );
}

// ---------------------------------------------------------------------------
// Media text
// ---------------------------------------------------------------------------

/**
 * Under selected media, its caption (or alt text) edited in place: the text as the reader shows it, or
 * a faint prompt while empty, a field once pressed. Enter and Escape keep the edit and hand back.
 */
function MediaCaptionSlot({ block, field, isOpen, ed }: {
  readonly block: ImageBlock | VideoBlock;
  readonly field: 'caption' | 'alt';
  readonly isOpen: boolean;
  readonly ed: EditorContext;
}) {
  const prompt = jinshuText(field === 'caption' ? '@jinshu.editor.media.addCaption' : '@jinshu.editor.media.addAlt');
  if (isOpen && field === 'alt' && block.type === 'image') return <AltField block={block} prompt={prompt} ed={ed} />;
  if (isOpen) return <OpenField ed={ed} label={jinshuText('@jinshu.editor.media.caption')} placeholder={prompt} className={b.caption.field} />;
  const alt = block.type === 'image' ? block.alt ?? '' : '';
  const caption = field === 'caption' && block.caption && block.caption.length > 0 ? block.caption : null;
  return (
    <button aria-label={caption || (field === 'alt' && alt) ? undefined : prompt} onClick={() => ed.openCaption(block.id)} className={b.caption.button}>
      {caption ? (
        drawRuns({ runs: caption, opts: { blockId: block.id }, className: r.media.caption })
      ) : field === 'alt' && alt ? (
        drawText(alt, r.media.caption)
      ) : (
        <text className={b.caption.prompt}>{prompt}</text>
      )}
    </button>
  );
}

/** An image's alt text, plain text and no field of the document's own words. */
function AltField({ block, prompt, ed }: { readonly block: ImageBlock; readonly prompt: string; readonly ed: EditorContext }) {
  const alt = useFieldDraft(block.alt ?? '', ed, block.id, useLeft(block.id, ed), 'alt', trimmed);
  const { typed, alone, save } = useHeldField(ed, block.id, [alt], '@jinshu.note.imageProps');
  const finish = () => {
    if (save() === 'refused') return;
    ed.holdSave(block.id, null);
    ed.closeCaption(block.id);
  };
  const keys = (event: { preventDefault(): void }) => {
    event.preventDefault();
    finish();
  };
  return (
    <input
      aria-label={jinshuText('@jinshu.editor.block.imageAlt')}
      value={alt.value}
      {...ed.fieldCommands(() => alt.value, alone)}
      placeholder={prompt}
      autoFocus
      onChange={(text, event) => typed(alt, text, event)}
      onPaste={event => { ed.pasteInText(event, block.id, () => pasteFieldWords(event, () => alt.value, text => typed(alt, text), true, alone, ed.pasteTooLong)); }}
      onBlur={finish}
      keys={{ Enter: keys, Escape: keys }}
      className={b.caption.field}
    />
  );
}

interface FieldDraft {
  readonly name: string;
  readonly value: string;
  /** What the block would hold of it. */
  readonly says: string;
  /** Whether it says something typed that the block does not hold. */
  readonly isNew: boolean;
  /** The revision the typing began at; undefined while nothing is typed. */
  readonly base: number | undefined;
  set(next: string, continuing: boolean): void;
  /** Takes in what changed in the block. False: nothing did, or the typed words stay over it. */
  follow(leaving?: boolean): boolean;
  isOverChange(): boolean;
  /** What is typed was sent: the field follows the block again. */
  settle(): void;
}

/**
 * The one way in for a field with words of a block's own: the editor can save it, and hears of each letter before it is drawn.
 * `alone` starts a paste or another edit of the text that is no typing, which is a step of its own.
 */
function useHeldField(ed: EditorContext, id: string, fields: readonly FieldDraft[], key: NoteWord['key']) {
  const isAlone = useRef(false);
  const fieldKey = (field: FieldDraft) => `${id}|${field.name}`;
  const changed = () => fields.filter(field => field.isNew);
  const draft = ({ name, value }: FieldDraft): DraftText => ({ blockId: id, fieldId: name, text: value, runs: value ? [{ text: value }] : [] });
  const typedOps = (typed: readonly FieldDraft[]): TypedOps => {
    const bases = typed.flatMap(({ base }) => base ?? []);
    const attributes = Object.fromEntries(typed.map(({ name, says }) => [name, says || (name === 'code' ? '' : null)]));
    return { base: bases.length ? Math.min(...bases) : undefined, ops: [{ op: 'update', id, attributes, noteWord: { key } }] };
  };
  const save = (): FlushResult => {
    for (const field of fields) field.follow(true);
    const pending = changed();
    for (const field of pending) {
      const { ops, base } = typedOps([field]);
      if (!ed.writeTyped(fieldKey(field), ops, base, draft(field))) return 'refused';
      field.settle();
    }
    return pending.length ? 'sent' : 'clean';
  };
  const held: HeldField = {
    save,
    follow: () => fields.map(field => field.follow()).some(Boolean),
    isOverChange: () => fields.some(field => field.isOverChange()),
    drafts: () => changed().map(draft),
    typed: () => {
      const pending = changed();
      return pending.length ? typedOps(pending) : null;
    },
  };
  const gone = useAbortSignal();
  const last = useRef<HeldField | null>(null);
  if (!last.current) gone.addEventListener('abort', () => {
    void Promise.resolve().then(() => ed.closeHeld(id, last.current!));
  }, { once: true });
  last.current = held;
  ed.holdSave(id, held);
  return {
    save,
    typed: (field: FieldDraft, text: string, event?: TextChangeEvent) => {
      const key = fieldKey(field);
      const continuing = ed.composing(key);
      ed.beforeTyping(key, event?.composing);
      field.set(text, continuing);
      ed.holdSave(id, held);
      if (isAlone.current && save() !== 'refused') ed.endStep();
      else ed.noteTyping();
      isAlone.current = false;
    },
    alone: () => {
      if (!ed.beginStep()) return false;
      ed.endStep();
      isAlone.current = true;
      return () => { isAlone.current = false; };
    },
  };
}

const trimmed = (text: string) => text.trim();

/** What was typed in block `id` and not saved when its row was last drawn elsewhere on the page. */
function useLeft(id: string, ed: EditorContext): TypedOps | null {
  const left = useRef<{ readonly typed: TypedOps | null } | null>(null);
  left.current ??= { typed: ed.heldField(id)?.typed() ?? null };
  return left.current.typed;
}

/**
 * A field's draft that follows the block until the person types: a change made elsewhere meanwhile
 * shows, and leaving the field does not write the old text back over it. `say` is what the block holds of a text.
 */
function useFieldDraft(drawn: string, ed: EditorContext, id: string, left: TypedOps | null, name: string, say = (text: string) => text): FieldDraft {
  const readRevision = () => ed.getRevision();
  const inWord = () => ed.composing(id + '|' + name);
  // What was drawn is older than the document right after a save.
  const written = () => {
    const block = ed.blockNow(id) as unknown as Record<string, unknown> | undefined;
    return block ? String(block[name] ?? '') : drawn;
  };
  const op = left?.ops[0];
  const typed = op?.op === 'update' ? op.attributes[name] : undefined;
  const draft = useLocal({ seed: drawn, text: typeof typed === 'string' ? typed : drawn, base: left?.base ?? readRevision() ?? 0 });
  // What is drawn no longer changes once the page closed, when the last words are still to be saved.
  const last = useRef(draft.value);
  const held = () => (draft.value === last.current ? draft.value : last.current);
  const hold = (next: typeof last.current) => {
    last.current = next;
    draft.set(next);
  };
  const isEdited = () => held().text !== held().seed;
  // A space at the end stays while the person types on, though the block has the words without it.
  const shown = () => {
    const now = written();
    return inWord() || isEdited() || say(held().text) === now ? held().text : now;
  };
  return {
    name,
    // Read as they are asked for: a letter is told before it is drawn.
    get value() {
      return shown();
    },
    get says() {
      return say(shown());
    },
    get isNew() {
      return isEdited() && say(shown()) !== written();
    },
    get base() {
      return isEdited() && held().base > 0 ? held().base : undefined;
    },
    set(next, continuing) {
      const { seed, base } = held();
      const from = isEdited() || continuing ? seed : written();
      hold({ seed: from, text: next, base: (isEdited() || continuing) && next !== from ? base : readRevision() ?? 0 });
      if (continuing && !inWord()) this.follow();
    },
    follow(leaving = false) {
      if (inWord() ? !leaving : !isEdited()) return false;
      const { seed, text } = held();
      const now = written();
      if (say(seed) === now) return false;
      const merged = ed.mergeDraft(say(seed), now, { blockId: id, fieldId: name, text, runs: [{ text }] }, leaving);
      if (merged === null) return false;
      hold({ seed: now, text: merged, base: readRevision() ?? 0 });
      return true;
    },
    isOverChange: () => isEdited() && say(held().seed) !== written(),
    settle: () => hold({ seed: shown(), text: shown(), base: readRevision() ?? 0 }),
  };
}

/**
 * The text a media block holds besides its caption, each field labeled: an image's alt text with what
 * it is for, audio's title, a file's name and description. Closing keeps what was typed.
 */
export function MediaTextDialog({ block, ed, onClose }: { readonly block: ImageBlock | AudioBlock | FileBlock; readonly ed: EditorContext; readonly onClose: () => void }) {
  const left = useLeft(block.id, ed);
  const name = block.type === 'image' ? 'alt' : block.type === 'audio' ? 'title' : 'name';
  const current = block.type === 'image' ? block.alt : block.type === 'audio' ? block.title : block.name;
  const first = useFieldDraft(current ?? '', ed, block.id, left, name, text => text.trim() || (block.type === 'file' ? block.name : ''));
  const description = useFieldDraft((block.type === 'file' && block.description) || '', ed, block.id, left, 'description', trimmed);
  const fields = block.type === 'file' ? [first, description] : [first];
  const { typed, alone, save } = useHeldField(ed, block.id, fields, block.type === 'image' ? '@jinshu.note.imageProps' : '@jinshu.note.mediaProps');
  const close = () => {
    if (save() === 'refused') return;
    ed.holdSave(block.id, null);
    onClose();
  };
  return (
    <Dialog
      open
      label={block.type === 'image' ? jinshuText('@jinshu.editor.block.imageAlt') : jinshuText('@jinshu.editor.media.info', { kind: block.type })}
      onOpenChange={open => { if (!open) close(); }}
      actions={<Button label={jinshuText('@jinshu.editor.done')} onClick={close} />}
    >
      <view className={b.mediaText.fields}>
        {fields.map(field => (
          <Field
            key={field.name}
            label={jinshuText(field === description ? '@jinshu.editor.block.fileDescription' : block.type === 'image' ? '@jinshu.editor.block.imageAlt' : block.type === 'audio' ? '@jinshu.editor.media.title' : '@jinshu.editor.media.fileName')}
            description={block.type === 'image' ? jinshuText('@jinshu.editor.media.altHint') : undefined}
          >
            {control => (
              <input
                aria-label={control['aria-label']}
                aria-describedby={control['aria-describedby']}
                value={field.value}
                {...ed.fieldCommands(() => field.value, alone)}
                autoFocus={field === first}
                placeholder={field === description ? jinshuText('@jinshu.editor.block.fileDescriptionPlaceholder') : undefined}
                onChange={(text, event) => typed(field, text, event)}
                onPaste={event => { ed.pasteInText(event, block.id, () => pasteFieldWords(event, () => field.value, text => typed(field, text), true, alone, ed.pasteTooLong)); }}
                className={e.link.text}
              />
            )}
          </Field>
        ))}
      </view>
    </Dialog>
  );
}
