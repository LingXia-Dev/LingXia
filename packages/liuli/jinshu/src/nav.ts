import { reveal, useId, useLocal, type VisibleChangeEvent } from '@lingxia/view';
import type { JinshuDocument } from './schema/types';

/** A block's element id in the instance `scope`; ids are only unique per page, so each instance scopes its own. */
export function blockElementId(scope: string, blockId: string): string {
  return `jinshu-${scope}-b-${blockId}`;
}

/**
 * The id of the nearest element that carries one for `id`: blocks, list items, table rows and columns
 * have their own; an inline atom resolves to the block, item or row that holds it.
 */
export function revealTargetId(doc: JinshuDocument, id: string): string | undefined {
  const visit = (node: unknown, owner: string | undefined): string | undefined => {
    if (Array.isArray(node)) {
      for (const child of node) {
        const hit = visit(child, owner);
        if (hit) return hit;
      }
      return undefined;
    }
    if (!node || typeof node !== 'object') return undefined;
    const rec = node as Record<string, unknown>;
    const isAtom = typeof rec.inline === 'string';
    if (rec.id === id) return isAtom ? owner : id;
    const next = !isAtom && typeof rec.id === 'string' ? rec.id : owner;
    for (const key in rec) {
      if (key === 'attributes') continue;
      const value = rec[key];
      if (value && typeof value === 'object') {
        const hit = visit(value, next);
        if (hit) return hit;
      }
    }
    return undefined;
  };
  return visit(doc.blocks, undefined);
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

export interface JinshuNavState {
  readonly targetBlockId: string | null;
  readonly seq: number;
  readonly activeHeadingId: string | null;
}

export interface JinshuNavHandle {
  /** Scopes the element ids of the `JinshuView` it drives, so several documents can share a page. */
  readonly scope: string;
  readonly state: JinshuNavState;
  scrollTo(blockId: string): void;
  setActiveHeading(headingId: string | null): void;
  /** For the `<scroll>` holding the reader: tracks the heading being read and feeds `onObserve`; tells an editor which changes are on screen. */
  onVisibleChange(event: VisibleChangeEvent): void;
}

const handles = new WeakMap<object, JinshuNavHandle>();
type NavReader = (event: VisibleChangeEvent) => void;
// What a nav drives, by kind (a reader, an editor), keyed by the nav's stable `scrollTo`; set while each renders.
const readers = new WeakMap<object, Map<string, NavReader>>();
// A scrollable reader's list, moved from the handler that called `scrollTo`.
const jumpers = new WeakMap<object, (blockId: string) => void>();

/** Routes the nav's scroll visibility to what it drives; `kind` keeps a reader and an editor on one nav apart. */
export function setNavReader(nav: JinshuNavHandle, kind: string, reader: NavReader): void {
  let byKind = readers.get(nav.scrollTo);
  if (!byKind) readers.set(nav.scrollTo, (byKind = new Map()));
  byKind.set(kind, reader);
}

/** Lets `nav.scrollTo` move a scrollable reader's list to a block, from the same handler. */
export function setNavJump(nav: JinshuNavHandle, jump: (blockId: string) => void): void {
  jumpers.set(nav.scrollTo, jump);
}

/**
 * Pure-data navigation handle backed by `useLocal` (no `useRef` needed).
 * Connects an `<Outline>` and a `<JinshuView>`. It is one object per call site, its `state` live,
 * so a view it drives is not drawn again while its state holds.
 */
export function useJinshuNav(): JinshuNavHandle {
  const scope = useId();
  const local = useLocal<JinshuNavState>({
    targetBlockId: null,
    seq: 0,
    activeHeadingId: null,
  });
  let handle = handles.get(local);
  if (!handle) {
    const own: JinshuNavHandle = {
      scope,
      get state() {
        return local.value;
      },
      scrollTo(blockId: string) {
        local.set({ targetBlockId: blockId, seq: local.value.seq + 1, activeHeadingId: blockId });
        jumpers.get(own.scrollTo)?.(blockId);
        try {
          reveal(blockElementId(scope, blockId));
        } catch {
          // Element may be collapsed inside details; JinshuView auto-expands on targetBlockId change.
        }
      },
      setActiveHeading(headingId: string | null) {
        if (local.value.activeHeadingId === headingId) return;
        local.set({ targetBlockId: local.value.targetBlockId, seq: local.value.seq, activeHeadingId: headingId });
      },
      onVisibleChange(event: VisibleChangeEvent) {
        const byKind = readers.get(own.scrollTo);
        if (!byKind) return;
        for (const [kind, reader] of byKind) {
          try {
            reader(event);
          } catch {
            // It unmounted; its state cells are gone.
            byKind.delete(kind);
          }
        }
      },
    };
    handle = Object.freeze(own);
    handles.set(local, handle);
  }
  return handle;
}
