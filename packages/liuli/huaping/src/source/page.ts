import type { HuapingMissingReason, HuapingSaveStatus, HuapingSource, HuapingSourceState, HuapingUnsaved } from './types.ts';

/** The part of a Logic page (`definePage`'s `setup(page)`) a binding uses. */
export interface HuapingBindablePage<Data> {
  /** Writes the drawing state to the page. */
  update(recipe: (draft: Data) => void): void;
  /** Aborted as the page unloads. */
  readonly signal: AbortSignal;
  /** The binding checks the store when the page comes back, and saves or keeps what is drawn when it goes. */
  readonly visible: { watch(callback: (visible: boolean) => unknown): () => void };
  /** Also checks the store when the window regains focus. */
  readonly focused?: { watch(callback: (focused: boolean) => unknown): () => void };
}

/** A drawing as a page shows it, kept current by `drawings.bind`. Start the page with `emptyHuapingPageState()`. */
export interface HuapingPageState {
  /** The key the page asked for; empty before it has. */
  readonly key: string;
  /**
   * `loading`: it is being read, or the page has named none yet. `ready`: it is open.
   * `missing`: there is no drawing to show, for the reason in `missing`, until it is opened again. `failed`: loading it threw
   * (`error` says why). A stored drawing that goes while it is open leaves it `ready`, as what was drawn is still here.
   */
  readonly status: 'loading' | 'ready' | 'missing' | 'failed';
  /** The stored drawing is gone or not allowed, whether that was found on opening it or later. */
  readonly missing?: HuapingMissingReason;
  /** The source's `label`; empty without one. */
  readonly title: string;
  /** The one of `state.revision`: another number means that something changed. */
  readonly revision: number;
  /** How saving stands. */
  readonly saveStatus: HuapingSaveStatus;
  /** May the app close now? */
  readonly unsaved: HuapingUnsaved;
  /** Why loading or the last save failed, for logs. */
  readonly error?: string;
  /** What the app's `save` said to the person about that, when it did. */
  readonly saveNotice?: string;
  /** How much waits for the person's answer, suggestions among them. */
  readonly waitingCount: number;
  /** How many changes of agents wait for the person. */
  readonly suggestionCount: number;
  /** How many problems `state.problems` lists. */
  readonly problemCount: number;
  /** The stored drawing cannot be saved over, so nothing can be edited. */
  readonly readOnly: boolean;
  /** Whether the person has a step to undo. */
  readonly canUndo: boolean;
  /** Whether an undone step can come back. */
  readonly canRedo: boolean;
  /** What people have selected on pages open now. */
  readonly selectedIds: readonly string[];
}

/** What `drawings.bind` gives a page. */
export interface HuapingPageBinding {
  /** Shows the drawing `key`, from `onLoad` or later; showing another one stops following the first. Null when the drawing could not be shown. Read `status` for why. */
  show(key: string): Promise<HuapingSource | null>;
}

/** A page's state for a drawing not shown yet, as its data starts. */
export const emptyHuapingPageState = (key = ''): HuapingPageState => pageStateOf(key, 'loading');

export function pageStateOf(key: string, status: HuapingPageState['status'], known: Partial<HuapingSourceState> & { readonly error?: string } = {}): HuapingPageState {
  const { missing, saveNotice, waiting = [], error = known.saveError } = known;
  return {
    key,
    status,
    ...(missing ? { missing } : {}),
    title: known.label ?? '',
    revision: known.revision ?? 0,
    saveStatus: known.saveStatus ?? 'saved',
    unsaved: known.unsaved ?? 'none',
    ...(error !== undefined ? { error } : {}),
    ...(saveNotice !== undefined ? { saveNotice } : {}),
    waitingCount: waiting.length,
    suggestionCount: waiting.filter(({ kind }) => kind === 'suggestion').length,
    problemCount: known.problems?.length ?? 0,
    readOnly: known.readOnly ?? false,
    canUndo: known.canUndo ?? false,
    canRedo: known.canRedo ?? false,
    selectedIds: known.selectedIds ?? [],
  };
}
