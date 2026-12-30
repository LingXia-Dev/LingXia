import { reveal, useId, useLocal, type VisibleChangeEvent } from '@lingxia/view';
import { extractOutline } from './schema/helpers';
import type { JinshuDocument, OutlineItem } from './schema/types';
import { revealOwnerId } from './internal/topOwners';

/** A block's element id in the instance `scope`; ids are only unique per page, so each instance scopes its own. */
export function blockElementId(scope: string, blockId: string): string {
  return `jinshu-${scope}-b-${blockId}`;
}

/**
 * The id of the nearest element that carries one for `id`: blocks, list items, table rows and columns
 * have their own; an inline atom resolves to the block, item or row that holds it.
 */
export function revealTargetId(doc: JinshuDocument, id: string): string | undefined {
  return revealOwnerId(doc, id);
}

/**
 * Follows an in-page `#id` link: resolves `id` with `revealTargetId`, then scrolls through `nav` or reveals
 * the element in `scope`. Returns the resolved id, or undefined when nothing in `doc` holds `id`.
 */
export function scrollToInPage(
  doc: JinshuDocument,
  id: string,
  scope: string,
  nav?: Pick<JinshuNavHandle, 'scrollTo'>,
): string | undefined {
  const resolved = revealTargetId(doc, id);
  if (!resolved) return undefined;
  if (nav) nav.scrollTo(resolved);
  else reveal(blockElementId(scope, resolved));
  return resolved;
}

/** Where the reader or the editor is. */
export interface JinshuNavState {
  /** The block last scrolled to; null until then. */
  readonly targetBlockId: string | null;
  /** The heading being read: the last one passed, or scrolled to. */
  readonly activeHeadingId: string | null;
  /** Whether there is a step for `undo`, and one for `redo`; letters typed and not yet in the document count. */
  readonly canUndo: boolean;
  readonly canRedo: boolean;
}

/** What `useJinshuNav` gives a page to share between a reader or an editor and what steers it. */
export interface JinshuNavHandle {
  /** Live: a component that reads it is drawn again as it changes. */
  readonly state: JinshuNavState;
  /**
   * What core's `Outline` takes: `<Outline {...nav.outline()} />`. The headings are those of what this
   * handle's reader or editor shows over `docKey`, and none until it loads. A `doc` the page holds goes in here as well.
   */
  outline(doc?: JinshuDocument): JinshuOutline;
  /** Scrolls to a block, a list item or a table row, and opens the fold that holds it. An id that is not there does nothing. */
  scrollTo(blockId: string): void;
  /** Opens find, as `Mod+F` does: for a button of the app's. Does nothing where find is left out. */
  openFind(): void;
  /** As the editor's own Undo and Redo, for buttons of the app's: letters typed in the open field first, in the Markdown text its own steps. Editor only. */
  undo(): void;
  redo(): void;
  /** For the `<scroll>` holding the reader: tracks the heading being read and feeds `onObserve`; tells an editor which changes are on screen. */
  onVisibleChange(event: VisibleChangeEvent): void;
}

/** The props of core's `Outline`, from `nav.outline()`. */
export interface JinshuOutline {
  readonly items: readonly OutlineItem[];
  readonly value: string | null;
  readonly onChange: (blockId: string) => void;
}

type NavReader = (event: VisibleChangeEvent) => void;
/** A nav as the reader or editor it drives knows it. */
interface NavInside {
  /** Scopes the element ids of the blocks, so several documents can share a page. */
  readonly scope: string;
  /** Counts the scrolls, so that one to the same block again is told apart. */
  readonly seq: number;
  setActiveHeading(headingId: string | null): void;
  /** The document shown over a channel, from the handler that got it. */
  showDoc(doc: JinshuDocument): void;
  /** By kind, so that a reader and an editor on one nav stay apart; set while each renders. */
  readonly readers: Map<string, NavReader>;
  /** A scrollable reader's list, moved from the handler that called `scrollTo`. */
  jump?: (blockId: string) => void;
  openFind?: () => void;
  step?: (action: 'undo' | 'redo') => void;
  /** From the handler that changed it. */
  setSteps(canUndo: boolean, canRedo: boolean): void;
}

const handles = new WeakMap<object, JinshuNavHandle>();
// By the nav's stable `scrollTo`.
const insides = new WeakMap<object, NavInside>();

export function insideNav(nav: JinshuNavHandle): NavInside {
  const inside = insides.get(nav.scrollTo);
  if (!inside) throw new TypeError('Jinshu: `nav` is the handle `useJinshuNav()` returns.');
  return inside;
}

const isSameOutline = (a: readonly OutlineItem[], b: readonly OutlineItem[]): boolean =>
  a === b || (a.length === b.length && a.every(({ id, level, label }, i) => id === b[i].id && level === b[i].level && label === b[i].label));

/**
 * A handle for the reader or editor given it as `nav`: scrolls to a block, says which heading is being
 * read, and feeds an `Outline`. Call it once per document, in the component that draws both; it is one
 * object per call site, so a document it drives is not drawn again while headings pass by.
 */
export function useJinshuNav(): JinshuNavHandle {
  const scope = useId();
  // A cell each: headings passing by redraw an outline, not the reader.
  const local = useLocal<{ readonly targetBlockId: string | null; readonly seq: number }>({ targetBlockId: null, seq: 0 });
  const heading = useLocal<string | null>(null);
  const outlines = useLocal(0);
  const steps = useLocal({ canUndo: false, canRedo: false });
  let handle = handles.get(local);
  if (!handle) {
    let shown: JinshuDocument | undefined;
    // The headings an outline last drew, while one draws those of `shown`.
    let drawn: readonly OutlineItem[] | undefined;
    const inside: NavInside = {
      scope,
      get seq() {
        return local.value.seq;
      },
      setActiveHeading(headingId) {
        if (heading.value !== headingId) heading.set(headingId);
      },
      showDoc(doc) {
        shown = doc;
        if (!drawn || isSameOutline(drawn, extractOutline(doc))) return;
        drawn = extractOutline(doc);
        outlines.set(outlines.value + 1);
      },
      readers: new Map(),
      setSteps(canUndo, canRedo) {
        if (steps.value.canUndo !== canUndo || steps.value.canRedo !== canRedo) steps.set({ canUndo, canRedo });
      },
    };
    const own: JinshuNavHandle = {
      state: Object.freeze({
        get targetBlockId() {
          return local.value.targetBlockId;
        },
        get activeHeadingId() {
          return heading.value;
        },
        get canUndo() {
          return steps.value.canUndo;
        },
        get canRedo() {
          return steps.value.canRedo;
        },
      }),
      outline(doc) {
        let items: readonly OutlineItem[];
        if (doc) items = extractOutline(doc);
        else {
          void outlines.value;
          items = drawn = shown ? extractOutline(shown) : [];
        }
        return { items, value: heading.value, onChange: own.scrollTo };
      },
      scrollTo(blockId) {
        local.set({ targetBlockId: blockId, seq: local.value.seq + 1 });
        heading.set(blockId);
        inside.jump?.(blockId);
        try {
          reveal(blockElementId(scope, blockId));
        } catch {
          // Element may be collapsed inside details; JinshuView auto-expands on targetBlockId change.
        }
      },
      openFind() {
        inside.openFind?.();
      },
      undo() {
        inside.step?.('undo');
      },
      redo() {
        inside.step?.('redo');
      },
      onVisibleChange(event) {
        for (const [kind, reader] of inside.readers) {
          try {
            reader(event);
          } catch {
            // It unmounted; its state cells are gone.
            inside.readers.delete(kind);
          }
        }
      },
    };
    handle = Object.freeze(own);
    handles.set(local, handle);
    insides.set(own.scrollTo, inside);
  }
  return handle;
}
