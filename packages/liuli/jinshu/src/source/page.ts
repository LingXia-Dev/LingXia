import { documentTitle } from '../schema/index.ts';
import type { JinshuFormat } from '../schema/types.ts';
import type { JinshuSaveStatus, JinshuSourceState } from './types.ts';

/** A document as a page's chrome shows it, kept current by `documents.bind`. */
export interface JinshuPageState {
  readonly key: string;
  /** `missing`: no document has this key; `failed`: loading it threw (`error` says why). */
  readonly status: 'loading' | 'ready' | 'missing' | 'failed';
  readonly title: string;
  readonly revision: number;
  readonly format: JinshuFormat;
  readonly saveStatus: JinshuSaveStatus;
  readonly error?: string;
  /** What waits for the person: suggestions, an agent's save request and save conflicts. */
  readonly waiting: number;
  readonly suggestions: number;
  readonly conflicts: number;
  readonly problems: number;
  readonly canUndo: boolean;
  readonly canRedo: boolean;
}

/** What waits for the person in a source's state: suggestions, an agent's save request, conflicts. */
export function waitingCount(state: JinshuSourceState): number {
  return state.suggestions.length + state.conflicts.length + (state.pendingAgentSave ? 1 : 0);
}

/** A page's state for a document not shown yet, as its data starts. */
export function emptyJinshuPageState(key = ''): JinshuPageState {
  return pageStateOf(key, 'loading');
}

export function pageStateOf(
  key: string,
  status: JinshuPageState['status'],
  state?: JinshuSourceState,
  error?: string,
): JinshuPageState {
  return {
    key,
    status,
    title: state ? documentTitle(state.doc) : '',
    revision: state?.revision ?? 0,
    format: state?.format ?? 'json',
    saveStatus: state?.saveStatus ?? 'saved',
    ...(state?.saveError ? { error: state.saveError } : error ? { error } : {}),
    waiting: state ? waitingCount(state) : 0,
    suggestions: state?.suggestions.length ?? 0,
    conflicts: state?.conflicts.length ?? 0,
    problems: state?.problems.length ?? 0,
    canUndo: state?.canUndo ?? false,
    canRedo: state?.canRedo ?? false,
  };
}
