import { createContext, cx, errorText, useContext, useEnv, useId, useLocal, type Child, type Local } from '@lingxia/view';
import type { BannerTone } from '../Banner/Banner';
import { ToastFace } from '../internal/ToastFace';
import { AlertHostContext, type AlertDialogHost, type ConfirmOptions } from '../Dialog/alertHost';
import { AlertDialog } from '../Dialog/Dialog';
import { toastRecipe as r } from './Toast.recipe';

export type ToastTone = BannerTone;


export interface ToastAction {
  /** A verb for undoing or following up: "Undo", "View". */
  label: string;
  onClick: () => void;
}

export interface ToastOptions {
  /** What happened, in a few words: "Note archived". */
  message: string;
  /** @default 'neutral' */
  tone?: ToastTone;
  /** One follow-up; the toast closes after it runs. */
  action?: ToastAction;
  /** Work still under way: a spinner in the tone's glyph's place, reported busy, and no closing by itself; show the result with the same `id` to replace it. @default false */
  loading?: boolean;
  /** Replaces the toast with this id where it stands in the queue, instead of adding another. */
  id?: string;
  /** How long it shows, in ms (1 to 60000), over the region's `durationMs`; a toast with an action, or busy, stays until closed or replaced. */
  durationMs?: number;
}

/** A failure's toast: the message is its `errorText` words. */
export type ErrorToastOptions = Omit<ToastOptions, 'message'> & {
  /** The page's own words when the failure's code has none: "Couldn't save the note". */
  fallback?: string;
};

export interface Toaster {
  /** Queues a toast, or replaces the one with the same `id`; returns its id. */
  show(options: ToastOptions): string;
  /** Queues a failure as its `errorText` words, `danger` unless `tone` says otherwise; no error (null or undefined) or a cancel (`E_ABORT`) shows nothing and returns `null`. */
  show(error: unknown, options?: ErrorToastOptions): string | null;
  /** Closes the toast with this id, shown or queued; without one, the toast showing. */
  dismiss(id?: string): void;
}

/** The corner toasts show in. */
export type ToastRegionPlacement = 'bottom-end' | 'bottom-start' | 'top-end' | 'top-start';

export interface ToastRegionProps {
  /** The corner toasts show in: move them off controls the page keeps at the bottom end. @default 'bottom-end' */
  placement?: ToastRegionPlacement;
  /** Room the page keeps on an edge for a bar of its own, in pt, added to the 16 pt gap and the system bars. */
  inset?: { top?: number; bottom?: number; start?: number; end?: number };
  /** The dismiss button's name on every toast: "Dismiss". Defaults to "Dismiss" in the page's language. */
  dismissLabel?: string;
  /** How long a toast without an action, and not busy, shows, in ms. @default 5000 */
  durationMs?: number;
  /** Draws toast cards in Liquid Glass. @default false */
  glass?: boolean;
  /** The page's content, one element or several, a page-bottom `<scroll>` among them; `useToast()` and `useAlertDialog()` anywhere inside it reach this region. */
  children: Child;
}

interface Entry {
  id: string;
  /** Bumped on every show, so a replaced toast mounts afresh. */
  seq: number;
  message: string;
  tone: ToastTone;
  action: string | null;
  loading: boolean;
  durationMs: number | null;
}

const outside: Toaster = {
  show(): never { throw Error('Liuli: useToast() needs a ToastRegion above it'); },
  dismiss() {},
};
const ToastContext = createContext<Toaster>(outside);

// One toaster per region, kept with its queue cell so the context value stays the same object
// across renders; actions are functions, which local state cannot hold.
const regions = new WeakMap<object, { toaster: Toaster; actions: Map<string, () => void> }>();

function regionFor(queue: Local<Entry[]>, seq: Local<number>, slot: Local<number>) {
  const known = regions.get(queue);
  if (known) return known;
  const actions = new Map<string, () => void>();
  const update = (list: readonly Entry[]) => {
    if (list[0]?.seq !== queue.value[0]?.seq) slot.set(1 - slot.value);
    queue.set(list);
  };
  const add = (options: ToastOptions) => {
    const next = seq.value + 1;
    seq.set(next);
    const id = options.id ?? `toast-${next}`;
    const entry: Entry = {
      id,
      seq: next,
      message: options.message,
      tone: options.tone ?? 'neutral',
      action: options.action?.label ?? null,
      loading: options.loading ?? false,
      durationMs: options.durationMs ?? null,
    };
    if (options.action) actions.set(id, options.action.onClick);
    else actions.delete(id);
    const list = queue.value;
    const at = list.findIndex(item => item.id === id);
    update(at < 0 ? [...list, entry] : list.map((item, index) => (index === at ? entry : item)));
    return id;
  };
  const toaster: Toaster = {
    show: ((subject: unknown, options?: ErrorToastOptions) => {
      if (isToastOptions(subject)) return add(subject);
      const { fallback, ...rest } = options ?? {};
      const message = errorText(subject as { readonly code?: string } | null | undefined, fallback);
      return message === null ? null : add({ tone: 'danger', ...rest, message });
    }) as Toaster['show'],
    dismiss(id) {
      const list = queue.value;
      const target = id ?? list[0]?.id;
      if (target === undefined || !list.some(item => item.id === target)) return;
      actions.delete(target);
      update(list.filter(item => item.id !== target));
    },
  };
  const made = { toaster, actions };
  regions.set(queue, made);
  return made;
}

// A failure is an `Error` or carries a string `code`; the options form carries only `message`.
function isToastOptions(value: unknown): value is ToastOptions {
  if (value === null || typeof value !== 'object' || value instanceof Error) return false;
  const { code, message } = value as { code?: unknown; message?: unknown };
  return typeof code !== 'string' && typeof message === 'string';
}

/** The question `confirm` shows; its action and answer are kept beside it, as functions. */
type Asked = Omit<ConfirmOptions, 'action'> & { seq: number; open: boolean };

interface Asking { seq: number; action?: () => Promise<unknown>; isConfirmed: boolean; resolve: (yes: boolean) => void }

const hosts = new WeakMap<object, { host: AlertDialogHost; settle: () => void; current: () => Asking | null }>();

function hostFor(asked: Local<Asked | null>) {
  const known = hosts.get(asked);
  if (known) return known;
  let asking: Asking | null = null;
  let seq = 0;
  const settle = () => {
    const done = asking;
    asking = null;
    if (asked.value) asked.set({ ...asked.value, open: false });
    done?.resolve(done.isConfirmed);
  };
  const host: AlertDialogHost = {
    confirm({ action, ...options }) {
      // One question at a time: a newer one answers the open one with no.
      asking?.resolve(false);
      seq += 1;
      return new Promise<boolean>(resolve => {
        asking = { seq, action, isConfirmed: false, resolve };
        asked.set({ ...options, seq, open: true });
      });
    },
  };
  const made = { host, settle, current: () => asking };
  hosts.set(asked, made);
  return made;
}

/** The nearest `ToastRegion`'s toaster. */
export function useToast(): Toaster {
  return useContext(ToastContext);
}

const swipePoints = ['-120%', 0, '120%'] as const;
// The page's own bars, as margins of the region, so the layer still adds the system bars to its padding.
const edges = (inset: NonNullable<ToastRegionProps['inset']>) => {
  const { top, bottom, start, end } = inset;
  return {
    ...(top !== undefined && { marginTop: top }),
    ...(bottom !== undefined && { marginBottom: bottom }),
    ...(start !== undefined && { marginInlineStart: start }),
    ...(end !== undefined && { marginInlineEnd: end }),
  };
};

function Shown({ entry, regionId, placement, inset, dismissLabel, durationMs, glass, toaster, actions }: { entry: Entry; regionId: string; placement: ToastRegionPlacement; inset?: ToastRegionProps['inset']; dismissLabel?: string; durationMs: number; glass: boolean; toaster: Toaster; actions: Map<string, () => void> }) {
  // Rests on the middle point; a swipe to either side closes it.
  const swipe = useLocal(1);
  const close = () => toaster.dismiss(entry.id);
  const run = actions.get(entry.id);
  // The host counts only while nothing holds the toast (a press, a resting pointer, focus inside)
  // and closes it through onOpenChange; a toast with an action, or busy, waits to be closed or replaced.
  const isTouch = useEnv().pointer !== 'fine';
  const closeAfterMs = entry.action !== null || entry.loading ? undefined : Math.min(60000, Math.max(1, Math.round(entry.durationMs ?? durationMs)));
  return (
    <popover
      id={`${regionId}-${entry.seq}`} mode="manual"
      open
      closeAfterMs={closeAfterMs}
      onOpenChange={open => { if (!open) close(); }}
      style={inset && edges(inset)}
      className={cx(r.region.base, r.region.placement[placement], r.region.width[isTouch ? 'touch' : 'pointer'])}
    >
      <view
        role="group"
        drag="x"
        dragSnapPoints={swipePoints}
        snapBind={swipe}
        aria-label={entry.message}
        onDragEnd={({ index }) => { if (index !== 1) close(); }}
        className={r.toast.width}
      >
        <ToastFace
          message={entry.message}
          tone={entry.tone}
          loading={entry.loading}
          action={entry.action !== null && run ? { label: entry.action, onClick: () => { run(); close(); } } : undefined}
          onDismiss={close}
          dismissLabel={dismissLabel}
          glass={glass}
          data-testid="toast"
        />
      </view>
    </popover>
  );
}

/**
 * Holds a page's toasts: one shows at a time, the rest wait in order. Put one at the root of a
 * page and reach it with `useToast()`. Each new message is announced, politely unless its tone is
 * danger.
 */
export function ToastRegion({ placement = 'bottom-end', inset, dismissLabel, durationMs = 5000, glass = false, children }: ToastRegionProps) {
  const regionId = useId();
  const queue = useLocal<Entry[]>([]);
  const seq = useLocal(0);
  const slot = useLocal(0);
  const { toaster, actions } = regionFor(queue, seq, slot);
  const asked = useLocal<Asked | null>(null);
  const { host, settle, current } = hostFor(asked);
  const question = asked.value;
  const head = queue.value[0];
  const urgent = head?.tone === 'danger';
  // Each live text speaks only when its own text changes. A new toast takes the other one of each
  // pair, cleared when the last toast took its twin, so the same words twice are still announced.
  const say = (which: number, danger: boolean) => (head && urgent === danger && slot.value === which ? head.message : '');
  return (
    <>
      <AlertHostContext.Provider value={host}>
        <ToastContext.Provider value={toaster}><view className={r.content.base}>{children}</view></ToastContext.Provider>
      </AlertHostContext.Provider>
      <text role="status" className={r.announcer.base}>{say(0, false)}</text>
      <text role="status" className={r.announcer.base}>{say(1, false)}</text>
      <text role="alert" className={r.announcer.base}>{say(0, true)}</text>
      <text role="alert" className={r.announcer.base}>{say(1, true)}</text>
      {question && (
        <AlertDialog
          key={`a${question.seq}`}
          open={question.open}
          onOpenChange={open => { if (!open && current()?.seq === question.seq) settle(); }}
          label={question.label}
          description={question.description}
          confirmLabel={question.confirmLabel}
          destructive={question.destructive}
          cancelLabel={question.cancelLabel}
          failedMessage={question.failedMessage}
          confirmAction={async () => {
            const asking = current();
            await asking?.action?.();
            if (asking) asking.isConfirmed = true;
          }}
          data-testid="alert"
        />
      )}
      {head && <Shown key={`t${head.seq}`} entry={head} regionId={regionId} placement={placement} inset={inset} dismissLabel={dismissLabel} durationMs={durationMs} glass={glass} toaster={toaster} actions={actions} />}
    </>
  );
}
