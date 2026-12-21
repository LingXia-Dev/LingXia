import { lx } from '@lingxia/logic';
import { reconcilePins, toggleBookmark, findBookmark, watchBookmarks, type PinShell } from './bookmarks';

/** The active main tab, as `tabs.watchActive` reports it. */
export interface ActiveTabState {
  tabId: string | null;
  atStart: boolean;
  url?: string | null;
  title?: string | null;
}

export interface AddressAction {
  id: string;
  icon: string;
  selectedIcon?: string;
  label: string;
  selected?: boolean;
  key?: string;
}

export interface ActionPress {
  tabId: string;
  id: string;
  url: string;
  title: string;
}

interface PinsView {
  items: ({ kind: 'lxapp' } | { kind: 'site'; id: string })[];
}

type Watch<T> = (onValue: (value: T) => unknown, options: { signal: AbortSignal }) => unknown;

/** The routes the address bar's bookmark action goes through. */
export interface AddressActionNative {
  tabs: { watchActive: Watch<ActiveTabState> };
  addressBar: {
    setActions(input: { tabId: string; url: string; actions: AddressAction[] }): Promise<unknown>;
    watchActionPresses: Watch<ActionPress>;
  };
  shell: PinShell & { watchPins: Watch<PinsView> };
}

export const BOOKMARK_ACTION = 'bookmark';
const ICON = 'public/icons/bookmark.svg';
const SELECTED_ICON = 'public/icons/bookmark-filled.svg';

function reasonOf(error: unknown): string | undefined {
  return (error as { reason?: string } | null)?.reason;
}

/**
 * Keeps the address bar's bookmark button in step with the active tab while `signal` lives:
 * a press bookmarks the page or removes its bookmark, and the button is sent again.
 */
export function runBookmarkAction(native: AddressActionNative, signal: AbortSignal): void {
  let active: { tabId: string; url: string; title: string } | null = null;
  // Each send supersedes the ones before it; a slower earlier answer must not land last.
  let sends = 0;

  async function send() {
    const tab = active;
    if (!tab) return;
    const send = ++sends;
    const bookmarked = Boolean(await findBookmark(tab.url));
    if (send !== sends || signal.aborted) return;
    const action: AddressAction = {
      id: BOOKMARK_ACTION,
      icon: ICON,
      selectedIcon: SELECTED_ICON,
      label: lx.app.t(bookmarked ? 'bookmarks.action.remove' : 'bookmarks.action.add'),
      selected: bookmarked,
      key: 'd',
    };
    await native.addressBar.setActions({ tabId: tab.tabId, url: tab.url, actions: [action] }).catch((error) => {
      // The tab moved on; its next state sends again.
      if (reasonOf(error) !== 'staleTarget') console.warn('address bar actions', error);
    });
  }

  native.tabs.watchActive((state) => {
    active = state.tabId && !state.atStart && state.url
      ? { tabId: state.tabId, url: state.url, title: state.title ?? '' }
      : null;
    void send();
  }, { signal });

  native.addressBar.watchActionPresses((press) => {
    if (press.id !== BOOKMARK_ACTION) return;
    void toggleBookmark(press.url, press.title, native.shell)
      .catch((error) => console.warn('bookmark toggle', error))
      .then(send);
  }, { signal });

  // A bookmark added or removed anywhere else redraws the button.
  watchBookmarks(() => void send(), signal);

  native.shell.watchPins((view) => {
    const ids = new Set(view.items.flatMap((pin) => (pin.kind === 'site' ? [pin.id] : [])));
    void reconcilePins(ids).catch((error) => console.warn('bookmark pins', error));
  }, { signal });
}

type Owner = { native: AddressActionNative; signal: AbortSignal };

const owners: Owner[] = [];
let running: { owner: Owner; stop: AbortController } | null = null;

function startNext() {
  running = null;
  const owner = owners[0];
  if (!owner) return;
  const stop = new AbortController();
  running = { owner, stop };
  runBookmarkAction(owner.native, stop.signal);
}

/**
 * Offers an entry-page instance as the one whose routes carry the bookmark action. One runs at a
 * time; when its page goes, the next live one takes over.
 */
export function keepBookmarkAction(native: AddressActionNative, signal: AbortSignal): void {
  if (signal.aborted) return;
  const owner = { native, signal };
  owners.push(owner);
  signal.addEventListener('abort', () => {
    owners.splice(owners.indexOf(owner), 1);
    if (running?.owner === owner) {
      running.stop.abort();
      startNext();
    }
  }, { once: true });
  if (!running) startNext();
}
