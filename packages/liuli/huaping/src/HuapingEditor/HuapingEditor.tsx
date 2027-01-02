import { type Child, type Color, type ElementHandle, type PinchEvent, type PointerInputEvent, type PastedFile, copy as copyText, cx, useEditor, useEnv, useKeyCommand, useLocal, useRef, useTimer, haptics } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { IconButton } from '@liulidesign/core/IconButton';
import type { MenuEntry } from '@liulidesign/core/Menu';
import { type HuapingChannelAction, useHuapingChannel } from '../channel';
import { shownColor } from '../draw/color';
import { LASER_MS, type Trail, shone } from '../draw/laser';
import { shownBounds } from '../draw/svg';
import { type Act, type At, type Board, type Live, type Outcome, type Tool, advance, advanceStroke, begin, colorAt, elementAt, isPress, linkedAt, finish, idle, isOnWords, liveOf, pressedSelection, unlocked } from '../edit/act';
import { DEFAULT_STYLE, type Style, newId, newText, styleProblem } from '../edit/create';
import { type Clip, clipOf, clipTextWithin, cutOf, cutOps, parseClip, pasteOps } from '../edit/clipboard';
import { type SvgOptions, drawingToSvg } from '../draw/svg';
import { flowIn, flowOf } from '../edit/flowText';
import { sequenceIn, sequenceOf } from '../edit/sequenceText';
import { tableIn, tableOf } from '../edit/table';
import { addCopiesOps, addOps, alignOps, alikeTo, copied, deletePickedOps, distributeOps, flipOps, frameAround, groupOf, groupOps, lockOps, moveOps, orderOps, pickedWith, replaceOps, reshapeOps, resizeOps, shapesAroundOps, steppedOnly, styleOps, takenOffOps, textOps, turnOps, ungroupOps, withParts, withoutPoints, wordSizeOps, wordsAndShape, wordsInOps, wordsOutOps } from '../edit/edit';
import { isImage, wholeOf } from '../edit/crop';
import { handleFor, hasOwnPoints, pickedOf } from '../edit/handles';
import { arrowBetween, canGrow, connection, flowInto, growOps, grownFrom, grownTo } from '../edit/grow';
import { type Path, lineOf, newPath, pathLine, withPoint, withoutPoint } from '../edit/path';
import { elementFor, meantBy } from '../edit/recognize';
import { bindTarget } from '../geometry/binding';
import { type Box, boundsOf, boxOf, centerOf, contains, distance, grown, isLinear, middleOf, rotated, union } from '../geometry/box';
import { laidOut } from '../geometry/text';
import { isClosedRun, isTransparent } from '../geometry/outline';
import { huapingText } from '../i18n/text';
import { checkHeight } from '../internal/checkHeight';
import { epochNow } from '../internal/clock';
import { type Camera, type Inset, type Size, fitted, onDrawing, onScreen, panned, settledCamera, visibleBox, zoomStep, zoomedAt, isWithin } from '../internal/camera';
import type { HuapingFonts } from '../draw/marks';
import { KeyField } from '../internal/KeyField';
import { useLook } from '../internal/look';
import { bytesOf } from '../internal/messages';
import { usePicture } from '../internal/Picture';
import { OpenAt } from '../internal/OpenAt';
import { Reach } from '../internal/Reach';
import { Grid } from '../internal/Grid';
import { Sheet } from '../internal/Sheet';
import { NoDrawing } from '../internal/NoDrawing';
import { useSteady, useSteadyCalls, useSteadyLive } from '../internal/steady';
import { type Left, type LiveDrawing, useDrawing, useOthersUnsent, useUnsent } from '../internal/useDrawing';
import { useMeter } from '../internal/useMeter';
import { type PageCalls, usePageDrawing } from '../internal/usePageDrawing';
import { usePictures } from '../internal/usePictures';
import { ZoomBar } from '../internal/ZoomBar';
import { type HuapingEditorTool, type HuapingImageOptions, type HuapingNavHandle, readOnlyCalls, tellNav, useNavBoard, useNavPlace } from '../nav';
import { PAPER, PEN_WIDTHS, canHoldText, fontOf } from '../schema/defaults';
import { type DrawingOp, type PlainShape, isPlainShape, writtenIn } from '../schema/ops';
import { type Near, amongIn, labelIn, nearIn } from '../schema/near';
import { runRecipe } from '../schema/recipe';
import { type Sketch, SketchError, sketch } from '../schema/sketch';
import type { Drawing, DrawingElement, ImageElement, Point, Problem, TextElement } from '../schema/types';
import { isNearValue } from '../source/began';
import { report } from '../source/report';
import type { BoardProblem, KeptShape, PersonsHand, PictureChoice, Suggestion, WaitingKind } from '../source/types';
import { BesideSelection } from './BesideSelection';
import { type BoardActions, boardMenu } from './boardMenu';
import { SurfaceMenu } from './SurfaceMenu';
import { type Command, CommandDialog, chordText } from './CommandDialog';
import { FindBar } from './FindBar';
import { type Ghost, ghostOf } from '../source/ghost';
import { huapingEditorRecipe as r } from './HuapingEditor.recipe';
import { LETTERS, caps, ORDERS } from './keys';
import { HistoryBar } from './HistoryBar';
import { LeaveDialog } from './LeaveDialog';
import { ExportDialog } from './ExportDialog';
import { LinkDialog } from './LinkDialog';
import { Notices } from './Notices';
import { Overlay } from './Overlay';
import { SelectionBar, type SelectionBarProps } from './SelectionBar';
import { ShapesDialog } from './ShapesDialog';
import { ShortcutsDialog } from './ShortcutsDialog';
import { type Arrange, type ChangeStyle, type PaletteName, type ShownStyle, StylePanel, StyleRail, type StyleRows, colorsIn } from './StylePanel';
import { type FieldName, type HearField, TypedFields } from '../internal/typed';
import { TextBox } from './TextBox';
import { PhoneToolBar, ToolBar, tools } from './ToolBar';

export type { HuapingFonts } from '../draw/marks';
export { HuapingProvider, type HuapingChannelAction, type HuapingProviderProps } from '../channel';
export { type HuapingEditorTool, type HuapingImageOptions, type HuapingNavHandle, type HuapingNavState, useHuapingNav } from '../nav';


/** What an editor edits: a drawing of the app's sources, or one the page holds. */
export type HuapingEditorSubject =
  | {
      /** The page's `syncDrawing` action, which `HuapingSources.serve` answers in Logic: saving, agents and pictures go through it. Defaults to the one of a `HuapingProvider` around it. */
      channel?: HuapingChannelAction;
      /** Which drawing of the app's sources to edit. */
      drawingKey: string;
      /** The app's own buttons beside why the drawing cannot be shown, or that its stored file is gone: Open again. */
      recoveryActions?: Child;
      /** Questions your app asks in its own dialog. The editor does not ask these. Its save mark still shows that something waits. */
      appAsks?: readonly WaitingKind[];
      defaultDrawing?: never;
      onChange?: never;
      onOps?: never;
    }
  | {
      channel?: never;
      drawingKey?: never;
      recoveryActions?: never;
      appAsks?: never;
      /** A drawing the page holds, with no source behind it: one from `parseDrawing`, or a file's text; null while it loads. The editor keeps it from then on. An empty board by default. */
      defaultDrawing?: Drawing | string | null;
      /** Runs with the drawing after each change. A page action takes 64 KB, which is about 100 elements: give it `onOps` instead. */
      onChange?: (drawing: Drawing) => void;
      /** Runs with what changed, for a page action that keeps the drawing: `drawing = applyOps(drawing, ops, { lenient: true }).drawing`. A large change comes in several calls, each after the one before was answered; one that failed comes again. */
      onOps?: (ops: readonly DrawingOp[]) => void;
    };

/** Props of `HuapingEditor`. */
export type HuapingEditorProps = HuapingEditorSubject & {
  /** What the drawing is, for a screen reader: "Checkout flow". Defaults to the source label. */
  label?: string;
  /** Font families the page declares, for lettering in the drawing: `{ hand: 'Kalam, sans-serif' }`. Without one the system's fonts are used. */
  fonts?: HuapingFonts;
  /** Shows the drawing without letting it be changed; the laser is beside the zoom then. A source loaded with `readOnly` does the same. @default false */
  readOnly?: boolean;
  /** The tools offered, in this order, which is also that of their digit keys; Select stays, as everything goes back to it. All by default. */
  tools?: readonly HuapingEditorTool[];
  /** The tool in hand at first, one of `tools`. @default 'select' */
  defaultTool?: Exclude<HuapingEditorTool, 'image'>;
  /** How things are drawn until the person chooses otherwise: `{ strokeColor: '#1971c2', roughness: 0 }`. */
  defaultStyle?: Partial<Style>;
  /** Whether the grid shows, and holds what is drawn, until the person chooses otherwise. By default as the file says. */
  defaultGrid?: boolean;
  /** Whether the board shows its tools. Give false when the page has its own, through `nav`. @default true */
  hasToolbar?: boolean;
  /** Whether the board shows its Undo and Redo buttons. Give false when the page has its own, through `nav`. @default true */
  hasUndo?: boolean;
  /** Whether the board shows its export and picture copy commands. Give false when the page has its own, through `nav`. @default true */
  hasExport?: boolean;
  /** Whether the board shows its style panel. Give false when the page has its own, through `nav`. @default true */
  hasStylePanel?: boolean;
  /** The app's own buttons at the end of the top: Share, Export. Small ghost `IconButton`s sit best. */
  toolbarActions?: Child;
  /** An element to open at, once: where an agent's change landed (a tool result's `page`). The view then goes where the person moves it. */
  openAt?: string;
  /** Returns rows for the menu and command search, with `MenuEntry` from `@liulidesign/core/Menu`. The board passes an empty selection for its own menu and offers no rows on a read-only board. */
  elementMenu?: (selected: readonly DrawingElement[]) => readonly MenuEntry[];
  /** Whether the board shows its zoom controls. Give false when the page has its own, through `nav`. @default true */
  hasZoomBar?: boolean;
  /** From `useHuapingNav()`: moves the view, picks tools and undoes from the page's own buttons, and tells where the board stands. */
  nav?: HuapingNavHandle;
  /** Runs when the person selects something else, with the ids; a label counts as its shape. */
  onSelectedIdsChange?: (ids: readonly string[]) => void;
  /** Opens an element's link: from its menu, or with a press where the board is only read. Without it links can be set but not followed here. */
  onLinkClick?: (href: string, details: { readonly elementId: string }) => void;
  /** Asks before Back or Home leaves changes that nothing has saved: a source without `save`, or a `defaultDrawing` without `onChange` or `onOps`, always has some. @default true */
  confirmLeave?: boolean;
  /** Its height, and its place in the page: `grow`. */
  className?: string;
  'data-testid'?: string;
};

interface Typing {
  /** Stays the same until the field closes, whatever its words are on by then. */
  readonly field: string;
  /** The text or the shape typed on; null for a new text. */
  readonly id: string | null;
  /** Where the words go when there is nothing to put them on, or no longer. */
  readonly x: number;
  readonly y: number;
  /** The words there were when it began. */
  readonly was: string;
  /** How wide the lines of a new text get, when it was dragged out. */
  readonly width?: number;
  /** Chosen while typing, for words that are not on the drawing yet. */
  readonly color?: string;
}

/** What was copied last, on any board of this page. */
let clip: Clip | null = null;
/** The words that went to the system's clipboard with it. */
let clipWords = '';
/** What Logic keeps it as; empty while Logic does not have it. */
let clipName = '';
/** The system's clipboard did not take it: a paste that brings nothing means this. */
let isClipHere = false;
const dropClip = () => {
  clip = null;
  clipWords = clipName = '';
  isClipHere = false;
};
/** The clipboard takes 2 MiB of text. */
const MOST_COPIED = 2_097_152;
/** Words that stand for a selection too large for the system's clipboard. */
const standInFor = (own: Clip) => `${huapingText('@huaping.selected', { count: own.elements.length })} [huaping:${newId()}]`;
const STAND_IN = /\[huaping:[\w-]+\]$/;
/** The look that was copied last. */
let copiedLook: ShownStyle | null = null;
/** A file may name its colors, and what is written is hex. */
const inHex = (look: ShownStyle): ShownStyle => ({ ...look, ...Object.fromEntries((['strokeColor', 'backgroundColor', 'textColor'] as const).flatMap(name => (look[name] ? [[name, shownColor(look[name], false)]] : []))) });
const cornersOf = (arrowKind: ShownStyle['arrowKind'], rounded: boolean | undefined) =>
  arrowKind ? { elbowed: arrowKind === 'elbow', rounded: arrowKind === 'curved' } : rounded === undefined ? {} : { rounded };
/** As many pictures as Logic takes at once. */
const MOST_FILES = 20;
/** Between a pasted picture and the words that came with it. */
const UNDER_PICTURE = 24;
/** Words longer than this share of the board's width wrap when they are pasted. */
const PASTED_WIDTH = 0.5;
/** Letters smaller than this on screen cannot be read. */
const LEAST_LETTER = 12;
/** On screen, the longer side of a change that is looked at. */
const LEAST_SEEN = 48;
/** A keyboard on the screen is higher than the bar of shortcuts a real one brings. */
const SCREEN_KEYBOARD = 120;

/** Steps of one held arrow key are undone together. */
const NUDGES_MS = 800;
/** A key heard this long after it was pressed waits for others behind it. */
const NUDGE_LATE_MS = 40;
/** Without a selection the arrows move the paper, on screen. */
const PAPER_STEP = 48;

/** Fewer points than this before a second finger lands are the first finger of a pinch. */
const STRAY_POINTS = 10;
/** Words that are typed are on the drawing, and so in its draft, this long after at most. */
const TAKE_WORDS_MS = 1000;
/** How far a finger may slip on a link and still open it. */
const LINK_SLIP = 8;
const DIGITS = ['1', '2', '3', '4', '5', '6', '7', '8', '9', '0'] as const;
/** Tools that Enter uses in the middle of the view. */
const PLACED: ReadonlySet<Tool> = new Set<Tool>(['rectangle', 'diamond', 'ellipse', 'stickynote', 'text', 'frame']);
/** One placed over another goes this much aside. */
const STACK_STEP = 24;
const nobody: ReadonlySet<string> = new Set();
const none: readonly string[] = [];
const noElements: readonly DrawingElement[] = [];
/** From the bars to the edge of the board. */
const EDGE = 12;
/** Undo, redo, save and the longest word on how the drawing is saved. */
const HISTORY_WORDS = 264;
/** Undo, redo and save as icons at a large text size. */
const HISTORY_ICONS = 192;
/** Of the toolbar until it is laid out. */
const USUAL_TOOLS = 708;
/** A board lower than this gives the room of the hint to the drawing. Large words count for more. */
const LEAST_FOR_HINT = 200;
/** Of a phone's board that holds Find and the bar of what is selected. */
const LEAST_FOR_BOTH = 320;
const isFrame = ({ type }: DrawingElement) => type === 'frame' || type === 'magicframe';
const takesWords = (element: DrawingElement) => element.type === 'text' || isFrame(element) || canHoldText(element);
type Layout = 'phone' | 'middle' | 'wide';
/** A row of every tool needs the first; a panel beside the drawing the last. For fingers a smaller tablet keeps more tools behind More, up to the third. */
const MIDDLE = 728;
const SMALL_TABLET = 600;
const ROOMY_TABLET = 680;
const WIDE = 1120;
/** A pointer that has not moved for so long is looking at what it does. */
const RESTING_MS = 100;
/** A touch this soon after a pinch is the finger the pinch left behind. */
const AFTER_PINCH_MS = 500;
/** A stroke whose end is held still this long becomes the shape it was meant to be. */
const HOLD_MS = 550;
/** A hand held still wanders no further than this. */
const HOLD_SLIP = 5;
/** Within this a slider that moves again is still at the same change. */
const LATE_MS = 1000;
/** Places the laser went to nearer than this on screen are one. */
const LASER_STEP = 1.5;
/** Two fingers that touch and lift within this time, and as good as in place, undo. */
const TAP_MS = 300;
const TAP_SLIP = 12;
/** Whether two states of a picture show the same part of it at the same place. */
const isCutAs = (a: ImageElement, b: ImageElement) => (['x', 'y', 'width', 'height', 'crop'] as const).every(key => isNearValue(a[key], b[key]));
/** What makes something new: no key takes it away while it is drawn. */
const MAKES: ReadonlySet<string> = new Set(['shape', 'line', 'stroke', 'text']);
/** So long after the pen, two touches are the hand that comes to rest. */
const PALM_MS = 1500;
const TAP_SPREAD = 0.06;
/** How long the board says what a hand did. */
const TOLD_MS = 2500;
/** A hand that comes to rest slides no further than this, in px. */
const HAND_SLIP = 48;
/** A hand at rest stirs no more than this; fingers that mean it are past it at once. */
const REST_SLIP = 8;
const REST_SPREAD = 1.04;
/** A pinch in place can spread without moving its center. */
const HAND_SPREAD = 1.5;
const isSame = (a: ReadonlySet<string>, b: ReadonlySet<string>) => a === b || (a.size === b.size && [...a].every(id => b.has(id)));

const rowsFor = (picked: readonly DrawingElement[], tool: Tool, elements: readonly DrawingElement[]): StyleRows => {
  const kinds = new Set(picked.length ? picked.map(({ type }) => type as string) : [tool === 'pen' ? 'freedraw' : tool]);
  const has = (...types: string[]) => types.some(type => kinds.has(type));
  const isShape = has('rectangle', 'diamond', 'ellipse');
  const isClosedLine = (element: DrawingElement) => element.type === 'line' && isClosedRun(element.points);
  const holdsWords = picked.length > 0 && picked.every(element => !isLinear(element) && labelIn({ elements }, element.id) !== undefined);
  return {
    hasColor: !kinds.has('image') || kinds.size > 1,
    hasFill: isShape || has('stickynote') || picked.some(isClosedLine),
    hasStroke: isShape || has('arrow', 'line'),
    hasCorners: has('rectangle', 'diamond', 'line', 'image'),
    hasText: isShape || has('text', 'stickynote', 'arrow'),
    hasTextColor: picked.some(element => element.type !== 'text' && labelIn({ elements }, element.id) !== undefined),
    hasAlign: holdsWords || (kinds.size === 1 && kinds.has('text')),
    hasVertical: holdsWords,
    hasArrow: has('arrow'),
    isPen: has('freedraw') && !isShape,
  };
};

/** An element's part of the style: only what means something for its kind. */
function lookOf(element: DrawingElement, elements: readonly DrawingElement[]): ShownStyle {
  const label = element.type === 'text' ? element : labelIn({ elements }, element.id);
  const { strokeColor, backgroundColor, fillStyle, strokeWidth, strokeStyle, roughness, opacity, type } = element;
  const isShape = type === 'rectangle' || type === 'diamond' || type === 'ellipse';
  const isLine = type === 'arrow' || type === 'line';
  return {
    opacity,
    ...(type === 'image' ? {} : { strokeColor }),
    ...(isShape || type === 'stickynote' || (element.type === 'line' && isClosedRun(element.points)) ? { backgroundColor, fillStyle } : {}),
    ...(isShape || isLine ? { strokeWidth, strokeStyle, roughness } : type === 'freedraw' ? { strokeWidth } : {}),
    ...(type === 'rectangle' || type === 'diamond' || type === 'line' || type === 'image' ? { rounded: element.roundness !== null } : {}),
    ...(label && label !== element ? { textColor: label.strokeColor } : {}),
    ...(label ? { fontSize: label.baseFontSize ?? label.fontSize, fontFamily: fontOf(label.fontFamily).role } : {}),
    ...(label && !isLinear(element) ? { textAlign: label.textAlign, ...(label === element ? {} : { verticalAlign: label.verticalAlign }) } : {}),
    ...(element.type === 'arrow' ? { arrowKind: element.elbowed ? 'elbow' : element.roundness ? 'curved' : 'straight', startArrowhead: element.startArrowhead, endArrowhead: element.endArrowhead } : {}),
  };
}

/** The style the panel shows: what all that is picked agrees on, over what is drawn next. */
function styleOf(picked: readonly DrawingElement[], elements: readonly DrawingElement[], style: Style): ShownStyle {
  const shown: Record<string, unknown> = { ...style, arrowKind: style.elbowed ? 'elbow' : style.rounded ? 'curved' : 'straight' };
  const seen = new Set<string>();
  for (const element of picked)
    for (const [name, value] of Object.entries(lookOf(element, elements))) {
      if (!seen.has(name)) shown[name] = value;
      else if (shown[name] !== value) shown[name] = undefined;
      seen.add(name);
    }
  return shown;
}

/** A style from the app's code without what cannot be drawn, which the log names. */
function soundStyle(style: Partial<Style>, from: string): Partial<Style> {
  return Object.fromEntries(Object.entries(style).filter(([key, value]) => {
    if (value === undefined) return false;
    const wrong = key in DEFAULT_STYLE ? styleProblem(key, value) : `there is no "${key}"; it takes ${Object.keys(DEFAULT_STYLE).join(', ')}.`;
    if (wrong) report(`\`${from}\` holds something that cannot be drawn`, wrong);
    return !wrong;
  }));
}

/** A hand-drawn drawing, edited: shapes, arrows, notes, pen, text and pictures, with an agent's suggestions to review. */
export function HuapingEditor(props: HuapingEditorProps) {
  useNavPlace(props.nav);
  return props.drawingKey === undefined ? <PageBoard {...props} /> : <LiveBoard key={props.drawingKey} {...props} drawingKey={props.drawingKey} />;
}

type OwnProps = Omit<HuapingEditorProps, keyof HuapingEditorSubject> & Pick<HuapingEditorProps, 'recoveryActions'>;

/** What the board does when the drawing changes from outside its own hands. */
interface BoardEvents {
  added: (ids: readonly string[]) => void;
  changed: () => void;
  history: (history: { readonly canUndo: boolean; readonly canRedo: boolean }) => void;
  clipboard: (text: string | null, picture?: PastedFile, kept?: string) => void;
  takeWords: () => void;
  hand: (hand: PersonsHand) => void;
  shapes: (all?: readonly KeptShape[]) => void;
  leave: () => void;
}
const isPictureChoice = (value: unknown): value is PictureChoice => {
  const { type, scale, hasBackground, dark } = (value ?? {}) as Partial<PictureChoice>;
  return ['png', 'svg', 'file'].includes(type!) && [1, 2, 3].includes(scale!) && typeof hasBackground === 'boolean' && typeof dark === 'boolean';
};
const elementsWith = (elements: readonly DrawingElement[], ids: ReadonlySet<string>) => {
  const all = withParts(elements, ids);
  return elements.filter(({ id }) => all.has(id));
};
const FINGER = { draws: 'both', moves: 'pen' } as const;

/** What was kept, less what no board can draw with, under what was chosen since. */
function soundHand(kept: PersonsHand, since: PersonsHand = {}): PersonsHand {
  const look = Object.entries(kept.style ?? {}).filter(([key, value]) => key in DEFAULT_STYLE && !styleProblem(key, value));
  const width = kept.penWidth !== undefined && !styleProblem('strokeWidth', kept.penWidth) ? kept.penWidth : undefined;
  return {
    ...(width === undefined ? {} : { penWidth: width }),
    ...(typeof kept.isLineRound === 'boolean' ? { isLineRound: kept.isLineRound } : {}),
    ...(typeof kept.keepsTool === 'boolean' ? { keepsTool: kept.keepsTool } : {}),
    ...(typeof kept.hasGrid === 'boolean' ? { hasGrid: kept.hasGrid } : {}),
    ...(kept.finger && kept.finger in FINGER ? { finger: kept.finger } : {}),
    ...(isPictureChoice(kept.picture) ? { picture: kept.picture } : {}),
    ...since,
    style: { ...Object.fromEntries(look), ...since.style },
  };
}

const quiet: BoardEvents = { added: () => {}, changed: () => {}, history: () => {}, clipboard: () => {}, takeWords: () => {}, hand: () => {}, shapes: () => {}, leave: () => {} };

function PageBoard({ defaultDrawing, onChange, onOps, channel: _none, drawingKey: _key, appAsks: _asks, ...props }: OwnProps & { defaultDrawing?: Drawing | string | null; channel?: never; drawingKey?: never; appAsks?: never } & PageCalls) {
  const events = useRef<BoardEvents>(quiet);
  const live = usePageDrawing(defaultDrawing, { onChange, onOps }, { onChanged: () => events.current.changed(), onHistory: history => events.current.history(history), onLeave: () => events.current.leave() });
  if (live.drawing) return <Board {...props} live={live} drawing={live.drawing} events={events} />;
  return <Waiting live={live} className={props.className} testId={props['data-testid']} />;
}

/** The board without what the page asks itself; `waits` when there is any. */
function withoutAsked<Live extends LiveDrawing>(live: Live, appAsks: readonly WaitingKind[]): Live & { readonly waits: boolean } {
  const { state, suggestions } = live;
  const hidden = {
    conflict: state?.conflictId !== undefined && { conflictId: undefined },
    'unread-draft': state?.unreadDraftId !== undefined && { unreadDraftId: undefined },
    'restored-draft': state?.restoredDraftId !== undefined && { restoredDraftId: undefined },
    suggestion: suggestions.length > 0 && {},
  } satisfies Record<WaitingKind, object | false>;
  const asked = appAsks.flatMap(kind => hidden[kind] || []);
  if (!asked.length) return { ...live, waits: false };
  return { ...live, waits: true, state: state && Object.assign({}, state, ...asked), ...(appAsks.includes('suggestion') ? { suggestions: [] } : {}) };
}

function LiveBoard({ channel, drawingKey, appAsks = [], ...props }: OwnProps & { channel?: HuapingChannelAction; drawingKey: string; appAsks?: readonly WaitingKind[] }) {
  const events = useRef<BoardEvents>(quiet);
  const action = useHuapingChannel(channel);
  const hand = useRef<PersonsHand>({});
  const board = useDrawing(action, drawingKey, 'editor', { onAdded: ids => events.current.added(ids), onShapes: all => events.current.shapes(all), onChanged: () => events.current.changed(), onHistory: history => events.current.history(history), onClipboard: (...found) => events.current.clipboard(...found), onHand: kept => {
    hand.current = kept;
    // Before the board is there, it begins with it.
    events.current.hand(kept);
  }, onTakeWords: () => events.current.takeWords(), onLeave: () => events.current.leave() });
  const others = useOthersUnsent(action, drawingKey, board);
  const live = withoutAsked({ ...board, hasUnsent: board.hasUnsent || others.keys.length > 0, save: async () => (await board.save()) && !others.isAny() }, appAsks);
  return (
    <>
      {live.drawing ? <Board key={drawingKey} {...props} live={live} kept={hand.current} drawing={live.drawing} events={events} /> : <Waiting live={live} recoveryActions={props.recoveryActions} className={props.className} testId={props['data-testid']} />}
      {others.keys.map(key => <Unsent key={`unsent ${key}`} action={action} drawingKey={key} onDone={(left, problem) => others.done(key, left, problem)} />)}
    </>
  );
}

function Unsent({ action, drawingKey, onDone }: { action: HuapingChannelAction; drawingKey: string; onDone: (left: Left | null, problem: BoardProblem | null) => void }) {
  useUnsent(action, drawingKey, onDone);
  return null;
}

function Waiting({ live, recoveryActions, className, testId }: { live: LiveDrawing; recoveryActions?: Child; className?: string; testId?: string }) {
  return (
    <view className={cx(r.root.base, className)} data-testid={testId}>
      <NoDrawing live={live} actions={recoveryActions} />
    </view>
  );
}

type BoardProps = OwnProps & {
  readonly live: LiveDrawing & { /** Something waits that the page asks about. */ readonly waits?: boolean };
  /** What the person drew with last, once it is known. */
  readonly kept?: PersonsHand;
  readonly drawing: Drawing;
  readonly events: { current: BoardEvents };
};

function useSuggestion(suggestions: readonly Suggestion[]) {
  const cursor = useRef({ items: suggestions, index: 0 });
  const turn = useLocal(0);
  void turn.value;
  const { items, index } = cursor.current;
  if (items !== suggestions) {
    // When the current one leaves, follow the old order to the next one still waiting.
    const places = new Map(suggestions.map(({ id }, i) => [id, i]));
    let next: number | undefined;
    for (let i = 0; i < items.length && next === undefined; i++) next = places.get(items[(index + i) % items.length].id);
    cursor.current = { items: suggestions, index: next ?? 0 };
  }
  const go = (by: number) => {
    cursor.current.index = (cursor.current.index + by + suggestions.length) % suggestions.length;
    turn.set(turn.value + 1);
  };
  return { index: cursor.current.index, go };
}

function Board({ live, kept = {}, drawing: own, events, label = live.state?.label, fonts, readOnly: isOnlyRead = false, tools: offers, defaultTool = 'select', defaultStyle, defaultGrid, hasToolbar = true, hasUndo = true, hasExport = true, hasStylePanel = true, recoveryActions, toolbarActions, elementMenu, hasZoomBar = true, nav, openAt, onSelectedIdsChange, onLinkClick, confirmLeave = true, className, 'data-testid': testId }: BoardProps) {
  const env = useEnv();
  const isCoarse = env.pointer === 'coarse';
  /** The stored drawing of a conflict is shown in place of the person's. */
  const source = useSteadyLive(live);
  /** The conflict whose stored drawing is shown: the next one begins with the person's own. */
  const remoteOf = useLocal<string | null>(null);
  const remote = remoteOf.value !== null && source.state?.conflictId === remoteOf.value ? source.remote : null;
  const drawing = remote ?? own;
  const { look, shapes } = useLook(drawing, fonts);
  const { pictures, count, isComing } = usePictures(drawing);
  const meter = useMeter(look.fonts);
  const { elements } = drawing;
  const isShut = isOnlyRead || source.isGone || remote !== null;
  const readOnly = isShut || source.state?.readOnly === true;

  const size = useLocal({ width: 0, height: 0 });
  // Null until the person moves or draws: the whole drawing is shown.
  const camera = useLocal<Camera | null>(null);
  const picks = useLocal<string[]>([]);
  const scope = useLocal<string | null>(null);
  /** A finger picks several things one by one, while there are any. */
  const several = useLocal(false);
  /** The points picked of the one line that is selected, for as long as it has as many. */
  const linePoints = useLocal<{ readonly id: string; readonly count: number; readonly at: readonly number[] } | null>(null);
  /** The look that a press gives to what it hits, until the person is done. */
  const brush = useLocal<Partial<Style> | null>(null);
  const wanted = (offers ?? tools).filter((each): each is Tool => each !== 'image');
  const offered: readonly Tool[] = wanted.includes('select') ? wanted : ['select', ...wanted];
  const chosen = useLocal<Tool>(offered.includes(defaultTool) ? defaultTool : 'select');
  const given = useRef<Partial<Style> | null>(null);
  const before = useRef<PersonsHand | null>(null);
  before.current ??= soundHand(kept);
  if (!given.current) {
    given.current = soundStyle(defaultStyle ?? {}, 'defaultStyle');
    if (!offered.includes(defaultTool)) report('`defaultTool` is not offered', `"${defaultTool}" is not in \`tools\`; the board starts with "select".`);
  }
  const style = useLocal<Style>({ ...DEFAULT_STYLE, ...given.current, ...before.current.style });
  // A pen line as wide as a shape's looks like a marker.
  const penWidth = useLocal<number>(before.current.penWidth ?? given.current.strokeWidth ?? PEN_WIDTHS[1]);
  // A line is mostly a border or a zigzag, whose corners are meant; what is round for a shape says nothing about it.
  const isLineRound = useLocal(before.current.isLineRound ?? given.current.rounded ?? false);
  /** What the person chose to draw with on this board. */
  const chosenHere = useRef<PersonsHand>({});
  const typing = useLocal<Typing | null>(null);
  const cursor = useLocal<'default' | 'pointer' | 'grab' | 'grabbing' | 'crosshair' | 'text'>('default');
  const step = useLocal(0);
  const covered = useLocal(0);

  const act = useRef<Act | null>(null);
  const shown = useRef<Live>(idle);
  /** What the laser has drawn, and whether any of it still shows. The drawing knows nothing of it. */
  const trails = useRef<readonly Trail[]>([]);
  const isLit = useLocal(false);
  const fading = useTimer();
  /** Where the end of a stroke is held, and the shape that it stands for once it was held long enough. */
  const stilled = useRef<{ readonly at: Point; readonly shape: DrawingElement | null } | null>(null);
  const holding = useTimer();
  const pan = useRef<{ x: number; y: number; /** Where it began, and the paper then. */ readonly start: Point; readonly camera: Camera | null; /** Where a link was pressed, until the hand moves. */ readonly pressed?: Point } | null>(null);
  /** Once a pen has drawn, a finger moves the paper, until the person says otherwise. */
  const pen = useLocal<'none' | 'pen' | 'both'>(before.current.finger ? FINGER[before.current.finger] : 'none');
  const isKept = useLocal(before.current.keepsTool ?? false);
  const wantsGrid = useLocal(before.current.hasGrid ?? null);
  /** The suggestion that is put aside to compare. */
  const aside = useLocal<string | null>(null);
  const isExporting = useLocal(false);
  /** My shapes stays empty until the first read finishes. */
  const isShelfOpen = useLocal(false);
  const shelf = useLocal<readonly KeptShape[] | null>(null);
  const lastPicture = useRef<PictureChoice | undefined>(before.current.picture);
  const linked = useLocal<{ readonly ids: readonly string[]; readonly was: string; readonly step: string } | null>(null);
  // Where the pointer was last: a menu asked for there, or a paste, is about that place.
  const lastAt = useRef<Point | null>(null);
  // The changes of one drag of the opacity thumb are undone together.
  const styleStep = useRef<string | null>(null);
  /** The drag of a slider that ended last: on a slow device its last value comes after its end, and is still of its step. */
  const slid = useRef({ step: '', what: '', at: -Infinity });
  /** When the pen last touched the board. */
  const penAt = useRef(-Infinity);
  /** What the brush is about to paint, until the press is lifted or becomes a drag. */
  const brushing = useRef<{ readonly id: string | null } | null>(null);
  const closing = useRef<Typing | null>(null);
  const words = useLocal('');
  /** What is typed anywhere on the board and is not on the drawing yet. */
  const fields = useRef<TypedFields | null>(null);
  fields.current ??= new TypedFields();
  /** Whether there is such a thing, or a line that is still being made. */
  const hasOpen = useLocal(false);
  const pinchedAt = useRef(-Infinity);
  /** What the finger that touched last found, for a second one that says it was not to press anything. */
  const landed = useRef<{ readonly path: Path | null; readonly picks: readonly string[]; readonly points: typeof linePoints.value } | null>(null);
  /** When the finger came down that may be the first of a tap of two. */
  const tapped = useRef<number | null>(null);
  /** The stroke of a finger that hardly moved, when something else took that finger's place. */
  const smudge = useRef<{ readonly id: string; readonly at: number } | null>(null);
  /** Where the pointer went down, how far it has gone since, and whether that press ends the line being made point by point once it lifts. */
  const down = useRef<{ readonly at: Point; readonly by: number; readonly endsPath?: boolean }>({ at: [0, 0], by: 0 });
  /** Two fingers that may turn out to have tapped. */
  const twoTap = useRef<{ readonly since: number; readonly camera: Camera | null; slip: number; spread: number } | null>(null);
  /** Shown for a moment: what a hand did that it may not have meant. */
  const told = useLocal<'undone' | 'finger' | null>(null);
  const hasToldFinger = useRef(false);
  const telling = useTimer();
  /** What is pressed, or was last, is a pen. */
  const isPen = useRef(false);
  /** How far two touches right after the pen have come, until it is clear that they are fingers and not the hand at rest. */
  const atRest = useRef<{ dx: number; dy: number; spread: number } | null>(null);
  /** The paper as it was before a finger moved it, when something else took that finger's place. */
  const slipped = useRef<{ readonly camera: Camera | null; readonly by: number; readonly at: number } | null>(null);
  /** The same while a pinch goes on, for a hand that rests on more than one spot. */
  const pinched = useRef<{ camera: Camera | null; by: number; spread: number }>({ camera: null, by: 0, spread: 1 });
  /** Where the clipboard's words go once they are here. */
  const pasteAt = useRef<Point | null>(null);
  /** Which way the last shape was added with Tab. */
  const growSide = useRef<Point>([1, 0]);
  /** The tool in hand before Space took the hand. */
  const beforeHand = useRef<Tool | null>(null);
  const palette = useLocal<PaletteName | null>(null);
  /** Which color the next press takes from the drawing. */
  const dropper = useLocal<PaletteName | null>(null);
  const dropperAt = useRef<Point | null>(null);
  /** The picture being cropped, as it was, and the step its changes make together. */
  const cropped = useLocal<{ readonly was: ImageElement; /** As it was before the step. */ readonly from: ImageElement; readonly step: string; /** Something else was done to it since it began. */ readonly isMixed?: boolean } | null>(null);
  /** Where the board stood before it came closer for words too small to read, and how near it came. */
  const beforeTyping = useRef<{ readonly camera: Camera | null; readonly zoom: number } | null>(null);
  const toolWidth = useLocal(USUAL_TOOLS);
  const topHeight = useLocal(0);
  const rowHeight = useLocal(44);
  const zoomWidth = useLocal(250);
  const bottomHeight = useLocal(0);
  const matches = useLocal<readonly string[]>([]);
  const colors = useRef<{ readonly elements: Drawing['elements']; readonly used: readonly string[] } | null>(null);
  /** The line being made click by click. */
  const path = useRef<Path | null>(null);
  const hasPath = useLocal(false);
  const nudged = useRef({ id: '', what: '', at: -Infinity });
  const isFinding = useLocal(false);
  const finder = useEditor();
  const isHelping = useLocal(false);
  /** Whether something to do is looked for by its name. */
  const isAsking = useLocal(false);
  /** The one of a suggestion's changes looked at, and those left out of it. */
  const review = useLocal<{ readonly id: string; readonly at: number; readonly left: readonly string[]; readonly isOpen: boolean } | null>(null);
  const field = useEditor();
  /** Whether a touch screen has a keyboard beside it: a shortcut was pressed, and no keyboard came up on the screen. */
  const hasKeys = useLocal(false);
  const hasNoKeys = useRef(false);
  if (hasKeys.value && !typing.value && env.keyboard.height > SCREEN_KEYBOARD) hasNoKeys.current = true;
  // A field on a touch screen without one would bring its keyboard up.
  const isKeyed = (!isCoarse || (hasKeys.value && !hasNoKeys.current)) && !readOnly;
  // A shortcut must not reach the drawing behind a question.
  const asked = useRef({ leave: false, theirs: false });
  /** What stood on the board when an undo or redo was asked for. */
  const turning = useRef<Near | null>(null);
  /** The shape Shift+Tab came from: Tab goes on beside it. */
  const cameFrom = useRef<string | null>(null);

  // What only shows can still be pointed at.
  const toolNow = (): Tool => (readOnly && chosen.value !== 'laser' ? 'hand' : chosen.value);
  const tool = toolNow();
  const wasReadOnly = useRef(readOnly);
  if (wasReadOnly.current !== readOnly) {
    wasReadOnly.current = readOnly;
    void Promise.resolve().then(() => tellNav(nav, { readOnly, tool }));
  }
  const present = nearIn(drawing);
  const isBlank = !elements.some(({ isDeleted }) => !isDeleted);
  const selected: ReadonlySet<string> = useSteady(new Set(picks.value.filter(present.get)));
  const picked = useSteady(selected.size ? amongIn(drawing, selected) : noElements);

  const [image] = picked.length === 1 ? picked : [];
  const pixels = isImage(image) && !image.locked && !readOnly ? (image.crop ? { width: image.crop.naturalWidth, height: image.crop.naturalHeight } : pictures.get(image.fileId ?? '')) : undefined;
  const cropping = pixels && isImage(image) && cropped.value?.was.id === image.id ? { element: image, size: { width: pixels.width, height: pixels.height } } : null;

  const ghostRef = useRef<{ drawing: Drawing; suggestion: Suggestion; ghost: Ghost } | null>(null);
  const { index: suggestionIndex, go } = useSuggestion(source.suggestions);
  const suggestion = source.suggestions[suggestionIndex];
  if (!suggestion) ghostRef.current = null;
  else if (ghostRef.current?.suggestion !== suggestion || ghostRef.current.drawing !== drawing) ghostRef.current = { drawing, suggestion, ghost: ghostOf(drawing, suggestion) };
  const waiting = ghostRef.current?.ghost ?? null;
  const ghost = suggestion && aside.value === suggestion.id ? null : waiting;
  const layoutIn = (width: number): Layout => (env.sizeClass !== 'regular' || width < (isCoarse ? SMALL_TABLET : MIDDLE) ? 'phone' : width < WIDE ? 'middle' : 'wide');
  const layout = layoutIn(size.value.width);
  const isPhone = layout === 'phone';
  const typed = typing.value;
  const isAllLocked = picked.length > 0 && picked.every(({ locked }) => locked);
  const isDrawing = !['select', 'hand', 'eraser', 'frame', 'laser'].includes(tool);
  const isStyled = hasStylePanel && !readOnly && (picked.length ? !isAllLocked && !picked.every(isFrame) : isDrawing);
  const hasTurns = hasUndo && !isOnlyRead;
  // What is only read has nothing to save, but for what was drawn before it became so.
  const hasSaving = live.state?.hasSave && (!isOnlyRead || (!live.state.autoSaved && live.state.saveStatus !== 'saved'));
  const hasHistory = hasTurns || hasSaving || live.waits;
  /** Clear of the bars around the board, and of the panel wherever one can open: were it only while it is open, a press on a shape would move the drawing. */
  const insetOf = ({ width, height }: Size, notices = topHeight.value): Inset => {
    const layout = layoutIn(width);
    const side = layout === 'phone' || !hasStylePanel || readOnly ? 24 : layout === 'wide' ? 272 : 76;
    const hasBars = hasHistory || toolbarActions || hasZoomBar || (hasToolbar && !readOnly);
    const edge = hasBars && height > 480 ? Math.max(76, rowHeight.value + 2 * EDGE) : 24;
    const isRtl = env.direction === 'rtl';
    return { left: isRtl ? 24 : side, right: isRtl ? side : 24, top: edge + Math.min(notices, height / 4), bottom: edge };
  };
  const inset = useSteady(insetOf(size.value));
  const extent = useRef<{ elements: Drawing['elements']; ghost: Ghost | null; box: Box | null } | null>(null);
  if (extent.current?.elements !== elements || extent.current.ghost !== ghost) extent.current = { elements, ghost, box: shownBounds(ghost ? [...elements, ...ghost.put] : elements) };

  // A gesture keeps the view it began in, whatever lands meanwhile.
  const fit = useRef<{ readonly camera: Camera; readonly size: Size } | null>(null);
  const fitIn = (box: Box | null, size: Size, inset: Inset) => {
    const last = fit.current;
    // What still fits where the board stands does not move it: nothing jumps when a suggestion comes or goes.
    const isStill = last !== null && box !== null && last.size.width === size.width && last.size.height === size.height && isWithin(box, last.camera, size, inset);
    return isStill ? last : { camera: fitted(box, size, 1, inset), size };
  };
  const previousZoom = fit.current?.camera.zoom;
  if (!fit.current || (!act.current && !pan.current)) fit.current = fitIn(extent.current!.box, size.value, inset);
  if (nav && previousZoom !== fit.current.camera.zoom && size.value.width)
    void Promise.resolve().then(() => { if (!camera.value) tellNav(nav, { zoom: fit.current!.camera.zoom }); });
  // Nothing is being drawn on a drawing that has become one to read.
  if (readOnly && ((act.current && act.current.kind !== 'laser') || path.current)) {
    const isLost = path.current !== null || !['press', 'marquee'].includes(act.current!.kind);
    act.current = null;
    path.current = null;
    shown.current = idle;
    void Promise.resolve().then(() => {
      hasPath.set(false);
      tellOpen();
      if (isLost) source.tell({ code: 'READ_ONLY', message: 'The drawing became one to read while something was drawn on it.' });
    });
  }
  const rest = fit.current!.camera;
  const at = () => camera.value ?? rest;
  const middle = (): Point => onDrawing(at(), (inset.left + size.value.width - inset.right) / 2, (inset.top + size.value.height - inset.bottom) / 2);
  /** Every change of the view that a hand has finished goes through here; `camera` alone follows one that is still moving. */
  const settle = (next: Camera | null) => {
    camera.set(next);
    tellNav(nav, { zoom: (next ?? rest).zoom });
  };
  /** The zoom as it is once the board has this size and shows this: the page hears of it before the board is rendered again. */
  const zoomIn = (box: Box | null, size: Size, notices = topHeight.value) => camera.value?.zoom ?? fitIn(box, size, insetOf(size, notices)).camera.zoom;
  /** What the next thing is drawn with: a pen has a width of its own. */
  const styleOfNext = (tool = chosen.value, next = style.value, width = penWidth.value): Style => (tool === 'pen' ? { ...next, strokeWidth: width } : tool === 'line' ? { ...next, rounded: isLineRound.value } : next);
  const latest = useRef(drawing);
  latest.current = drawing;
  /** Makes the steps of the arrow keys that wait, before anything is worked out from the drawing. */
  const late = useRef<() => void>(() => {});
  const now = () => {
    late.current();
    return source.now() ?? latest.current;
  };
  // View keeps a handler from one render to the next only as an arrow function: a bar that got a new one would run again with every step of a pan.
  const endOfTyping = useRef<() => boolean>(() => true);
  const endTyping = () => endOfTyping.current();
  const endOfAll = useRef<() => boolean>(() => true);
  /** Takes in what is begun: a line made click by click, and the words being typed. */
  const endAll = () => endOfAll.current();
  const { toImage, node: picture } = usePicture(() => now().elements, look, shapes, pictures, isComing);
  /** Brings the keyboard back to the board after something else had it. */
  const takeKeys = () => { if (isKeyed && !typing.value) field.focus(); };

  const tellPicked = () => {
    if (!nav) return;
    const near = nearIn(now());
    const selected = picks.value.flatMap(id => near.get(id) ?? []);
    tellNav(nav, { selected, selectedIds: selected.map(({ id }) => id) });
  };
  const select = (ids: Iterable<string>) => {
    const next = [...ids];
    if (next.length === picks.value.length && next.every((id, i) => id === picks.value[i])) return;
    // The color or size typed is for what is selected until now, and a slider that moves next is at another change.
    fields.current!.end('color');
    fields.current!.end('measure');
    slid.current.at = -Infinity;
    if (!next.length || !picksIn(now()).size) several.set(false);
    picks.set(next);
    linePoints.set(null);
    cropped.set(null);
    palette.set(null);
    source.say({ t: 'select', ids: next });
    onSelectedIdsChange?.(next);
    tellPicked();
  };
  const picksRef = useRef<{ readonly all: Drawing['elements']; readonly picks: readonly string[]; readonly ids: ReadonlySet<string> } | null>(null);
  /** Another person may just have taken away some of what is selected. */
  const picksIn = ({ elements: all }: Drawing) => {
    if (!picks.value.length) return nobody;
    // The same set for every step of a gesture: what is worked out once for it is found by it.
    if (picksRef.current?.all !== all || picksRef.current.picks !== picks.value) {
      picksRef.current = { all, picks: picks.value, ids: new Set(picks.value.filter(nearIn({ elements: all }).get)) };
    }
    return picksRef.current.ids;
  };
  const pointsIn = (near: Near): readonly number[] | undefined => {
    const { value } = linePoints;
    const line = value && near.get(value.id);
    return line && isLinear(line) && hasOwnPoints([line]) && line.points.length === value.count ? value.at : undefined;
  };
  /** Lets go of them once the line is another one, whoever changed it. */
  const keepPoints = () => { if (linePoints.value && !pointsIn(nearIn(now()))) linePoints.set(null); };
  const isAdding = several.value && typing.value === null && tool === 'select' && picked.length > 0;
  const [cell, gridStep] = [drawing.appState.gridSize, drawing.appState.gridStep].map((value, i) => (Number.isFinite(value) && value! >= 1 && value! <= 100 ? Math.round(value!) : [20, 5][i]));
  const grid = !readOnly && (wantsGrid.value ?? defaultGrid ?? drawing.appState.gridModeEnabled === true) ? cell : null;
  const boardNow = (): Board => ({ grid, drawing: now(), selected: picksIn(now()), scope: scope.value, tool: toolNow(), style: styleOfNext(toolNow()), zoom: at().zoom, view: visibleBox(at(), size.value), isGrowing: true, isAdding, points: pointsIn(nearIn(now())), crop: cropping && { id: cropping.element.id, size: cropping.size }, isCoarse, meter });

  /** Shows a step of a gesture. The drawing below is drawn again only when it loses or regains something. */
  const show = (next: Live) => {
    const before = shown.current;
    shown.current = isSame(before.hidden, next.hidden) && isSame(before.faded, next.faded) ? { ...next, hidden: before.hidden, faded: before.faded } : next;
    if (shown.current.hidden !== before.hidden || shown.current.faded !== before.faded) covered.set(covered.value + 1);
    step.set(step.value + 1);
  };
  const lastStep = useRef<string | null>(null);
  /** False when the change could not be made; a notice says why. */
  const commit = (ops: readonly DrawingOp[], stepId?: string): boolean => {
    if (readOnly) return false;
    if (!ops.length) return true;
    // From the first change on, the drawing no longer moves to fit itself.
    if (!camera.value) camera.set(rest);
    const isMade = source.commit(ops, stepId) === null;
    const picture = isMade && cropped.value ? nearIn(now()).get(cropped.value.was.id) : undefined;
    // Cropped there and back leaves no step: an undo is of what came before.
    if (isMade) lastStep.current = stepId === undefined || (stepId === cropped.value?.step && picture && isImage(picture) && isCutAs(picture, cropped.value.from)) ? null : stepId;
    // Undo takes back one after the other, so what is cropped after something else is a step of its own.
    if (isMade && cropped.value && stepId !== cropped.value.step) cropped.set({ ...cropped.value, ...(picture && isImage(picture) ? { from: picture } : {}), step: newId(), isMixed: true });
    // Steps of the arrow keys are one only while nothing else comes between them.
    if (stepId === undefined || stepId !== nudged.current.id) nudged.current.at = -Infinity;
    keepPoints();
    tellPicked();
    return isMade;
  };
  /** Says when there begins or ends to be something typed or a line on the board that the drawing does not have. */
  const tellOpen = () => {
    const isOn = fields.current!.isOpen || path.current !== null;
    if (isOn === hasOpen.value) return;
    hasOpen.set(isOn);
    source.say({ t: 'typing', isOn });
  };
  const taking = useTimer();
  const resting = useTimer();
  const isTaking = useRef(false);
  const hear = useSteadyCalls({ field: (name: FieldName, heard: Parameters<HearField>[1]) => {
    // With nothing selected a color is only for what is drawn next.
    fields.current!.hear(name, name === 'color' && !picks.value.length && !typing.value?.id ? null : heard);
    tellOpen();
    if (name !== 'words' || !fields.current!.isOpen || isTaking.current) return;
    isTaking.current = true;
    taking.after(TAKE_WORDS_MS, () => {
      isTaking.current = false;
      if (!fields.current!.isOpen) return;
      late.current();
      fields.current!.take();
      tellOpen();
    });
  } }).field;
  const ground = () => ({ grid, drawing: now(), style: styleOfNext(chosen.value), reach: 9 / at().zoom, meter });
  const showPath = (to: Point | null) => {
    const { line, targetId } = pathLine(ground(), path.current!, to);
    show({ ...idle, elements: line ? [line] : [], targetId });
  };
  function dropPath(): void {
    path.current = null;
    hasPath.set(false);
    tellOpen();
    show(idle);
  }
  /** Ends the line made click by click, and keeps it. */
  const endPath = () => {
    if (!path.current) return;
    const line = lineOf(ground(), path.current);
    path.current = null;
    hasPath.set(false);
    show(idle);
    const isMade = line !== null && commit(addOps(now(), [line], meter));
    tellOpen();
    if (!isMade || isKept.value) return;
    chosen.set('select');
    cursor.set('default');
    tellNav(nav, { tool: 'select', style: styleOfNext('select') });
    select([line.id]);
  };
  const pickTool = (next: Tool) => {
    if (!endTyping()) return;
    endPath();
    if (next !== chosen.value) linePoints.set(null);
    if (act.current?.kind === 'laser') act.current = null;
    chosen.set(next);
    tellNav(nav, { tool: next, style: styleOfNext(next) });
    cursor.set(next === 'hand' ? 'grab' : next === 'select' ? 'default' : next === 'text' ? 'text' : 'crosshair');
    several.set(false);
    brush.set(null);
    dropper.set(null);
    // Whoever points at things goes on with the same selection after.
    if (next === 'laser') cropped.set(null);
    else if (next !== 'select' && next !== 'hand') select([]);
  };
  const type = (next: Omit<Typing, 'field'>) => {
    if (!endTyping()) return;
    closing.current = null;
    words.set(next.was);
    typing.set({ ...next, field: newId() });
    beforeTyping.current = null;
    const { fontSize } = style.value;
    const on = next.id === null ? null : now().elements.find(({ id }) => id === next.id);
    const letters = (on?.type === 'text' ? on : on && labelIn(now(), on.id))?.fontSize ?? fontSize;
    if (isCoarse && letters * at().zoom < LEAST_LETTER) {
      const middleAt = onScreen(at(), on ? middleOf(on) : [next.x, next.y]);
      const near = zoomedAt(at(), ...middleAt, LEAST_LETTER / (letters * at().zoom));
      beforeTyping.current = { camera: camera.value, zoom: near.zoom };
      // High on the board, clear of the keyboard to come.
      settle(settledCamera(panned(near, size.value.width / 2 - middleAt[0], size.value.height / 3 - middleAt[1])));
    } else if (!camera.value) camera.set(rest);
  };
  /** Back to where the board stood before the words came closer, unless the person has zoomed since. */
  const stepBack = () => {
    const before = beforeTyping.current;
    beforeTyping.current = null;
    if (before && Math.abs(at().zoom - before.zoom) < 1e-6) settle(before.camera ?? rest);
  };
  const startCrop = (element: ImageElement) => cropped.set({ was: element, from: element, step: newId() });
  /** Ends cropping; `isUndone` puts the picture back as it was. */
  const endCrop = (isUndone = false) => {
    const { value } = cropped;
    cropped.set(null);
    const current = now().elements.find(({ id }) => id === value?.was.id);
    if (!isUndone || !value || !isImage(current)) return;
    // Taken back, unless something else was done since.
    if (lastStep.current === value.step && !value.isMixed) return turn('undo');
    const { x, y, width, height, crop } = value.was;
    if (isCutAs(current, value.was)) return;
    commit(replaceOps(now(), { ...current, x, y, width, height, crop }, meter), value.step);
  };
  const typeOn = (id: string) => {
    const { elements: all } = now();
    const element = all.find(item => item.id === id);
    if (!element) return;
    const label = element.type === 'text' ? element : all.find((item): item is TextElement => item.type === 'text' && item.containerId === id && !item.isDeleted);
    const was = isFrame(element) ? ((element as { name?: string | null }).name ?? '') : (label?.originalText ?? '');
    type({ id, x: element.x, y: element.y + element.height / 2, was });
  };
  events.current = {
    added: ids => {
      // Whoever went on to something else is not pulled out of it.
      if (readOnly || act.current || path.current || typing.value) return;
      pickTool('select');
      select(ids);
    },
    changed: () => {
      keepPoints();
      const before = turning.current;
      turning.current = null;
      const back = before ? now().elements.filter(({ id, isDeleted, ...element }) => !isDeleted && !before.get(id) && !((element as { containerId?: string | null }).containerId)).map(({ id }) => id) : [];
      // What an undo brings back is what the person looks for.
      if (back.length && !act.current && !typing.value && chosen.value === 'select') select(back);
      // Words that are inside a shape again are picked as that shape.
      else if (!act.current) {
        const near = nearIn(now());
        select(new Set(picks.value.map(id => { const words = near.get(id); return words?.type === 'text' && words.containerId && near.get(words.containerId) ? words.containerId : id; })));
      }
      tellPicked();
      if (nav && !camera.value && !act.current) tellNav(nav, { zoom: zoomIn(shownBounds(now().elements), size.value) });
    },
    history: history => tellNav(nav, history),
    clipboard: (text, picture, kept) => {
      const to = pasteAt.current;
      pasteAt.current = null;
      if (!to) return;
      // Nothing could be read; what was copied on a board of this app is still known.
      if (text === null) {
        // Its own first where Logic did not get it, as what Logic has is older then.
        if (kept && kept !== clipName && (clipName || !clip)) source.say({ t: 'paste-kept', name: kept, x: to[0], y: to[1] });
        else if (clip) paste(clip, to);
        else source.tell({ code: 'CLIPBOARD_CLOSED', message: 'The system does not let the app read the clipboard.' });
      }
      else if (picture && !text) addFiles([picture], true, to);
      else pasteWords(text, to);
    },
    shapes: all => {
      if (all) shelf.set(all);
      else openShelf();
    },
    hand: late => {
      const { style: look, ...more } = soundHand(late, chosenHere.current);
      style.set({ ...style.value, ...look });
      if (more.penWidth !== undefined) penWidth.set(more.penWidth);
      if (more.isLineRound !== undefined) isLineRound.set(more.isLineRound);
      if (more.keepsTool !== undefined) isKept.set(more.keepsTool);
      if (more.finger) pen.set(FINGER[more.finger]);
      if (more.hasGrid !== undefined) wantsGrid.set(more.hasGrid);
      lastPicture.current = more.picture ?? lastPicture.current;
      tellNav(nav, { style: styleOfNext() });
    },
    takeWords: () => {
      late.current();
      endPath();
      fields.current!.take();
      tellOpen();
    },
    leave: () => {
      late.current();
      // What the hand was still at is kept as far as it came.
      const { current: drawn } = act;
      act.current = null;
      if (drawn && (drawn.kind === 'stroke' || (!isPress(drawn) && isMeant(drawn)))) follow(finish(boardNow(), drawn));
      endPath();
      letGo();
      fields.current!.end(undefined, source.keepWords);
      tellOpen();
    },
  };

  /** Whether the hand went far enough to mean it. What takes a finger away tells where it went down, not where it was. */
  const isMeant = (drawn: Act) => isPen.current || down.current.by > HAND_SLIP || (drawn.kind === 'stroke' && drawn.points.length >= STRAY_POINTS);

  const follow = (outcome: Outcome) => {
    if (!commit(outcome.ops, cropping ? cropped.value?.step : undefined)) return;
    if (outcome.pathFrom) {
      path.current = newPath(toolNow() === 'arrow' ? 'arrow' : 'line', outcome.pathFrom, styleOfNext(toolNow()));
      hasPath.set(true);
      tellOpen();
      return;
    }
    const isDone = outcome.isToolDone && !isKept.value;
    if (isDone) pickTool('select');
    if (outcome.scope !== undefined) scope.set(outcome.scope);
    if (outcome.selected && (isDone || !outcome.isToolDone)) select(outcome.selected);
    const [first] = picksIn(now());
    const line = outcome.points && nearIn(now()).get(first);
    if (outcome.points && line && isLinear(line)) linePoints.set(outcome.points.length ? { id: line.id, count: line.points.length, at: outcome.points } : null);
    const opened = outcome.cropId && now().elements.find(({ id }) => id === outcome.cropId);
    if (opened && isImage(opened) && (opened.crop || pictures.get(opened.fileId ?? ''))) startCrop(opened);
    if (outcome.editId) typeOn(outcome.editId);
    else if (outcome.textAt) type({ id: null, x: outcome.textAt[0], y: outcome.textAt[1], was: '', ...(outcome.textWidth ? { width: outcome.textWidth } : {}) });
  };

  /** What a press opens on a board that is only read, where nothing can be picked. */
  const linkUnder = (x: number, y: number) => (readOnly && tool === 'hand' && onLinkClick ? linkedAt(elements, onDrawing(at(), x, y), LINK_SLIP / at().zoom) : null);
  const hover = (x: number, y: number) => {
    const tool = toolNow();
    if (linkUnder(x, y)) return 'pointer';
    if (dropper.value) return 'crosshair';
    if (tool === 'hand') return 'grab';
    if (brush.value) return 'crosshair';
    if (tool !== 'select') return tool === 'text' ? 'text' : 'crosshair';
    const point = onDrawing(at(), x, y);
    if (handleFor(elements, selected, at().zoom, isCoarse, point, 10 / at().zoom, true)) return 'pointer';
    return elementAt(elements, point, 6 / at().zoom) ? 'grab' : 'default';
  };

  const paint = () => {
    const { current: target } = brushing;
    brushing.current = null;
    if (!target || !pan.current || !brush.value) return;
    camera.set(pan.current.camera);
    if (!target.id) return brush.set(null);
    const on = present.get(target.id);
    if (on && !on.locked) commit(styleOps(now(), [on.id], brush.value, meter));
  };

  const shine = ({ x, y, timeStamp }: { readonly x: number; readonly y: number; readonly timeStamp: number }, isNew = false) => {
    trails.current = shone(trails.current, { at: onDrawing(at(), x, y), time: timeStamp }, LASER_STEP / at().zoom, isNew);
    if (!isLit.value) isLit.set(true);
    fading.after(LASER_MS, fade);
  };
  const isPointingNow = useRef(() => act.current?.kind === 'laser').current;
  const fade = (): void => {
    // Held still it goes on pointing there.
    const last = act.current?.kind === 'laser' ? trails.current[trails.current.length - 1] : undefined;
    const beam = last?.[last.length - 1];
    trails.current = beam ? [[{ at: beam.at, time: beam.time + LASER_MS }]] : [];
    if (beam) fading.after(LASER_MS, fade);
    else isLit.set(false);
  };

  const takeColor = (name: PaletteName) => {
    palette.set(null);
    dropper.set(name);
    cursor.set('crosshair');
  };
  /** The press that takes a color, which picks and draws nothing. False when it is none. */
  const isTaken = ({ phase, x, y }: PointerInputEvent): boolean => {
    const { value: name } = dropper;
    if (phase === 'down' && name) dropperAt.current = [x, y];
    const { current: start } = dropperAt;
    if (!start) return false;
    if (phase === 'up' || phase === 'cancel') dropperAt.current = null;
    if (phase === 'up' && name && distance(start, [x, y]) <= LINK_SLIP) {
      const color = colorAt(now().elements, onDrawing(at(), x, y), (isCoarse ? 14 : 6) / at().zoom);
      // There is no color to take from a picture, which is no reason to end.
      if (!color && elementAt(now().elements, onDrawing(at(), x, y), 0, true)?.type === 'image') return true;
      dropper.set(null);
      cursor.set(hover(x, y));
      if (color) change(name === 'stroke' ? { strokeColor: color } : name === 'fill' ? { backgroundColor: color } : { textColor: color });
    }
    return true;
  };

  /** What a finger did by coming down is taken back: it was the hand, or the first of two. */
  const takeBack = () => {
    const { current: first } = landed;
    landed.current = null;
    if (!first) return;
    if (path.current && first.path !== path.current) {
      path.current = first.path;
      if (first.path) showPath(null);
      else dropPath();
    }
    if (first.picks !== picks.value) {
      select(first.picks);
      linePoints.set(first.points);
      keepPoints();
    }
  };

  const onPointer = (event: PointerInputEvent) => {
    const { phase, x, y, pointerType, pressure, shiftKey, altKey, metaKey, ctrlKey, samples } = event;
    // A press can follow the shape that ended its tool before the board is painted again.
    const tool = toolNow();
    if (pointerType === 'pen' && phase !== 'hover') penAt.current = event.timeStamp;
    if (phase === 'hover' || phase === 'down') lastAt.current = [x, y];
    if (phase === 'down' || phase === 'up') landed.current = tapped.current = null;
    if (isTaken(event)) return;
    if (phase === 'hover') {
      const next = hover(x, y);
      if (next !== cursor.value) cursor.set(next);
      if (path.current) showPath(onDrawing(at(), x, y));
      else if (tool === 'arrow') {
        // Where the arrow would attach shows before it is begun.
        const target = metaKey || ctrlKey ? null : bindTarget(now().elements, onDrawing(at(), x, y), 9 / at().zoom, () => false);
        if ((target?.id ?? null) !== shown.current.targetId) show({ ...idle, targetId: target?.id ?? null });
      }
      return;
    }
    const from = (sx: number, sy: number, sp = pressure): At => ({ point: onDrawing(at(), sx, sy), pressure: pointerType === 'pen' ? sp : undefined, shiftKey, altKey, isFree: metaKey || ctrlKey, isFinger: pointerType === 'touch', isPen: pointerType === 'pen' });
    if (phase === 'down') {
      isPen.current = pointerType === 'pen';
      down.current = { at: [x, y], by: 0 };
      stilled.current = null;
      catchUp();
      if (typing.value) {
        // A press beside the words ends them. On something else, or with a tool that is kept, it goes on to that; on empty paper it does nothing else.
        const wasOn = typing.value.id;
        const point = onDrawing(at(), x, y);
        // The second press of a double one, whose first opened the words, comes before the field is there to take it.
        if (wasOn !== null && isOnWords(now().elements, wasOn, point)) return;
        if (!endTyping()) return;
        const hit = elementAt(now().elements, point, 6 / at().zoom);
        // Where the next shape's button will be, it is that button.
        const isOnGrow = handleFor(now().elements, picksIn(now()), at().zoom, isCoarse, point, (isCoarse ? 22 : 10) / at().zoom, true)?.kind === 'grow';
        if (!isOnGrow && (!hit || hit.id === wasOn) && chosen.value === 'select') return;
      }
      if (isKeyed) field.focus();
      if (pointerType === 'touch') {
        landed.current = { path: path.current, picks: picks.value, points: linePoints.value };
        tapped.current = event.timeStamp;
      }
      if (pointerType === 'pen') {
        // The hand touched first and slid a little: the paper goes back under the pen, and its mark goes away.
        if (slipped.current && event.timeStamp - slipped.current.at <= PALM_MS && slipped.current.by < HAND_SLIP) camera.set(slipped.current.camera);
        if (smudge.current?.at === event.timeStamp && nearIn(now()).get(smudge.current.id)) turn('undo');
      }
      slipped.current = smudge.current = null;
      if (pointerType === 'pen' && pen.value === 'none') {
        pen.set('pen');
        keepHand({ finger: 'moves' });
      }
      const isLeftOver = pointerType === 'touch' && event.timeStamp - pinchedAt.current < AFTER_PINCH_MS;
      if (tool === 'hand' || (isLeftOver && !brush.value) || (pointerType === 'touch' && pen.value === 'pen' && ((tool !== 'select' && tool !== 'laser') || ((brush.value || tool === 'laser') && event.timeStamp - penAt.current <= PALM_MS)))) {
        pan.current = { x, y, start: [x, y], camera: camera.value, ...(!isLeftOver && linkUnder(x, y) ? { pressed: [x, y] } : {}) };
        cursor.set('grabbing');
        return;
      }
      if (path.current) {
        const { path: next, isDone } = withPoint(ground(), path.current, onDrawing(at(), x, y));
        path.current = next;
        // A finger may be the first of two: it ends the line when it lifts.
        if (isDone && pointerType === 'touch') {
          down.current = { at: [x, y], by: 0, endsPath: true };
          showPath(null);
        } else if (isDone) endPath();
        else showPath(null);
        return;
      }
      if (brush.value) {
        const [point, reach] = [onDrawing(at(), x, y), (isCoarse ? 12 : 6) / at().zoom];
        // The inside of an empty shape counts too.
        const hit = elementAt(now().elements, point, reach) ?? bindTarget(now().elements, point, reach, () => false);
        // A shape's words have the look of their shape. Nothing is painted before the press is lifted: it may be a drag or the start of a pinch.
        brushing.current = { id: !hit ? null : (hit.type === 'text' && hit.containerId) || hit.id };
        pan.current = { x, y, start: [x, y], camera: camera.value };
        return;
      }
      if (cropping) {
        const { element, size: own } = cropping;
        const whole = wholeOf(element, own);
        const [px, py] = rotated(onDrawing(at(), x, y), middleOf(element), -element.angle);
        if (!contains(grown(whole, (isCoarse ? 22 : 10) / at().zoom), { x: px, y: py, width: 0, height: 0 })) return endCrop();
      }
      const board = boardNow();
      act.current = begin(board, from(x, y));
      // On a phone a finger moves the paper also from something not picked yet, and going through a suggestion picks nothing.
      const pressed = reviewed || isAdding || (isPhone && pointerType === 'touch') ? null : pressedSelection(board, act.current);
      if (pressed) select(pressed);
      if (act.current.kind === 'laser') shine(event, true);
      show(liveOf({ ...board, selected: pressed ?? board.selected }, act.current));
    } else if (phase === 'move') {
      down.current = { ...down.current, by: distance(down.current.at, [x, y]) };
      if (pan.current) {
        const { pressed, start } = pan.current;
        if (brushing.current && (distance(start, [x, y]) > LINK_SLIP || samples?.some(each => distance(start, [each.x, each.y]) > LINK_SLIP))) brushing.current = null;
        if (pressed && distance(pressed, [x, y]) < (pointerType === 'mouse' ? 3 : LINK_SLIP)) return;
        camera.set(panned(at(), x - pan.current.x, y - pan.current.y));
        // Someone who meant to draw learns why nothing is drawn.
        if (pointerType === 'touch' && pen.value === 'pen' && tool !== 'select' && tool !== 'hand' && tool !== 'laser' && !hasToldFinger.current && distance(pan.current.start, [x, y]) > LINK_SLIP * 3) {
          hasToldFinger.current = true;
          tellHand('finger');
        }
        pan.current = { ...pan.current, x, y, pressed: undefined };
      } else if (act.current?.kind === 'laser') {
        for (const each of samples?.length ? samples : [event]) shine(each);
      } else if (act.current) {
        const board = boardNow();
        const isUnpicked = act.current.kind === 'press' && !act.current.wasSelected;
        const held: Point = act.current.kind === 'press' ? act.current.start : [0, 0];
        if (act.current.kind === 'stroke' && samples?.length) act.current = advanceStroke(board, act.current, samples.map(each => from(each.x, each.y, each.pressure)));
        else if (act.current.kind === 'erase' && samples?.length) for (const each of samples) act.current = advance(board, act.current, from(each.x, each.y, each.pressure));
        else act.current = advance(board, act.current, from(x, y));
        // A finger moves the paper wherever it does not hold something; a box is drawn with a pen or a mouse, or while several are picked.
        if ((act.current.kind === 'marquee' || (isPhone && (act.current.kind === 'move' || act.current.kind === 'label') && isUnpicked)) && !isAdding && pointerType === 'touch') {
          const [fromX, fromY] = onScreen(at(), held);
          act.current = null;
          const { value: before } = camera;
          camera.set(panned(at(), x - fromX, y - fromY));
          pan.current = { x, y, start: [fromX, fromY], camera: before };
          show(idle);
          return;
        }
        const { current } = act;
        if (linePoints.value && current.kind === 'point' && current.hasMoved && !current.along) linePoints.set(null);
        if (current.kind === 'stroke') {
          if (stilled.current && distance(stilled.current.at, [x, y]) <= HOLD_SLIP) {
            if (stilled.current.shape) return;
          } else {
            stilled.current = { at: [x, y], shape: null };
            holding.after(HOLD_MS, () => {
              const stroke = act.current;
              const meant = stroke?.kind === 'stroke' && stilled.current ? meantBy(stroke.points) : null;
              const shape = meant && elementFor(meant, { ...ground(), style: style.value });
              if (!shape) return;
              stilled.current = { at: stilled.current!.at, shape };
              show({ ...idle, elements: [shape] });
            });
          }
        }
        const next = liveOf(board, current);
        show(next);
        // What scales or turns as one keeps its line widths, its words and its right-angled arrows only once it lands.
        if (next.carried && current.kind !== 'move') resting.after(RESTING_MS, () => { if (act.current === current) show(liveOf(boardNow(), current, true)); });
      }
    } else if (phase === 'up' || phase === 'cancel' || phase === 'leave') {
      if (pan.current) {
        const linked = phase === 'up' && pan.current.pressed ? linkUnder(x, y) : null;
        if ((phase === 'up' || (phase === 'cancel' && isPen.current)) && distance(pan.current.start, [x, y]) <= LINK_SLIP) paint();
        brushing.current = null;
        // A finger that is taken away may tell only where it came down.
        if (phase === 'cancel') slipped.current = { camera: pan.current.camera, by: distance(pan.current.start, [pan.current.x, pan.current.y]), at: event.timeStamp };
        pan.current = null;
        cursor.set(hover(x, y));
        if (linked) onLinkClick!(linked.link!, { elementId: linked.id });
      }
      if (phase === 'leave') return;
      if (down.current.endsPath) {
        down.current = { at: [x, y], by: 0 };
        return phase === 'up' ? endPath() : takeBack();
      }
      const done = act.current;
      if (!done) return phase === 'cancel' ? takeBack() : undefined;
      act.current = null;
      const shape = phase === 'up' ? stilled.current?.shape : null;
      stilled.current = null;
      holding.cancel();
      // What was drawn before a call, a gesture of the system or a second finger came is not lost with them.
      const isEnd = phase === 'up' || (!isPress(done) && isMeant(done));
      if (isEnd) landed.current = tapped.current = null;
      const board = boardNow();
      if (done.kind === 'grow') growSide.current = done.side;
      const change = phase === 'up' && reviewed && done.kind === 'press' ? waiting!.ids.indexOf(elementAt(waiting!.put, done.start, 6 / at().zoom)?.id ?? done.hitId ?? '') : -1;
      if (change >= 0) goTo({ at: change, left: reviewed!.left });
      else if (isEnd) {
        const outcome = finish(board, done, isAdding ? 1 : event.taps);
        // Pressed or moved as a whole, it is the line that is meant.
        // A press beside it, while points are picked one by one, only missed.
        if ((done.kind === 'press' && !isAdding && !shiftKey) || done.kind === 'move' || (done.kind === 'point' && !done.hasMoved && !done.isPick && !done.along)) linePoints.set(null);
        follow(outcome);
        if (done.kind === 'laser' && phase === 'up') shine(event);
        // A step of its own, so that an undo gives back the stroke.
        const ink = outcome.ops.flatMap(op => (op.op === 'add' ? op.elements.map(({ id }) => id) : []));
        if (phase === 'cancel' && pointerType === 'touch' && done.kind === 'stroke' && done.points.every(point => distance(point, done.points[0]) * at().zoom < HAND_SLIP)) smudge.current = { id: ink[0], at: event.timeStamp };
        if (shape && ink.length) commit([...takenOffOps(now(), ink), ...addOps(now(), [shape], meter)]);
      }
      else if (done.kind === 'laser') trails.current = trails.current.slice(0, -1);
      show(idle);
      if (!isEnd) takeBack();
    }
  };

  function tellHand(what: 'undone' | 'finger'): void {
    told.set(what);
    telling.after(what === 'undone' ? TOLD_MS : 2 * TOLD_MS, () => told.set(null));
  }
  const onPinch = ({ phase, x, y, scale, panX, panY, source: by, timeStamp }: PinchEvent) => {
    pinchedAt.current = timeStamp;
    const isOver = phase === 'end' || phase === 'cancel';
    pan.current = null;
    brushing.current = null;
    down.current = { at: [x, y], by: 0 };
    // A second finger means the first was not drawing, nor pressing anything.
    if (act.current) {
      const { current: all } = trails;
      if (act.current.kind === 'laser' && all.length && all[all.length - 1].length < STRAY_POINTS) trails.current = all.slice(0, -1);
      act.current = null;
      show(idle);
    }
    if (phase === 'start') {
      takeBack();
      const { current: since } = tapped;
      tapped.current = null;
      const recent = by === 'touch' && timeStamp - penAt.current <= PALM_MS;
      atRest.current = recent ? { dx: 0, dy: 0, spread: 1 } : null;
      twoTap.current = by === 'touch' && since !== null && timeStamp - since < TAP_MS && !recent ? { since, camera: camera.value, slip: 0, spread: 1 } : null;
      // A pinch is known only once a finger has moved, a while after it took the first one's place.
      pinched.current = slipped.current && timeStamp - slipped.current.at <= PALM_MS ? { ...slipped.current, spread: 1 } : { camera: camera.value, by: 0, spread: 1 };
    }
    const { current: moved } = pinched;
    moved.by += Math.hypot(panX, panY);
    moved.spread *= scale;
    slipped.current = phase === 'cancel' && Math.max(moved.spread, 1 / moved.spread) < HAND_SPREAD ? { camera: moved.camera, by: moved.by, at: timeStamp } : null;
    const { current: tap } = twoTap;
    if (tap) {
      tap.slip += Math.hypot(panX, panY);
      tap.spread *= scale;
      if (tap.slip > TAP_SLIP || Math.abs(tap.spread - 1) > TAP_SPREAD || timeStamp - tap.since > TAP_MS) twoTap.current = null;
      else if (isOver) {
        twoTap.current = null;
        camera.set(tap.camera);
        if (phase === 'end' && !readOnly && !reviewed) tapUndo();
        return;
      }
    }
    const { current: still } = atRest;
    if (still) {
      still.dx += panX;
      still.dy += panY;
      still.spread *= scale;
      // The paper goes on from where it is: what came before is not made up for, which would be a jump.
      if (isOver || Math.hypot(still.dx, still.dy) > REST_SLIP || Math.max(still.spread, 1 / still.spread) > REST_SPREAD) atRest.current = null;
      return;
    }
    const next = zoomedAt(panned(at(), panX, panY), x, y, scale);
    if (isOver) settle(settledCamera(next));
    else camera.set(next);
  };

  // The words being typed: the text there is, or the one that will be.
  const edited = typed?.id ? present.get(typed.id) : undefined;
  const container = edited && canHoldText(edited) ? edited : null;
  const makeText = (on: DrawingElement | null) => ({
    ...newText('', { x: typed?.x ?? 0, y: typed?.y ?? 0 }, typed?.color ? { ...style.value, textColor: typed.color } : style.value, on),
    ...(typed?.width && !on ? { width: typed.width, autoResize: false } : {}),
  });
  const existing = edited?.type === 'text' ? edited : container && labelIn({ elements }, container.id);
  const nameText = (frame: DrawingElement) => {
    const made = makeText(null);
    const name = (frame as { name?: string | null }).name ?? '';
    return { ...made, x: frame.x, y: frame.y - made.fontSize * made.lineHeight, text: name, originalText: name };
  };
  const text = typed ? existing || (edited && isFrame(edited) ? nameText(edited) : makeText(container)) : null;
  const endOfWords = () => hear('words', null);
  /** Takes in the words being typed. False when they could not be kept: the field then stays, with them in it. */
  endOfTyping.current = () => {
    // Escape ends it, and the blur that follows must not end it again.
    if (!typed || closing.current === typed) return true;
    const value = words.value;
    closing.current = typed;
    if (value !== typed.was && !take(typed, value)) {
      closing.current = null;
      return false;
    }
    typing.set(null);
    endOfWords();
    stepBack();
    return true;
  };
  /** Ends the field whatever becomes of the words: those that could not be taken in are there to be copied. */
  function letGo(): void {
    if (endTyping()) return;
    closing.current = typed;
    source.keepWords(words.value);
    typing.set(null);
    endOfWords();
    stepBack();
  }
  /** Puts the words typed so far on the drawing for a save, and typing goes on. */
  function takeSoFar(value: string): boolean {
    // Emptied to be written anew: until then the drawing keeps the words it has.
    if (!typed || closing.current === typed || !value.trim()) return true;
    if (!take(typed, value)) return false;
    const find = (on: string | null | undefined) => now().elements.find(({ id, isDeleted }) => id === on && !isDeleted);
    // Words of their own are on the drawing under a new id, which taking them in has selected.
    const on = find(typed.id) ?? find(picks.value[0]);
    if (!on) return endTyping();
    typing.set({ ...typed, id: on.id, was: writtenIn(labelIn(now(), on.id) ?? on) });
    return true;
  }
  function take({ id: on, was, field: step, x, y, width }: Typing, value: string): boolean {
    // What it was typed on may have been taken away meanwhile; the words stay.
    const target = now().elements.find(({ id, isDeleted }) => id === on && !isDeleted);
    if (target) {
      const ops = textOps(now(), target.id, value, meter, makeText);
      const label = labelIn(now(), target.id);
      if (writtenIn(label ?? target) === was) return commit(ops, step);
      // Somebody else wrote there meanwhile, under the field where it could not be seen: that stays too.
      if (value.trim()) return commit(ops.map(op => (op.op === 'update' && op.wordsBefore !== undefined ? { ...op, wordsBefore: was } : op)), step);
      source.tell({ code: 'STALE_ELEMENT', message: `"${target.id}" says something else by now.`, elementId: target.id });
      return true;
    }
    if (!value.trim()) return true;
    return write(value, [x, y], false, width, step);
  }
  /** Puts words on the board as a text of their own. */
  const write = (value: string, [x, y]: Point, isPasted = false, width?: number, step?: string): boolean => {
    const plain = { ...newText('', { x, y }, style.value, null), text: value, originalText: value };
    const { role } = fontOf(plain.fontFamily);
    const most = Math.max(240, (size.value.width * PASTED_WIDTH) / at().zoom);
    const isLong = width === undefined && isPasted && value.split('\n').some(line => meter(line, plain.fontSize, role) > most);
    const made = isLong || width !== undefined ? laidOut({ ...plain, width: width ?? most, autoResize: false }, meter) : plain;
    const fontHeight = made.fontSize * made.lineHeight;
    if (!commit(addOps(now(), [{ ...made, y: made.y - fontHeight / 2 }], meter), step)) return false;
    select([made.id]);
    return true;
  };

  /** Asked in the handler: `nav` may have changed the tool or the selection just before. */
  const keepHand = (more: PersonsHand) => {
    chosenHere.current = { ...chosenHere.current, ...more, style: { ...chosenHere.current.style, ...more.style } };
    if (source.isServed) source.say({ t: 'keep-hand', change: more });
  };
  const showGrid = (isOn: boolean) => {
    wantsGrid.set(isOn);
    keepHand({ hasGrid: isOn });
  };
  const keepTool = (isOn: boolean) => {
    isKept.set(isOn);
    keepHand({ keepsTool: isOn });
  };
  const isAllOf = (type: 'freedraw' | 'line' | 'image' | 'text', tool?: Tool) => {
    const on = pickedOf(now().elements, picksIn(now()));
    return on.length ? on.every(element => element.type === type) : chosen.value === tool;
  };
  const change: ChangeStyle = ({ arrowKind, rounded, textColor, ...set }, isMore = false, step) => {
    // Of words that are not on the drawing yet; what is drawn next keeps following its outline.
    if (textColor !== undefined && typing.value) typing.set({ ...typing.value, color: textColor });
    const corners = cornersOf(arrowKind, rounded);
    const { strokeWidth, ...others } = set;
    const isPenStyle = isAllOf('freedraw', 'pen');
    // The corners of a line or a picture are not those of the next shape.
    const isOwnCorner = isAllOf('line', 'line') || isAllOf('image');
    if (rounded !== undefined && isAllOf('line', 'line')) isLineRound.set(rounded);
    if (strokeWidth !== undefined && isPenStyle) penWidth.set(strokeWidth);
    const look = { ...(isPenStyle ? others : set), ...(isOwnCorner ? {} : corners) };
    // A color chosen for text by itself goes before one the app set.
    const isWords = typed ? !container : isAllOf('text', 'text');
    const next = { ...style.value, ...look, ...(isWords && set.strokeColor !== undefined && textColor === undefined ? { textColor: undefined } : {}) };
    style.set(next);
    tellNav(nav, { style: styleOfNext(chosen.value, next, isPenStyle ? strokeWidth : undefined) });
    const on = typed?.id && !picks.value.length ? [typed.id] : picks.value;
    if (on.length) {
      const what = Object.keys(set).join();
      const { current: before } = slid;
      styleStep.current ??= isMore && before.what === what && epochNow() - before.at < LATE_MS ? before.step : newId();
      if (!isMore) slid.current = { step: styleStep.current, what, at: epochNow() };
      commit(styleOps(now(), on, { ...set, ...corners, textColor }, meter), step ?? styleStep.current);
    }
    if (isMore) return;
    styleStep.current = null;
    keepHand({ style: look, ...(isPenStyle && strokeWidth !== undefined ? { penWidth: strokeWidth } : {}), isLineRound: isLineRound.value });
  };

  const ids = () => new Set(picks.value);
  const duplicate = () => {
    const copies = copied(now().elements, ids(), 16, 16);
    if (!commit(addCopiesOps(now(), copies, meter))) return;
    select(copies.filter(element => !(element.type === 'text' && element.containerId)).map(({ id }) => id));
  };
  const remove = () => {
    if (act.current && MAKES.has(act.current.kind)) return;
    // What is being dragged does not come back when it is let go.
    if (act.current) {
      act.current = null;
      show(idle);
    }
    const points = pointsIn(nearIn(now()));
    const line = points && nearIn(now()).get(linePoints.value!.id);
    const left = line && withoutPoints(line, points);
    if (left) return void commit(replaceOps(now(), left, meter));
    if (!picks.value.length || !commit(deletePickedOps(now(), ids()))) return;
    select([]);
  };
  /** Takes off what is on the clipboard by now, and nothing else. */
  const takeCut = (taken: Clip) => {
    const ops = cutOps(now(), taken);
    if (!ops) return source.tell({ code: 'NOT_CUT', message: 'What was to be cut changed meanwhile.' });
    if (commit(ops)) select(picks.value.filter(id => nearIn(now()).find(id)));
  };
  const cut = () => {
    const taken = cutOf(now(), ids());
    if (!taken.elements.length) return;
    const words = wordsFor(taken);
    // A page alone cannot keep it for longer than it is there itself.
    if (STAND_IN.test(words) && !source.isServed) return source.tell({ code: 'TOO_LONG', message: 'The selection is too large to cut.' });
    // What is cut is nowhere else: it stays until the clipboard has it, and Logic what the clipboard does not take.
    void Promise.all([keepClip(taken, words, true), toClipboard(words)]).then(isThere => (isThere.every(Boolean) ? takeCut(taken) : source.tell({ code: 'NOT_CUT', message: 'The clipboard did not take it.' })));
  };
  /** Hands words to the system's clipboard, and tells whether it has them. Without it the board's own Paste still works. */
  const toClipboard = async (text: string): Promise<boolean> => {
    try {
      await copyText(text);
      return true;
    } catch (error) {
      report('copying failed', error);
      return false;
    }
  };
  const copy = () => {
    if (!picks.value.length) return;
    const taken = clipOf(now(), ids());
    const words = wordsFor(taken);
    void keepClip(taken, words);
    void toClipboard(words).then(isThere => { isClipHere = !isThere; });
  };
  const wordsIn = (wanted: ReadonlySet<string>, among: readonly DrawingElement[] = now().elements) => {
    return among.filter((element): element is TextElement => element.type === 'text' && !element.isDeleted && (wanted.has(element.id) || (element.containerId !== null && wanted.has(element.containerId)))).map(({ originalText }) => originalText).join('\n');
  };
  /** Hands over what is no part of a drawing. The board's own Paste then no longer brings what was copied before. */
  const toClipboardInstead = (text: string) => {
    const was = clip;
    void toClipboard(text).then(isThere => {
      if (!isThere || clip !== was) return;
      dropClip();
      source.say({ t: 'keep-clip', name: '', ids: [], isCut: false, isMore: false });
    });
  };
  const copyWords = () => toClipboardInstead(wordsIn(ids()));
  const copySvg = (options: Pick<SvgOptions, 'dark' | 'hasBackground'> = { hasBackground: false }) => {
    const svg = drawingToSvg(now(), { ...(picks.value.length ? { ids: ids() } : {}), ...options, fonts });
    if (bytesOf(svg) <= MOST_COPIED) toClipboardInstead(svg);
    else source.tell({ code: 'TOO_LONG', message: 'The selection is too large to copy as a picture.' });
  };
  /** Logic can ask where a file goes and put a picture on the clipboard, a page cannot. */
  const toPicture = (then: (path: string) => void, options: HuapingImageOptions = {}) => {
    toImage(picks.value.length ? { ...options, ids: picks.value } : options).then(
      then,
      error => {
        report('making a picture failed', error);
        source.tell({ code: (error as { code?: unknown } | null)?.code === 'TOO_FULL' ? 'TOO_FULL' : 'PICTURE_FAILED', message: String(error) });
      },
    );
  };
  const exportAs = (choice: PictureChoice, isCopy: boolean) => {
    const { type, scale, hasBackground, dark } = choice;
    const name = label || huapingText('@huaping.canvas');
    const part = picks.value.length ? { ids: picks.value } : {};
    lastPicture.current = choice;
    keepHand({ picture: choice });
    isExporting.set(false);
    takeKeys();
    if (type === 'png') toPicture(isCopy ? sendPicture : path => source.say({ t: 'save-picture', path, name }), { scale, hasBackground, dark });
    else if (isCopy) copySvg({ hasBackground, dark });
    else source.say({ t: 'save-file', name, ...part, ...(type === 'svg' ? { svg: { dark, hasBackground, fonts: look.fonts } } : {}) });
  };
  /** Logic forgets what it keeps once the picture is on the clipboard. */
  const sendPicture = (path: string) => {
    dropClip();
    source.say({ t: 'copy-picture', path });
  };
  const copyPicture = () => toPicture(sendPicture);
  const openShelf = () => {
    if (!endTyping()) return;
    isShelfOpen.set(true);
    if (!shelf.value) source.say({ t: 'read-shapes' });
  };
  const placeShape = ({ elements: some }: KeptShape) => {
    isShelfOpen.set(false);
    paste({ elements: some, files: {} }, middle());
    takeKeys();
  };
  const keepShape = () => {
    source.say({ t: 'keep-shape', ids: [...ids()] });
    openShelf();
  };
  const startBrush = () => {
    copyStyle();
    several.set(false);
    const { arrowKind, rounded, ...look } = copiedLook!;
    brush.set({ ...look, ...cornersOf(arrowKind, rounded) });
  };
  /** Only what the shape has: what it is given to keeps the rest of its own look. */
  const copyStyle = () => {
    const [from] = amongIn(now(), picksIn(now()));
    if (from) copiedLook = inHex(lookOf(from, now().elements));
  };
  const pasteStyle = () => { if (copiedLook) change(copiedLook); };
  const flip = (axis: 'x' | 'y') => commit(flipOps(now(), ids(), axis, meter));
  /** As text other apps read, or named when it is too much for them. */
  const wordsFor = (own: Clip): string => {
    const text = clipTextWithin(own, MOST_COPIED);
    if (text !== null && bytesOf(text) <= MOST_COPIED) return text;
    return standInFor(own);
  };
  /** Keeps it for the board's own Paste. Answers whether other boards, and this one opened again, will have it too. */
  const keepClip = (what: Clip, words: string, isCut = false): Promise<boolean> => {
    clipWords = words;
    isClipHere = false;
    clip = what;
    const isTooLarge = STAND_IN.test(words);
    clipName = isTooLarge ? words : standInFor(what);
    // Also what the clipboard does take: an app may not be let read it again.
    const isKept = source.keepClip(clipName, what.elements.map(({ id }) => id), isCut);
    void isKept.then(isThere => { if (!isThere && clip === what) clipName = ''; });
    return isTooLarge ? isKept : Promise.resolve(true);
  };
  const clipIn = (text: string): Clip | null => (clip && text === clipWords ? clip : parseClip(text));
  const paste = (what: Clip | null, to: Point): boolean => {
    if (!what?.elements.length) return true;
    const { ops, ids: made } = pasteOps(now(), what, to, meter);
    if (!commit(ops)) return false;
    pickTool('select');
    select(made);
    if (what.isPart) tellPart();
    return true;
  };
  const tellPart = () => source.tell({ code: 'NOT_ALL_ADDED', message: 'Some of what was pasted or dropped could not be added.' });
  const pointed = (): Point => (lastAt.current ? onDrawing(at(), ...lastAt.current) : middle());
  const canRead = source.isServed;
  /** The menu's Paste: only Logic can read the system's clipboard. */
  const pasteHere = () => {
    if (!canRead) return void paste(clip, pointed());
    pasteAt.current = pointed();
    source.say({ t: 'read-clipboard' });
  };
  const mostWide = () => (Math.min(size.value.width, size.value.height) * 0.6) / at().zoom;
  const addFiles = (files: readonly PastedFile[], isAll = true, [x, y] = pointed()) => {
    if (!canAddFiles) return tellPart();
    if (files.length) source.say({ t: 'pick-image', x, y, most: mostWide(), files: files.slice(0, MOST_FILES) });
    if (!isAll || files.length > MOST_FILES) tellPart();
  };
  /** Words come as they are; an address then gets its link and a table its cells, which one undo takes back. */
  const writePasted = (text: string, to: Point) => {
    if (!write(text.trim(), to, true)) return;
    const [id] = picks.value;
    if (/^https?:\/\/\S+$/i.test(text.trim())) return void commit(styleOps(now(), [id], { link: text.trim() }, meter));
    // The words were a step of their own, so that an undo gives them back.
    const flow = flowIn(text);
    const sequence = flow ? null : sequenceIn(text);
    const cells = flow || sequence ? null : tableIn(text);
    const made = flow ? flowOf(flow, to, style.value, meter) : sequence ? sequenceOf(sequence, to, style.value, meter) : cells && tableOf(cells, to, style.value, meter);
    if (!made?.length || !commit([...deletePickedOps(now(), [id]), ...addOps(now(), made, meter)])) return;
    select(made.filter(each => each.type !== 'text' || !each.containerId).map(each => each.id));
    if (flow || sequence) reveal(union(made.map(boundsOf))!);
  };
  const pasteWords = (text: string, to: Point) => {
    const from = clipIn(text);
    if (from) paste(from, to);
    // Words that stand for something are never what was meant.
    else if (STAND_IN.test(text) && source.isServed) source.say({ t: 'paste-kept', name: text, x: to[0], y: to[1] });
    else if (STAND_IN.test(text)) source.tell({ code: 'CLIP_GONE', message: 'What was copied was too large for the clipboard, and the page that had it is gone.' });
    else if (text.trim()) writePasted(text, to);
    // What the system's clipboard did not take is only here.
    else if (isClipHere) paste(clip, to);
  };
  const pasteText = (text: string, files: readonly PastedFile[], isAll: boolean) => {
    if (!files.length && isAll) return pasteWords(text, pointed());
    if (!canAddFiles) {
      if (text.trim()) pasteWords(text, pointed());
      return tellPart();
    }
    addFiles(files, isAll);
    // Copied files come with their names as text; other words are more than the picture beside them.
    const names = new Set(files.flatMap(({ name, path }) => [name, path]));
    const words = text.split('\n').filter(line => line.trim() && !names.has(line.trim().replace(/^.*[\\/]/, '')));
    const [x, y] = pointed();
    if (words.length) pasteWords(text, [x, y + mostWide() / 2 + UNDER_PICTURE]);
  };
  const setLocked = (isLocked: boolean) => commit(lockOps(now(), ids(), isLocked));
  const group = () => {
    // They are one from now on, which a finger drags.
    if (commit(groupOps(now(), ids(), meter, scope.value))) several.set(false);
  };
  const frame = () => {
    const made = frameAround(now(), ids(), style.value);
    if (made && commit(addOps(now(), [made], meter))) select([made.id]);
  };
  const ungroup = () => commit(ungroupOps(now(), ids(), meter, scope.value));
  const fitAll = () => settle(null);
  const showBox = (box: Box) => settle(fitted(box, size.value, 1, inset));
  /** Brings a box into sight at the zoom there is, and moves nothing when it can be seen. */
  const reveal = (box: Box) => {
    if (isWithin(box, at(), size.value, inset)) return;
    const { zoom: own } = at();
    if (box.width * own > size.value.width - inset.left - inset.right || box.height * own > size.value.height - inset.top - inset.bottom) return showBox(box);
    const [x, y] = onScreen(at(), middleOf(box));
    settle(panned(at(), (inset.left + size.value.width - inset.right) / 2 - x, (inset.top + size.value.height - inset.bottom) / 2 - y));
  };
  const zoomTo = (next: number) => settle(settledCamera(zoomedAt(at(), size.value.width / 2, size.value.height / 2, next / at().zoom)));
  const zoom = (direction: 1 | -1) => zoomTo(zoomStep(at().zoom, direction));
  const opened = useRef<string | undefined>(undefined);
  /** Where the page wants the board opened: what an agent only suggests counts too. */
  const openedBox = (id: string | undefined) => (id === undefined ? null : boxAround([id], [...now().elements, ...(waiting?.put ?? [])]));
  const boxAround = (wanted: Iterable<string>, among: readonly DrawingElement[] = now().elements) => {
    const all = new Set(wanted);
    return union(among.filter(({ id, isDeleted }) => all.has(id) && !isDeleted).map(boundsOf));
  };
  /** Steps of the arrow keys not made yet; whatever is done next comes after them. */
  const behind = useRef<{ readonly id: string; readonly ids: readonly string[]; readonly by: readonly [number, number] } | null>(null);
  const catching = useTimer();
  const catchUp = () => {
    const { current: steps } = behind;
    if (!steps) return;
    behind.current = null;
    commit(moveOps(now(), steppedOnly(now(), steps.ids), ...steps.by), steps.id);
  };
  late.current = catchUp;
  const turn = (direction: 'undo' | 'redo') => {
    // What is still being typed is the last step, not what it is typed on.
    if (!endTyping() || !fields.current!.end()) return;
    catchUp();
    // Of a stored version that can only be read there is still a way back to the person's own.
    if (isShut) return;
    // Anything but the cropping itself is another matter, and Escape is not to touch it.
    if (direction === 'redo' || lastStep.current !== cropped.value?.step) cropped.set(null);
    lastStep.current = null;
    // A line still being made is what an undo means first.
    if (path.current && direction === 'undo') {
      path.current = withoutPoint(path.current);
      if (path.current) showPath(null);
      else dropPath();
    } else {
      turning.current = present;
      nudged.current.at = -Infinity;
      source.say({ t: direction });
    }
  };
  /** By a tap of two fingers, which nothing on the board shows: it says so, as the redo is at hand. */
  function tapUndo(): void {
    if (!hasPath.value && !state?.canUndo) return;
    turn('undo');
    haptics();
    tellHand('undone');
  }
  const openFind = () => {
    if (!endTyping()) return;
    isFinding.set(true);
    finder.focus();
  };
  const showMatch = (id: string) => {
    if (!readOnly) {
      pickTool('select');
      select([id]);
    }
    const box = boxAround([id]);
    if (!box) return;
    const element = present.get(id);
    const words = element?.type === 'text' ? element : labelIn(drawing, id);
    if (at().zoom < 1 && words && words.fontSize * at().zoom < LEAST_LETTER) showBox(box);
    else reveal(box);
  };
  const target = {
    fit: fitAll,
    show: (wanted: string | Iterable<string>) => {
      const box = boxAround(wanted);
      if (box) showBox(box);
    },
    showBox,
    setZoom: zoomTo,
    setTool: (next: Tool) => {
      if (!offered.includes(next)) throw Error(`Huaping: "${next}" is not among the board's \`tools\`: ${offered.join(', ')}.`);
      pickTool(next);
    },
    select: (wanted: string | Iterable<string>) => {
      pickTool('select');
      select([...new Set(wanted)].filter(nearIn(now()).get));
    },
    setStyle: (next: Partial<Style>) => {
      const { rounded, elbowed, ...set } = soundStyle(next, 'nav.setStyle');
      const isRound = rounded ?? style.value.rounded;
      if (set.textColor !== undefined) style.set({ ...style.value, textColor: set.textColor });
      change({ ...set, ...(elbowed === undefined ? (rounded === undefined ? {} : { rounded }) : { arrowKind: elbowed ? 'elbow' : isRound ? 'curved' : 'straight' }) });
    },
    edit: (recipe: (plan: Sketch) => unknown) => {
      if (!endTyping()) return;
      const plan = sketch(now());
      try {
        runRecipe(recipe, plan);
      } catch (error) {
        if (!(error instanceof SketchError)) throw error;
        return source.tell({ code: error.code, message: error.message });
      }
      commit(plan.ops());
    },
    pickImage: () => { if (state?.canPickImage && !source.isLost) pickImage(); },
    openFind,
    undo: () => turn('undo'),
    redo: () => turn('redo'),
    toImage: (...options: Parameters<typeof toImage>) => {
      endTyping();
      return toImage(...options);
    },
  };
  /** Takes the laser, or puts it away, where there is no other tool. */
  const point = (isOn: boolean) => {
    if (isOn && !offered.includes('laser')) return target.setTool('laser');
    if (!isOn) act.current = null;
    chosen.set(isOn ? 'laser' : 'select');
    tellNav(nav, { tool: isOn ? 'laser' : 'hand' });
    cursor.set(isOn ? 'crosshair' : 'grab');
  };
  const arrive = useNavBoard(nav, readOnly ? { ...target, ...readOnlyCalls(source.tell, point) } : target);
  const canAddFiles = !readOnly && !source.isLost && source.state?.canAddFiles === true;
  /** The change of the waiting suggestion that is looked at, when they are gone through one by one. */
  const remembered = review.value?.id === suggestion?.id ? review.value : null;
  const reviewed = waiting && remembered?.isOpen ? remembered : null;
  const goTo = (next: { readonly at: number; readonly left: readonly string[] } | null) => {
    review.set(next && suggestion ? { id: suggestion.id, ...next, isOpen: true } : remembered && { ...remembered, isOpen: false });
    if (next) select([]);
    else takeKeys();
    const step = next && waiting?.steps[next.at];
    if (!step) return;
    const { id, box } = step;
    const letters = Math.min(...[...waiting.put, ...waiting.gone].map(element => (element.type === 'text' && (element.id === id || element.containerId === id) ? element.fontSize : Infinity)));
    const { zoom: own } = at();
    if (own < 1 && (letters * own < LEAST_LETTER || Math.max(box.width, box.height) * own < LEAST_SEEN)) showBox(box);
    else reveal(box);
  };
  const isIdle = !readOnly && typed === null;
  const hasPicked = isIdle && picked.length > 0;
  const { state } = source;
  const [only] = picked;
  const canType = picked.length === 1 && !only.locked && takesWords(only);
  const link = picked.length === 1 ? only.link : null;
  const openLink = link && onLinkClick ? () => onLinkClick(link, { elementId: only.id }) : undefined;
  const selectAll = () => {
    pickTool('select');
    select(now().elements.filter(element => !element.isDeleted && !element.locked && !(element.type === 'text' && element.containerId)).map(({ id }) => id));
  };
  const arrange: Arrange | undefined = picked.length > 1 && !isAllLocked
    ? { align: to => commit(alignOps(now(), ids(), to, meter, scope.value)), distribute: picked.length > 2 ? axis => commit(distributeOps(now(), ids(), axis, meter, scope.value)) : undefined }
    : undefined;
  const one = picked.length === 1 && !isAllLocked && !isLinear(picked[0]) ? picked[0] : null;
  const measure = (name: 'width' | 'height' | 'angle', value: number) => {
    const drawing = now();
    const selected = picksIn(drawing);
    const picked = amongIn(drawing, selected);
    const [element] = picked;
    if (!element) return;
    if (picked.length > 1) {
      const box = union(picked.map(boundsOf));
      if (!box || name === 'angle') return;
      // Several keep their proportions, as when their corner is pulled.
      const by = value / box[name];
      commit(resizeOps(drawing, selected, box, { ...box, width: box.width * by, height: box.height * by }, meter));
      return;
    }
    const { angle } = element;
    // A stroke may start anywhere in its box.
    const { x, y, width, height } = boxOf(element);
    if (name === 'angle') return void commit(turnOps(drawing, selected, (value * Math.PI) / 180 - angle, centerOf(element), meter));
    // A picture keeps its proportions.
    const by = value / element[name];
    const size = element.type === 'image' ? { width: width * by, height: height * by } : { width, height, [name]: value };
    // What is turned grows about its middle, as its corner would wander otherwise.
    const to = angle ? { x: x + (width - size.width) / 2, y: y + (height - size.height) / 2, ...size } : { x, y, ...size };
    commit(resizeOps(drawing, selected, { x, y, width, height }, to, meter));
  };
  const unlockAll = () => commit(lockOps(now(), now().elements.filter(({ locked }) => locked).map(({ id }) => id), false));
  const selectInside = picked.length === 1 && isFrame(picked[0]) && elements.some(({ frameId, isDeleted }) => frameId === picked[0].id && !isDeleted)
    ? () => { const { id } = picked[0]; select(now().elements.filter(element => element.frameId === id && !element.isDeleted && !element.locked && !(element.type === 'text' && element.containerId)).map(each => each.id)); }
    : undefined;
  const picturing = hasExport && source.isServed && !isBlank ? { copyPicture, savePicture: () => isExporting.set(true) } : {};
  const hasShelf = state?.canKeepShapes === true && !readOnly;
  const openCommands = () => { if (endTyping()) isAsking.set(true); };
  const settings = useSteadyCalls({ onPaper: (color: string) => void commit([{ op: 'background', color }]), onGrid: showGrid, onKeep: keepTool });
  const paper = useSteady({ color: drawing.appState.viewBackgroundColor, onChange: settings.onPaper });
  const gridRow = useSteady({ value: grid !== null, onChange: settings.onGrid });
  /** What can be done with the board itself, whatever is picked. */
  const boardActions: BoardActions = { commands: openCommands, ...(isIdle ? { openShelf: hasShelf ? openShelf : undefined, paste: canRead || clip ? pasteHere : undefined, selectAll: !isBlank ? selectAll : undefined, unlockAll: elements.some(({ locked, isDeleted }) => locked && !isDeleted) ? () => void unlockAll() : undefined, paper, grid: gridRow } : {}), ...picturing, find: !isBlank ? openFind : undefined, fit: fitAll };
  const alike = hasPicked ? alikeTo(elements, selected) : [];
  const remade = ({ ops, ids: made }: { readonly ops: readonly DrawingOp[]; readonly ids: readonly string[] }) => {
    if (commit(ops)) select(made);
  };
  const wordsOut = () => remade(wordsOutOps(now(), picks.value.filter(id => now().elements.find(element => element.id === id)?.type !== 'arrow'), meter));
  const apart = hasPicked && !readOnly ? wordsAndShape(picked.filter(({ id }) => selected.has(id))) : null;
  const putInside = apart && !labelIn({ elements }, apart.holder.id) ? () => {
    const both = wordsAndShape(pickedOf(now().elements, picksIn(now())));
    if (both && commit(wordsInOps(now(), both, meter))) select([both.holder.id]);
  } : undefined;
  const shapeAround = () => remade(shapesAroundOps(now(), picks.value, style.value, meter));
  const pair = hasPicked ? connection(drawing, picksIn(drawing)) : null;
  const actions: BoardActions = !hasPicked
    ? boardActions
    : isAllLocked
      ? { copy, unlock: () => setLocked(false), openLink }
      : {
          connect: pair ? () => {
            const arrow = arrowBetween(...pair, style.value);
            several.set(false);
            follow({ ops: addOps(now(), [arrow], meter), selected: new Set([arrow.id]) });
          } : undefined,
          cut,
          editText: canType ? () => typeOn(only.id) : undefined,
          copy,
          paste: canRead || clip ? pasteHere : undefined,
          duplicate,
          keepShape: hasShelf && picked.some(({ type }) => type !== 'image') ? keepShape : undefined,
          brush: picked.length === 1 ? startBrush : undefined,
          copyStyle: picked.length === 1 ? copyStyle : undefined,
          pasteStyle: copiedLook ? pasteStyle : undefined,
          copyWords: wordsIn(selected, elements) ? copyWords : undefined,
          // Where Logic is there, the export window has it.
          copySvg: hasExport && !source.isServed ? () => copySvg() : undefined,
          ...picturing,
          commands: openCommands,
          crop: pixels && !cropping && isImage(image) ? () => startCrop(image) : undefined,
          flip,
          ...arrange,
          order: move => commit(orderOps(now(), ids(), move)),
          group: picked.length > 1 ? group : undefined,
          ungroup: picked.some(element => groupOf(element, scope.value) !== null) ? ungroup : undefined,
          frame: picked.some(isFrame) ? undefined : frame,
          selectInside,
          selectAlike: alike.length > picks.value.length ? () => select(alikeTo(now().elements, picksIn(now()))) : undefined,
          wordsOut: picked.some(element => element.type !== 'arrow' && element.type !== 'text' && labelIn({ elements }, element.id)) ? wordsOut : undefined,
          wordsIn: putInside,
          shapeAround: !putInside && picked.some(element => element.type === 'text' && !element.containerId) ? shapeAround : undefined,
          lock: () => setLocked(true),
          link: () => linked.set({ ids: picks.value, was: link ?? '', step: newId() }),
          openLink,
          remove,
        };
  const menuActions: BoardActions = useSteadyCalls(elementMenu && !readOnly ? { ...actions, own: elementMenu(hasPicked ? picked : noElements) } : actions);
  /** Selects an element with its group; while several are picked it joins them, or with `canLeave` leaves them again. */
  const pick = (id: string, canLeave = false) => {
    const { elements: all } = now();
    const found = pickedWith(all, id, scope.value);
    if (!isAdding) return select(found);
    const isIn = found.every(each => selected.has(each));
    select(isIn ? (canLeave ? picks.value.filter(each => !found.includes(each)) : picks.value) : [...new Set([...picks.value, ...unlocked(all, found)])]);
  };
  /** The menu is about what is under the pointer; a press on something else picks that first. */
  const onMenu = (isOpen: boolean) => {
    if (!isOpen) {
      if (!linked.value) takeKeys();
      return;
    }
    act.current = null;
    pan.current = null;
    show(idle);
    if (!lastAt.current) return;
    const point = onDrawing(at(), ...lastAt.current);
    const hit = elementAt(now().elements, point, (isCoarse ? 14 : 6) / at().zoom, true);
    if (hit) {
      if (!selected.has(hit.id)) pick(hit.id);
      return;
    }
    // Beside what is picked it is the menu of the board.
    const box = boxAround(picks.value);
    if (box && !contains(box, { x: point[0], y: point[1], width: 0, height: 0 })) select([]);
  };

  const unlessAsked = <Args extends readonly unknown[]>(run: (...args: Args) => void) => (...args: Args) => {
    // On a touch screen this is how a keyboard beside it shows itself.
    if (isCoarse && !hasKeys.value) hasKeys.set(true);
    if (!asked.current.leave && !asked.current.theirs && !linked.value && !isHelping.value && !isAsking.value && !isExporting.value && !isShelfOpen.value) run(...args);
  };
  /** With the laser in hand somebody shows the drawing: a key that slips must not change it. */
  const unlessPointing = <Args extends unknown[]>(run: (...args: Args) => void) => unlessAsked((...args: Args) => { if (tool !== 'laser') run(...args); });
  // A line still being made is taken back first.
  const canUndo = !isShut && (hasPath.value || state?.canUndo === true);
  const canRedo = !isShut && state?.canRedo === true;
  const canSaveNow = state?.hasSave === true && !source.isLost && !isOnlyRead;
  useKeyCommand(DIGITS, unlessAsked((digit: (typeof DIGITS)[number]) => {
    const next = offered[DIGITS.indexOf(digit)];
    if (next) pickTool(next);
  }), { enabled: isIdle });
  useKeyCommand('Mod+D', unlessPointing(duplicate), { enabled: hasPicked && !isAllLocked });
  useKeyCommand('Mod+K', unlessPointing(() => linked.set({ ids: picks.value, was: link ?? '', step: newId() })), { enabled: hasPicked && !isAllLocked });
  useKeyCommand('Mod+G', unlessPointing(group), { enabled: hasPicked && !isAllLocked && picked.length > 1 });
  useKeyCommand('Mod+Shift+G', unlessPointing(ungroup), { enabled: hasPicked && !isAllLocked });
  useKeyCommand('Mod+Shift+L', unlessPointing(() => setLocked(!isAllLocked)), { enabled: hasPicked });
  useKeyCommand('Mod+Shift+C', unlessAsked(copyStyle), { enabled: hasPicked && picked.length === 1 });
  useKeyCommand('Mod+Shift+V', unlessPointing(pasteStyle), { enabled: hasPicked && !isAllLocked });
  const sizeWords = (isLarger: boolean) => void commit(wordSizeOps(now(), picks.value, isLarger, meter));
  useKeyCommand('Mod+Shift+.', unlessPointing(() => sizeWords(true)), { enabled: hasPicked && !isAllLocked });
  useKeyCommand('Mod+Shift+,', unlessPointing(() => sizeWords(false)), { enabled: hasPicked && !isAllLocked });
  useKeyCommand('Mod+Shift+P', unlessAsked(copyPicture), { enabled: 'copyPicture' in picturing && isIdle });
  useKeyCommand('Mod+Enter', unlessPointing(() => typeOn(only.id)), { enabled: hasPicked && canType });
  useKeyCommand('Mod+0', unlessAsked(() => zoomTo(1)));
  useKeyCommand('Mod+1', unlessAsked(fitAll));
  useKeyCommand('Mod+2', unlessAsked(() => { const box = boxAround(picks.value); if (box) showBox(box); }), { enabled: picked.length > 0 });
  useKeyCommand('Mod+Shift+ArrowUp', unlessPointing(() => arrange?.align('top')), { enabled: hasPicked && arrange !== undefined });
  useKeyCommand('Mod+Shift+ArrowDown', unlessPointing(() => arrange?.align('bottom')), { enabled: hasPicked && arrange !== undefined });
  useKeyCommand('Mod+F', unlessAsked(openFind));
  useKeyCommand('Mod+/', unlessAsked(openCommands));
  const nudge = (dx: number, dy: number, isFar: boolean, time: number) => {
    if (!picks.value.length || tool === 'laser') {
      settle(panned(at(), -dx * PAPER_STEP * (isFar ? 5 : 1), -dy * PAPER_STEP * (isFar ? 5 : 1)));
      return;
    }
    if (isAllLocked) return;
    const what = [...ids()].join();
    const isOn = what === nudged.current.what && time - nudged.current.at < NUDGES_MS;
    if (!isOn) catchUp();
    nudged.current = { what, id: isOn ? nudged.current.id : newId(), at: time };
    const by = grid ? grid * (isFar ? gridStep : 1) : isFar ? 10 : 1;
    const step = [dx * by, dy * by] as const;
    const { current: waiting } = behind;
    if (waiting) return void (behind.current = { ...waiting, by: [waiting.by[0] + step[0], waiting.by[1] + step[1]] });
    // A held key that comes faster than the board can follow goes on in larger steps.
    if (epochNow() - time > NUDGE_LATE_MS) {
      behind.current = { id: nudged.current.id, ids: [...ids()], by: step };
      catching.after(1, catchUp);
    } else commit(moveOps(now(), steppedOnly(now(), ids()), ...step), nudged.current.id);
  };
  /** Goes on to the next shape of a diagram, or with `isBack` to the one before, and returns it. At the end, or with a side to go `to`, makes one there with its words open. */
  const grow = (id: string, isBack: boolean, to?: Point) => {
    const known = isBack ? grownFrom(now(), id) : to ? null : grownTo(now(), id, cameFrom.current);
    if (known) {
      cameFrom.current = isBack ? id : null;
      select([known]);
      const box = boxAround([known]);
      if (box) reveal(box);
      return known;
    }
    if (isBack) return null;
    const side = to ?? flowInto(now(), id) ?? growSide.current;
    const grown = growOps(now(), id, side, style.value, meter);
    if (!grown || !commit(grown.ops)) return null;
    growSide.current = side;
    select([grown.madeId]);
    const box = boxAround([grown.madeId]);
    if (box) reveal(box);
    typeOn(grown.madeId);
    return null;
  };
  /** Puts what the tool makes in the middle of the view, clear of what is centered there, and opens the words. */
  const placeOne = () => {
    let [x, y] = middle();
    const centers = now().elements.filter(({ isDeleted }) => !isDeleted).map(element => middleOf(boundsOf(element)));
    while (centers.some(center => distance(center, [x, y]) < STACK_STEP / 2)) [x, y] = [x + STACK_STEP, y + STACK_STEP];
    // A tap would open the words of what is there; from the keyboard nobody chose that.
    if (chosen.value === 'text') return follow({ ops: [], isToolDone: true, textAt: [x, y] });
    const board = boardNow();
    const outcome = finish(board, begin(board, { point: [x, y], pressure: undefined, shiftKey: false, altKey: false, isFree: false }));
    const [madeId] = outcome.selected ?? [];
    follow(madeId ? { ...outcome, editId: madeId } : outcome);
  };
  const keyed = useSteadyCalls({
    tab: picked.length === 1 && canGrow(only) ? unlessPointing((isBack: boolean) => void grow(only.id, isBack)) : undefined,
    undo: unlessAsked(() => turn('undo')), redo: unlessAsked(() => turn('redo')), selectAll: unlessPointing(selectAll),
    remove: unlessPointing(() => { if (!isAllLocked) remove(); }),
    copy: unlessAsked(copy), cut: unlessPointing(cut),
    escape: unlessAsked(() => {
      if (dropper.value) dropper.set(null);
      else if (path.current) endPath();
      else if (cropping && !act.current) endCrop(true);
      else if (act.current && act.current.kind !== 'laser') {
        act.current = null;
        show(idle);
      } else if (linePoints.value) linePoints.set(null);
      else if (chosen.value !== 'select') pickTool('select');
      else if (brush.value) brush.set(null);
      else if (isAdding) several.set(false);
      else if (scope.value) scope.set(null);
      else select([]);
    }),
    enter: unlessPointing(() => {
      if (path.current) endPath();
      else if (cropping) endCrop();
      else if (PLACED.has(chosen.value)) placeOne();
      else if (canType) typeOn(only.id);
      else if (pixels && isImage(image)) startCrop(image);
    }),
    shiftEnter: unlessPointing(() => { if (picked.length === 1 && canGrow(only)) grow(only.id, false, [0, 1]); }),
    nudge: unlessAsked(nudge), paste: unlessPointing(pasteText),
    letter: unlessAsked((letter: string, isUpper: boolean) => {
      const isPointing = tool === 'laser';
      if (isUpper && (letter === 'h' || letter === 'v') && picks.value.length && !isAllLocked) return isPointing ? undefined : void flip(letter === 'h' ? 'x' : 'y');
      const next = LETTERS[letter] ?? (/\d/.test(letter) ? offered[DIGITS.indexOf(letter as (typeof DIGITS)[number])] : undefined);
      if (next && offered.includes(next)) pickTool(next);
      else if (letter === 'q') keepTool(!isKept.value);
      else if (letter === ' ') {
        const before = beforeHand.current ?? 'select';
        beforeHand.current = chosen.value === 'hand' ? null : chosen.value;
        pickTool(chosen.value === 'hand' ? before : 'hand');
      } else if (isPointing && (letter in ORDERS || 'isg'.includes(letter))) return;
      else if (letter === 'i' && isStyled && (isUpper ? rows.hasFill : rows.hasColor)) takeColor(isUpper ? 'fill' : 'stroke');
      else if ((letter === 's' || letter === 'g') && !isPhone && isStyled && (letter === 's' ? rows.hasColor : rows.hasFill)) palette.set(letter === 's' ? 'stroke' : 'fill');
      else if (letter in ORDERS && picks.value.length && !isAllLocked) commit(orderOps(now(), ids(), ORDERS[letter]));
      else if (letter === '+' || letter === '=') zoom(1);
      else if (letter === '-') zoom(-1);
      else if (letter === '#') showGrid(grid === null);
      else if (letter === '?') isHelping.set(true);
    }),
  });
  endOfAll.current = () => {
    endPath();
    const isAll = endTyping() && fields.current!.end();
    tellOpen();
    return isAll;
  };
  const saveNow = () => {
    catchUp();
    // Asked for from where an address is typed, it goes on being typed.
    if (linked.value ? fields.current!.take() : endAll()) source.say({ t: 'save' });
    tellOpen();
  };
  useKeyCommand('Mod+S', () => { if (!asked.current.leave && !asked.current.theirs && !isHelping.value && !isExporting.value) saveNow(); }, { enabled: canSaveNow });

  // An auto-saving drawing is at risk only when saving does not work.
  const isUnsaved = state !== null && (state.hasSave && state.autoSaved && !state.missing ? state.saveStatus === 'failed' || state.saveStatus === 'conflict' : state.saveStatus !== 'saved');

  void covered.value;
  const { hidden, faded } = shown.current;
  const hiddenNow = (existing && typed) || ghost?.replaced.size ? new Set([...hidden, ...(existing && typed ? [existing.id] : []), ...(ghost?.replaced ?? [])]) : hidden;
  const fadedNow = ghost?.gone.length ? new Set([...faded, ...ghost.gone.map(({ id }) => id)]) : faded;
  const keptFaded = useRef<ReadonlySet<string>>(nobody);
  if (!isSame(keptFaded.current, fadedNow)) keptFaded.current = fadedNow;
  const keptHidden = useRef<ReadonlySet<string>>(nobody);
  if (!isSame(keptHidden.current, hiddenNow)) keptHidden.current = hiddenNow;
  // A frame whose name is being typed is shown without it.
  const shownElements = useRef<{ from: Drawing['elements']; id: string | null; list: Drawing['elements'] } | null>(null);
  const unnamed = edited && isFrame(edited) ? edited.id : null;
  if (shownElements.current?.from !== elements || shownElements.current.id !== unnamed)
    shownElements.current = { from: elements, id: unnamed, list: unnamed ? elements.map(element => (element.id === unnamed ? ({ ...element, name: null } as DrawingElement) : element)) : elements };

  const onItem = (id: string) => {
    if (!isAdding) pickTool('select');
    pick(id, true);
    takeKeys();
  };
  const hands = useSteadyCalls({ onPointer, onPinch, onMenu, onItem, onTool: pickTool, onTurn: turn, onSave: saveNow, onShelf: openShelf, onMeasure: measure, onTakeColor: takeColor, onImage: () => pickImage(), onFinger: (isOn: boolean) => setFinger(isOn), onSeveral: () => { if (tool !== 'select') pickTool('select'); several.set(!isAdding); }, onPanel: () => liftPicked(), onDrop: ({ files, omitted }: { readonly files: readonly PastedFile[]; readonly omitted: readonly unknown[] }) => addFiles(files, !omitted.length), onWheel: ({ deltaX, deltaY }: { readonly deltaX: number; readonly deltaY: number }) => camera.set(panned(at(), -deltaX, -deltaY)) });
  /** An answer is about the drawing with the words being typed in it. */
  const answered = useSteadyLive({ ...source, say: message => { if (endAll()) source.say(message); }, save: async () => endAll() && source.save() });
  const isWide = layout === 'wide';
  /** The bars at the top are the same distance from both edges, so half of what the tools leave is the first one's. */
  const isShort = !isWide || env.textScale >= 1.5 || (hasToolbar && !readOnly && (size.value.width - toolWidth.value) / 2 - EDGE - 8 < HISTORY_WORDS);
  const rows = useSteady(rowsFor(picked, tool, elements));
  if (colors.current?.elements !== elements) colors.current = { elements, used: colorsIn(elements) };
  const [kind] = picked;
  const shape = picked.length > 0 && !isAllLocked && picked.every(isPlainShape)
    ? { value: picked.every(({ type }) => type === kind.type) ? (kind.type as PlainShape) : undefined, onChange: (next: PlainShape) => void commit(reshapeOps(now(), ids(), next, meter)) }
    : undefined;
  const panelStyle = useRef<{ picked: Drawing['elements']; elements: Drawing['elements']; style: Style; value: ShownStyle } | null>(null);
  const nextStyle = styleOfNext(tool);
  if (panelStyle.current?.picked !== picked || panelStyle.current.elements !== elements || panelStyle.current.style !== nextStyle)
    panelStyle.current = { picked, elements, style: nextStyle, value: styleOf(picked, elements, nextStyle) };
  const tenths = (value: number) => Math.round(value * 10) / 10;
  const pickedBounds = union(picked.map(boundsOf));
  const around = picked.length > 1 && !isAllLocked ? pickedBounds : null;
  const measures = useSteady(around && around.width > 0 && around.height > 0 ? { width: tenths(around.width), height: tenths(around.height), onChange: hands.onMeasure } : { ...(one && one.type !== 'text' ? { width: tenths(one.width), height: tenths(one.height) } : {}), angle: one ? tenths((one.angle * 180) / Math.PI) % 360 : 0, onChange: hands.onMeasure });
  // A keyboard that comes takes half the panel away, and what is typed in would be under its edge.
  const typedIn = useRef<ElementHandle | null>(null);
  const panelProps = {
    value: panelStyle.current.value, rows, isDark: look.isDark, used: colors.current.used, palette, shape, arrange: isPhone ? undefined : arrange, measures: one || 'width' in measures ? measures : undefined, onChange: change, onTakeColor: hands.onTakeColor, hear, typedIn, testId: testId && `${testId}-style-panel`,
  };
  // Out of the way of the drawing while a color is taken from it or something on it is shown.
  const panel = isIdle && isStyled && !dropper.value && tool !== 'laser' ? <StylePanel {...panelProps} /> : undefined;
  // While words are typed only their own look can be chosen.
  const lettering = hasStylePanel && typed && !readOnly && text ? <StylePanel {...panelProps} isTyping value={{ ...style.value, ...(typed.id ? lookOf(text, elements) : {}), textColor: text.strokeColor }} onChange={container ? change : ({ textColor, ...more }, ...rest) => change({ ...more, ...(textColor === undefined ? {} : { strokeColor: textColor }) }, ...rest)} arrange={undefined} rows={{ ...rowsFor([text], 'text', elements), hasTextColor: true, hasAlign: container === null || !isLinear(container) }} group="text" /> : undefined;
  const setFinger = (isOn: boolean) => {
    pen.set(isOn ? 'both' : 'pen');
    keepHand({ finger: isOn ? 'draws' : 'moves' });
  };
  const pickImage = () => {
    const [x, y] = middle();
    source.say({ t: 'pick-image', x, y, most: mostWide() });
  };
  const toolProps = {
    tool,
    offered,
    onTool: hands.onTool,
    onShelf: hasShelf ? hands.onShelf : undefined,
    onImage: state?.canPickImage && !source.isLost && (!offers || offers.includes('image')) ? hands.onImage : undefined,
    keep: { value: isKept.value, onChange: settings.onKeep },
    ...(pen.value === 'none' ? {} : { finger: { value: pen.value === 'both', onChange: hands.onFinger } }),
    testId: testId && `${testId}-tool`,
  };
  // A keyboard on the screen leaves little of the board: only the words and their Done are there then.
  const isTypingSmall = typed !== null && isCoarse;
  const done = (isTypingSmall || ((hasPath.value || cropping) && isCoarse)) && <view className={r.topRow.pressed}><Button variant="primary" label={huapingText('@huaping.done')} onClick={() => { endPath(); endCrop(); endTyping(); }} data-testid={testId && `${testId}-done`} /></view>;
  // Where nothing can be drawn there is no toolbar to have it in.
  const laser = readOnly && hasToolbar && offered.includes('laser') ? { isOn: tool === 'laser', toggle: () => point(tool !== 'laser') } : undefined;
  const zoomBar = hasZoomBar && <ZoomBar laser={laser} camera={camera} rest={rest} onFit={fitAll} onActual={() => zoomTo(1)} onStep={zoom} isCompact={size.value.width < 820} testId={testId && `${testId}-zoom`} />;
  /** Moves the board so that the end of the words stays above what covers it, and brings back words that became so short that none is in sight. */
  const keepInSight = (left: number, top: number, right: number, bottom: number) => {
    const { width, height } = size.value;
    if (!width || !height) return;
    const [mostRight, mostBottom] = [width - 16, height - (isTypingSmall ? 24 : isPhone ? 96 : 80)];
    const dx = right < 16 ? Math.min(16 - left, mostRight - right) : Math.min(0, mostRight - right);
    const dy = bottom < inset.top ? Math.min(inset.top - top, mostBottom - bottom) : Math.min(0, mostBottom - bottom);
    if (dx || dy) camera.set(panned(at(), dx, dy));
  };
  const phonePanel = Math.max(200, size.value.height * 0.5);
  /** Moves what is picked up from under the phone's style panel, whose changes a person wants to see on it. */
  const liftPicked = () => {
    const box = boxAround(picks.value);
    if (!box) return;
    const [top, bottom] = [box.y, box.y + box.height].map(y => onScreen(at(), [0, y])[1]);
    const dy = Math.min(0, Math.max(size.value.height - inset.bottom - phonePanel - 16 - bottom, inset.top - top));
    if (dy) camera.set(panned(at(), 0, dy));
  };
  const agentBox = source.agentBatch ? boxAround(source.agentBatch.ids, elements) : null;
  const picksBox = hasPicked && !isPhone ? pickedBounds : null;
  /** What the bar at the bottom says of the tool in hand, for a pointer that has a keyboard beside it. */
  const isLow = size.value.height > 0 && size.value.height < LEAST_FOR_HINT * env.textScale;
  const hintFor = dropper.value ? 'take' : brush.value ? 'brush' : typed ? 'typing' : cropping ? 'crop' : hasPath.value ? 'path' : tool === 'hand' ? null : tool !== 'select' ? tool : hasPicked && picked.length === 1 && canGrow(only) ? 'selected' : null;
  const hint = told.value ? huapingText('@huaping.handDid', { what: told.value }) : hintFor && (dropper.value || brush.value || (isKeyed && !isPhone && !isLow)) ? huapingText('@huaping.hint', { tool: hintFor, alt: caps('Alt')[0] }) : '';
  const commands = (): readonly Command[] => {
    const own = (name: string, keys: string, run: () => void): Command => ({ id: name, label: huapingText('@huaping.shortcut', { name }), keys, run });
    return [
      ...(canUndo ? [{ id: 'undo', label: huapingText('@huaping.undo'), keys: 'Mod+Z', run: () => turn('undo') }] : []),
      ...(canRedo ? [{ id: 'redo', label: huapingText('@huaping.redo'), keys: 'Mod+Shift+Z', run: () => turn('redo') }] : []),
      ...(canSaveNow ? [{ id: 'save', label: huapingText('@huaping.save'), keys: 'Mod+S', run: saveNow }] : []),
      ...(readOnly ? [] : [own('keepTool', 'Q', () => keepTool(!isKept.value))]),
      own('zoomIn', '+', () => zoom(1)),
      own('zoomOut', '-', () => zoom(-1)),
      own('actual', 'Mod+0', () => zoomTo(1)),
      ...(hasPicked ? [own('toSelection', 'Mod+2', () => { const box = boxAround(picks.value); if (box) showBox(box); })] : []),
      ...(isKeyed ? [{ id: 'shortcuts', label: huapingText('@huaping.shortcuts'), keys: '?', run: () => isHelping.set(true) }] : []),
    ];
  };
  // Under a phone's keyboard there is room for Find or for this.
  const isCrowded = isPhone && isFinding.value && size.value.height < LEAST_FOR_BOTH * env.textScale;
  const selectionBar: SelectionBarProps | null = hasPicked && !isCrowded && !cropping && !brush.value && !dropper.value && tool !== 'laser' ? { count: picked.length, actions: menuActions, isRoomy: !isPhone, isKeyed, adding: isCoarse && !isAllLocked ? { isOn: isAdding, toggle: hands.onSeveral } : undefined, testId: testId && `${testId}-selection` } : null;
  const toolRoom = size.value.width - 2 * (EDGE + 8 + (hasHistory || toolbarActions ? HISTORY_ICONS : 0));
  const sideTop = EDGE + rowHeight.value + 8 + (topHeight.value ? topHeight.value + 8 : 0);
  const sideHeight = Math.max(0, size.value.height - sideTop - EDGE - (bottomHeight.value ? bottomHeight.value + 8 : 0));
  const barMenu: BoardActions = useSteadyCalls(elementMenu ? { ...boardActions, own: elementMenu(noElements) } : boardActions);
  const toolBar = hasToolbar && !readOnly && !isPhone && <ToolBar {...toolProps} placement={isWide ? 'bottom' : 'top'} hasDigits={!isCoarse} board={isCoarse ? barMenu : undefined} boardId={testId && `${testId}-menu`} isTight={size.value.width < ROOMY_TABLET} />;

  return (
    <view
      className={cx(r.root.base, className)}
      data-testid={testId}
      style={isTransparent(look.paper) ? undefined : { backgroundColor: shownColor(look.paper, look.isDark, PAPER) as Color }}
      onLayout={({ width, height }) => {
        checkHeight('HuapingEditor', { width, height });
        const { width: wide, height: high } = size.value;
        if (width === wide && height === high) return;
        size.set({ width, height });
        // Turned, or beside another app: what was in the middle stays there. A keyboard changes only the height.
        if (isCoarse && wide && width !== wide && camera.value && !act.current && !pan.current) camera.set(panned(camera.value, (width - wide) / 2, (height - high) / 2));
        const first = wide ? null : openedBox(openAt);
        const start = first && fitted(first, { width, height }, 1, insetOf({ width, height }));
        if (!wide) opened.current = openAt;
        if (start) camera.set(start);
        const zoom = start?.zoom ?? zoomIn(extent.current!.box, { width, height });
        arrive({ zoom, readOnly, tool, style: styleOfNext(), canUndo: state?.canUndo === true, canRedo: state?.canRedo === true });
        tellNav(nav, { zoom });
        // The keyboard took part of the board: what is being typed stays in sight.
        if (typed && text && height < high) {
          const on = container ?? text;
          keepInSight(...onScreen(at(), [on.x, on.y]), ...onScreen(at(), [on.x + on.width, on.y + on.height]));
        }
      }}
    >
      {picture}
      {/* Gone while words are typed: two fields never want the keyboard at once, and it takes it back when it returns. */}
      {isKeyed && !typed && <KeyField {...keyed} field={field} canUndo={canUndo} canRedo={canRedo} canCopy={hasPicked} autoFocus testId={testId && `${testId}-keys`} />}
      {grid !== null && size.value.width > 0 && <Grid size={grid} step={gridStep} camera={camera} rest={rest} board={size.value} />}
      <Sheet elements={shownElements.current!.list} hidden={keptHidden.current} faded={keptFaded.current} camera={camera} rest={rest} size={size.value} look={look} shapes={shapes} pictures={pictures} pictureCount={count} />
      <Overlay drawing={drawing} camera={camera} rest={rest} size={size.value} live={shown} step={step} selected={selected} ghost={ghost} marked={isFinding.value ? matches.value : source.agentBatch && !suggestion ? source.agentBatch.ids : none} focusId={reviewed ? waiting!.ids[reviewed.at] ?? null : null} cropping={cropping} isCoarse={isCoarse} hasHandles={isIdle && tool === 'select' && (!isAdding || hasOwnPoints(picked))} isPicking={isAdding} points={pointsIn(present)} trails={trails} isLit={isLit} isPointing={isPointingNow} isGrowing look={look} shapes={shapes} pictures={pictures} pictureCount={count} />
      <SurfaceMenu actions={menuActions} isKeyed={isKeyed} onOpenChange={hands.onMenu} disabled={(tool !== 'select' && tool !== 'hand') || typed !== null} testId={testId && `${testId}-menu`}>
        <view
          role="group"
          aria-label={label || huapingText('@huaping.canvas')}
          data-testid={testId && `${testId}-surface`}
          className={cx(r.surface.base, r.surface[cursor.value])}
          onPointer={hands.onPointer}
          pointerAxis="both"
          onPinch={hands.onPinch}
          onWheel={hands.onWheel}
          onDrop={canAddFiles ? hands.onDrop : undefined}
        />
      </SurfaceMenu>
      {openAt !== undefined && size.value.width > 0 && <OpenAt id={openAt} opened={opened} onOpen={id => { const box = openedBox(id); if (box) showBox(box); }} />}
      {isIdle && PLACED.has(tool) && <button aria-label={huapingText('@huaping.addHere', { tool })} className={r.place} onClick={placeOne} />}
      <Reach
        elements={elements}
        camera={camera}
        rest={rest}
        size={size.value}
        selected={selected}
        testId={testId}
        onSelect={readOnly ? undefined : hands.onItem}
        onLinkClick={readOnly ? onLinkClick : undefined}
        onBack={isBlank || typed || ghost ? undefined : fitAll}
        bottom={isTypingSmall ? 0 : bottomHeight.value}
      />
      {isBlank && !typed && !ghost && (
        <view className={r.hint.base}>
          <text className={r.hint.text}>{huapingText(readOnly ? '@huaping.empty' : '@huaping.emptyEditor')}</text>
        </view>
      )}
      {typed && text && (
        <TextBox
          key={typed.field}
          text={typed.id ? text : { ...text, y: text.y - (text.fontSize * text.lineHeight) / 2 }}
          container={container}
          camera={camera}
          rest={rest}
          look={look}
          meter={meter}
          value={words}
          isReplacing={!isCoarse}
          typed={{ isChanged: value => value !== typed.was, take: takeSoFar, end: endTyping }}
          hear={hear}
          onDone={() => void endTyping()}
          onTab={container && canGrow(container) ? isBack => {
            const next = endTyping() ? grow(container.id, isBack) : null;
            if (next) typeOn(next);
          } : undefined}
          onEscape={letGo}
          onFiles={(files, isAll) => pasteText('', files, isAll)}
          onGrow={keepInSight}
          testId={testId && `${testId}-text`}
        />
      )}
      {picksBox && selectionBar && (
        <BesideSelection box={picksBox} camera={camera} rest={rest} size={size.value} inset={inset} isCoarse={isCoarse} live={shown} step={step} elements={elements} selected={selected} taken={bottomHeight.value ? [{ x: 0, y: size.value.height - EDGE - bottomHeight.value, width: size.value.width, height: bottomHeight.value }] : []} bar={selectionBar} />
      )}

      <view className={r.top.base}>
        <view className={r.topRow.base} onLayout={({ height }) => { if (height !== rowHeight.value) rowHeight.set(height); }}>
          <view className={r.topRow.side}>
            {hasHistory && <HistoryBar hasTurns={hasTurns} canUndo={canUndo} canRedo={canRedo} saveStatus={hasSaving ? state?.saveStatus : undefined} isAutoSaved={state?.autoSaved === true} canSave={canSaveNow} canOnlyRead={isOnlyRead} waits={live.waits === true} isShort={isShort} onTurn={hands.onTurn} onSave={hands.onSave} testId={testId} />}
          </view>
          {isWide && toolBar && <view className={r.topRow.group} style={{ maxWidth: toolRoom }} onLayout={({ width }) => { if (width !== toolWidth.value) toolWidth.set(width); }}>{toolBar}</view>}
          <view className={isPhone ? r.topRow.group : r.topRow.end}>
            <view className={r.topRow.group}>
              {toolbarActions && <view className={r.bar.base}>{toolbarActions}</view>}
              {done || (!isWide && zoomBar)}
            </view>
          </view>
        </view>
        <view className={r.top.notices} onLayout={({ height }) => {
          if (height === topHeight.value) return;
          topHeight.set(height);
          if (size.value.width) tellNav(nav, { zoom: zoomIn(extent.current!.box, size.value, height) });
        }}>
          {isFinding.value && <FindBar field={finder} elements={elements} onShow={showMatch} onMatches={matches.set} onDismiss={() => { isFinding.set(false); takeKeys(); }} testId={testId && `${testId}-find`} />}
          <Notices
            live={answered}
            recoveryActions={recoveryActions}
            readOnly={readOnly}
            ghost={waiting}
            suggestionIndex={suggestionIndex}
            onStep={by => { aside.set(null); go(by); }}
            isBefore={waiting !== null && ghost === null}
            onBefore={isBefore => aside.set(isBefore && suggestion ? suggestion.id : null)}
            review={reviewed}
            onReview={goTo}
            agentBox={agentBox}
            camera={camera}
            rest={rest}
            size={size.value}
            inset={inset}
            left={remembered?.left ?? none}
            onShow={showBox}
            keys={isKeyed}
            isRemoteShown={remote !== null}
            onRemote={source.isServed ? isShown => {
              // A line or words that are begun belong to the person's own, and must not end with it out of sight.
              if (isShown && !endAll()) return;
              remoteOf.set(isShown ? (source.state?.conflictId ?? null) : null);
              if (isShown) source.say({ t: 'read-remote' });
            } : undefined}
            asked={asked.current}
            onCopyWords={toClipboardInstead}
            testId={testId}
          />
        </view>
      </view>
      {!isPhone && (panel || lettering) && (
        <view className={r.side.base} style={{ top: sideTop }}>
          {isWide || lettering ? (
            <view className={r.style.card}>
              <scroll className={r.style.scroll} style={{ maxHeight: sideHeight }}>{panel || lettering}</scroll>
            </view>
          ) : (
            <scroll className={r.style.scroll} style={{ maxHeight: sideHeight }}>
              <StyleRail {...panelProps} height={Math.max(240, size.value.height - 160)} />
            </scroll>
          )}
        </view>
      )}
      {isWide && zoomBar && (
        <view className={r.zoom.base} onLayout={({ width }) => { if (width !== zoomWidth.value) zoomWidth.set(width); }}>
          <view className={r.topRow.group}>
            {isKeyed && <view className={r.bar.base}><IconButton size="sm" variant="ghost" icon="help" label={huapingText('@huaping.shortcuts')} onClick={() => isHelping.set(true)} data-testid={testId && `${testId}-help`} /></view>}
            {zoomBar}
          </view>
        </view>
      )}
      {!isTypingSmall && (
        <view className={r.bottom.base} onLayout={({ height }) => { if (height !== bottomHeight.value) bottomHeight.set(height); }}>
          {hint && <view className={r.hintLine.base} style={isWide && zoomBar ? { maxWidth: Math.max(0, size.value.width - 2 * (EDGE + zoomWidth.value + 8)) } : undefined}><text className={r.hintLine.text}>{hint}</text></view>}
          {isPhone && selectionBar && <SelectionBar {...selectionBar} />}
          {layout === 'middle' && toolBar}
          {isPhone && hasToolbar && !readOnly && <PhoneToolBar {...toolProps} board={barMenu} boardId={testId && `${testId}-menu`} panel={panel} hasPanel={hasStylePanel} panelHeight={phonePanel} onPanel={hands.onPanel} onPanelSize={() => typedIn.current?.reveal()} isTight={size.value.width < 354} styleTestId={testId && `${testId}-style`} />}
        </view>
      )}
      {isShelfOpen.value && (
        <ShapesDialog
          all={shelf.value}
          look={look}
          shapes={shapes}
          pictures={pictures}
          onUse={placeShape}
          onKeep={hasPicked && picked.some(({ type }) => type !== 'image') ? keepShape : undefined}
          onRemove={id => source.say({ t: 'remove-shape', id })}
          onRestore={() => source.say({ t: 'restore-shape' })}
          onOpenFile={() => source.say({ t: 'open-shapes' })}
          onSaveFile={() => source.say({ t: 'save-shapes', name: huapingText('@huaping.myShapes') })}
          onOpenChange={() => { isShelfOpen.set(false); takeKeys(); }}
          testId={testId && `${testId}-my-shapes`}
        />
      )}
      {isExporting.value && (
        <ExportDialog
          elements={picks.value.length ? elementsWith(elements, selected) : elements}
          isPart={picks.value.length > 0}
          look={look}
          shapes={shapes}
          pictures={pictures}
          was={lastPicture.current}
          onSave={choice => exportAs(choice, false)}
          onCopy={choice => exportAs(choice, true)}
          onOpenChange={() => { isExporting.set(false); takeKeys(); }}
          testId={testId && `${testId}-export`}
        />
      )}
      {linked.value && !readOnly && (
        <LinkDialog
          was={linked.value.was}
          onSave={address => commit(styleOps(now(), linked.value!.ids, { link: address }, meter), linked.value!.step)}
          onDone={() => { linked.set(null); takeKeys(); }}
          hear={hear}
          testId={testId && `${testId}-link`}
        />
      )}
      {isAsking.value && (
        <CommandDialog
          menu={boardMenu({ ...boardActions, ...menuActions }, undefined, false, isKeyed ? chordText : undefined)}
          tools={readOnly ? [] : offered}
          others={commands()}
          isKeyed={isKeyed}
          onTool={pickTool}
          onDone={run => { isAsking.set(false); takeKeys(); run?.(); }}
          testId={testId && `${testId}-commands`}
        />
      )}
      {isHelping.value && <ShortcutsDialog offered={offered} onOpenChange={() => { isHelping.set(false); takeKeys(); }} testId={testId && `${testId}-shortcuts`} />}
      <LeaveDialog
        enabled={confirmLeave && !isOnlyRead && !source.isGone}
        isAtRisk={isUnsaved || hasOpen.value || source.lostWords !== null}
        isUnanswered={source.hasUnsent}
        isKept={state?.draft === 'kept' && !source.isLost && source.lostWords === null}
        endTyping={endAll}
        save={canSaveNow && state.saveStatus !== 'conflict' && !state.isNotWhole ? source.save : undefined}
        asked={asked.current}
        testId={testId && `${testId}-leave`}
      />
    </view>
  );
}
