import { documentTitle } from '../schema/index.ts';
import type { JinshuFormat } from '../schema/types.ts';
import type { JinshuMissingReason, JinshuSaveStatus, JinshuSourceState, JinshuUnsaved } from './types.ts';

/** A document as a page's chrome shows it, kept current by `documents.bind`. */
export interface JinshuPageState {
  /** The key the page asked for; empty before it has. */
  readonly key: string;
  /**
   * `loading`: it is being read, or the page has named none yet. `ready`: it is open, and stays so when the stored document goes, as
   * the draft is still here. `missing`: there is no document to show, for the reason in `missing`, until it is opened again. `failed`: reading it threw (`error`
   * says why), and it is tried again once the device is online.
   */
  readonly status: 'loading' | 'ready' | 'missing' | 'failed';
  /** The stored document is gone or not allowed, whether that was found on opening it or later. */
  readonly missing?: JinshuMissingReason;
  /** The document's own title, else the heading it begins with; empty without one. */
  readonly title: string;
  /** The one of `state.revision`: another number means that something changed. */
  readonly revision: number;
  /** The format of the stored text. */
  readonly format: JinshuFormat;
  /** Whether the draft is stored. */
  readonly saveStatus: JinshuSaveStatus;
  /** May the app close now? */
  readonly unsaved: JinshuUnsaved;
  /** Why loading or the last save failed, for logs. */
  readonly error?: string;
  /** What the app's `save` said to the person about that, when it did. */
  readonly saveNotice?: string;
  /** How much waits for the person's answer, suggestions among them. */
  readonly waitingCount: number;
  /** How many changes of agents wait for the person. */
  readonly suggestionCount: number;
  /** How many problems `state.problems` lists, warnings included. */
  readonly problemCount: number;
  /** The stored document cannot be saved over, so nothing can be edited. */
  readonly readOnly: boolean;
  /** Whether the person has a step to undo. With an editor on the page `nav.state` knows it too, words still in a field included. */
  readonly canUndo: boolean;
  /** Whether an undone step can come back. */
  readonly canRedo: boolean;
}

/** A page's state for a document not shown yet, as its data starts. */
export function emptyJinshuPageState(key = ''): JinshuPageState {
  return pageStateOf(key, 'loading');
}

export function pageStateOf(
  key: string,
  status: JinshuPageState['status'],
  known: Partial<JinshuSourceState> & { readonly error?: string } = {},
): JinshuPageState {
  const { doc, missing, saveNotice, error = known.saveError } = known;
  return {
    key,
    status,
    ...(missing ? { missing } : {}),
    title: doc ? documentTitle(doc) : '',
    revision: known.revision ?? 0,
    format: known.format ?? 'json',
    saveStatus: known.saveStatus ?? 'saved',
    unsaved: known.unsaved ?? 'none',
    ...(error !== undefined ? { error } : {}),
    ...(saveNotice !== undefined ? { saveNotice } : {}),
    waitingCount: known.waiting?.length ?? 0,
    suggestionCount: known.waiting?.filter(({ kind }) => kind === 'suggestion').length ?? 0,
    problemCount: known.problems?.length ?? 0,
    readOnly: known.readOnly ?? false,
    canUndo: known.canUndo ?? false,
    canRedo: known.canRedo ?? false,
  };
}
