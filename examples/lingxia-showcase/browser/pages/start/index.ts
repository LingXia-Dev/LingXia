import { definePage, lx, type PageChannel } from '@lingxia/logic';
import type { BookmarksView, EnginesView, HistoryEntry } from '@lingxia/native';
import { hostOf, originOf } from '../../shared/format';
import { siteIconCache } from '../../logic/siteIcons';

/** A site the page shows as a tile or a row; `icon` is the site's cached one. */
interface Site {
  id: string;
  url: string;
  title: string;
  host: string;
  icon?: string;
}

interface Engine {
  id: string;
  name: string;
  host: string;
  icon?: string;
}

interface StartData {
  /** The tab this page stands over; null while the active tab is elsewhere. */
  tabId: string | null;
  ephemeral: boolean;
  engines: Engine[];
  defaultId: string | null;
  pins: Site[];
  /** How many pins the sidebar holds, for the add tile's limit. */
  pinMax: number;
  recent: Site[];
  /** Every visit id of a recent site, so removing it from history removes them all. */
  recentIds: Record<string, string[]>;
  photo: string | null;
  veil: number;
  loading: boolean;
}

/** The View's focus line: Logic says when the field may take focus. */
export type FocusMessage = { kind: 'focus' };
/** Why a step failed, in the user's words; null when it went through. */
type Problem = { problem: string } | null;

const RECENT = 8;
// Enough visits to find the latest distinct sites without reading the whole history.
const RECENT_VISITS = 200;

const initialData: StartData = {
  tabId: null,
  ephemeral: false,
  engines: [],
  defaultId: null,
  pins: [],
  pinMax: 0,
  recent: [],
  recentIds: {},
  photo: null,
  veil: 0.3,
  loading: true,
};

function codeOf(error: unknown): string | undefined {
  return (error as { code?: string } | null)?.code;
}

function reasonOf(error: unknown): string | undefined {
  return (error as { reason?: string } | null)?.reason;
}

/** The latest distinct sites, newest first, with every visit id of each. */
export function recentSites(entries: readonly HistoryEntry[], count = RECENT): { sites: Site[]; ids: Record<string, string[]> } {
  const sites: Site[] = [];
  const ids: Record<string, string[]> = {};
  for (const entry of entries) {
    if (!originOf(entry.url)) continue;
    const host = hostOf(entry.url);
    if (ids[host]) {
      ids[host].push(entry.id);
      continue;
    }
    if (sites.length === count) continue;
    ids[host] = [entry.id];
    sites.push({ id: host, url: entry.url, title: entry.title || host, host });
  }
  return { sites, ids };
}

export default definePage({
  data: initialData,
  setup(page) {
    const icons = siteIconCache(page.native.shell, (found) => {
      page.update((d) => {
        for (const site of [...d.pins, ...d.recent]) {
          const icon = found.get(originOf(site.url) ?? '');
          if (icon) site.icon = icon;
        }
        for (const engine of d.engines) {
          const icon = found.get(`https://${engine.host}`);
          if (icon) engine.icon = icon;
        }
      });
    });

    let focus: PageChannel<FocusMessage, never> | null = null;
    // A grant that came before the View's line opened waits for it.
    let focusOwed = false;
    let lastToken: string | undefined;

    function giveFocus() {
      if (focus) focus.send({ kind: 'focus' });
      else focusOwed = true;
    }

    async function claim(tabId: string, focusToken: string) {
      if (focusToken === lastToken) return;
      lastToken = focusToken;
      const { granted } = await page.native.startPage.claimFocus({ tabId, focusToken });
      // Refused: the address bar or another tab has the user now; leave focus where it is.
      if (granted) giveFocus();
    }

    function showPins(view: BookmarksView) {
      const byId = new Map(view.entries.map((entry) => [entry.id, entry]));
      const pins: Site[] = [];
      for (const id of view.pinnedIds) {
        const entry = byId.get(id);
        if (!entry) continue;
        const host = hostOf(entry.url);
        pins.push({ id, url: entry.url, title: entry.title || host, host, icon: icons.iconOf(entry.url) });
      }
      void icons.want(pins.map((pin) => pin.url));
      page.update((d) => { d.pins = pins; });
    }

    function showEngines(view: EnginesView) {
      const engines = view.items.map((item) => {
        const origin = originOf(item.template) ?? '';
        return { id: item.id, name: item.name, host: hostOf(origin), icon: icons.iconOf(origin) };
      });
      void icons.want(view.items.flatMap((item) => originOf(item.template) ?? []));
      page.update((d) => {
        d.engines = engines;
        d.defaultId = view.defaultId;
      });
    }

    // Visits arrive in bursts while a site loads; the list is read again once they settle.
    let recentChanges = 0;
    async function refreshRecent() {
      const { entries } = await page.native.history.list({ maxCount: RECENT_VISITS });
      const { sites, ids } = recentSites(entries);
      for (const site of sites) site.icon = icons.iconOf(site.url);
      void icons.want(sites.map((site) => site.url));
      page.update((d) => {
        d.recent = sites;
        d.recentIds = ids;
      });
    }
    function recentChanged() {
      const change = ++recentChanges;
      page.after(150, () => {
        if (change !== recentChanges) return;
        void refreshRecent().catch((error) => console.warn('history.list failed', error));
      });
    }

    /** A tile or row opened here or, with a modifier, in a new tab. */
    async function openSite(url: string, newTab: boolean) {
      const tabId = page.data.tabId;
      if (newTab || !tabId) {
        await page.native.startPage.openInNewTab({ url });
        return;
      }
      await page.native.startPage.open({ tabId, url }).catch((error) => {
        // The tab moved on before the press reached it; the press has nothing left to do.
        if (reasonOf(error) !== 'staleTarget') throw error;
      });
    }

    return {
      async onLoad() {
        page.native.startPage.watch((state) => {
          page.update((d) => {
            d.tabId = state.tabId;
            d.ephemeral = state.dataMode === 'ephemeral';
          });
          if (state.tabId && state.focusToken) void claim(state.tabId, state.focusToken);
        }, { signal: page.signal });
        page.native.startPage.watchBackground((background) => {
          page.update((d) => {
            d.photo = background.url ?? null;
            d.veil = background.veil;
          });
        }, { signal: page.signal });
        page.native.searchEngines.watch(showEngines, { signal: page.signal });
        page.native.bookmarks.watch(showPins, { signal: page.signal });
        page.native.history.watch(recentChanged, { signal: page.signal });
        const pins = await page.native.shell.pins().catch(() => null);
        page.update((d) => {
          if (pins) d.pinMax = pins.max;
          d.loading = false;
        });
      },
      actions: {
        /** The View's focus line: one message each time the field may take focus. */
        focusLine(_params: undefined, channel: PageChannel<FocusMessage, never>) {
          focus = channel;
          if (focusOwed) {
            focusOwed = false;
            channel.send({ kind: 'focus' });
          }
          void channel.closed.then(() => {
            if (focus === channel) focus = null;
          });
        },
        /** The field's text: an address opens, other words search; refused text answers why. */
        async submit({ input }: { input: string }): Promise<Problem> {
          const tabId = page.data.tabId;
          const text = input.trim();
          if (!text || !tabId) return null;
          try {
            await page.native.startPage.navigate({ tabId, input: text });
            return null;
          } catch (error) {
            if (reasonOf(error) === 'staleTarget') return null;
            if (codeOf(error) === 'E_INVALID_ARG') {
              return { problem: lx.app.t(page.data.engines.length ? 'start.problem.notAddress' : 'start.problem.addressOnly') };
            }
            throw error;
          }
        },
        async open({ url, newTab }: { url: string; newTab: boolean }) {
          await openSite(url, newTab);
        },
        async unpin({ id }: { id: string }) {
          await page.native.bookmarks.setPinned({ id, pinned: false });
        },
        async renamePin({ id, title }: { id: string; title: string }) {
          await page.native.bookmarks.rename({ id, title: title.trim() });
        },
        async removeBookmark({ id }: { id: string }) {
          await page.native.bookmarks.remove({ id });
        },
        /** Adds a pinned bookmark; a full sidebar is said with its limit, from the route's `data.max`. */
        async addPin({ title, url }: { title: string; url: string }): Promise<Problem> {
          const address = url.trim();
          if (!/^https?:\/\/[^\s/?#]+/i.test(address)) return { problem: lx.app.t('start.problem.url') };
          try {
            const added = await page.native.bookmarks.add({ url: address, title: title.trim() || undefined });
            await page.native.bookmarks.setPinned({ id: added.entry.id, pinned: true });
            return null;
          } catch (error) {
            const max = (error as { data?: { max?: unknown } } | null)?.data?.max;
            if (typeof max === 'number') return { problem: lx.app.t('start.problem.pinsFull', { max }) };
            console.warn('start page pin failed', error);
            return { problem: lx.app.t('start.problem.failed') };
          }
        },
        async forgetSite({ host }: { host: string }) {
          const ids = page.data.recentIds[host] ?? [];
          for (const id of ids) await page.native.history.remove({ id });
        },
        async setEngine({ id }: { id: string }) {
          const { defaultId } = await page.native.searchEngines.setDefault({ id });
          page.update((d) => { d.defaultId = defaultId; });
        },
        async manageEngines() {
          await lx.nav.go({ page: 'settings', params: { section: 'search' } });
        },
        async choosePhoto(): Promise<Problem> {
          try {
            const chosen = await page.native.startPage.chooseBackground({});
            if ('url' in chosen) {
              page.update((d) => {
                d.photo = chosen.url ?? null;
                d.veil = chosen.veil;
              });
            }
            return null;
          } catch (error) {
            const reason = reasonOf(error);
            if (reason === 'pickerOpen') return null;
            if (reason === 'imageTooLarge') return { problem: lx.app.t('start.problem.photoTooLarge') };
            if (reason === 'imageDecodeFailed') return { problem: lx.app.t('start.problem.photoUnreadable') };
            throw error;
          }
        },
        async removePhoto() {
          const { veil } = await page.native.startPage.clearBackground();
          page.update((d) => {
            d.photo = null;
            d.veil = veil;
          });
        },
        async setVeil({ veil }: { veil: number }) {
          const saved = await page.native.startPage.setVeil({ veil });
          page.update((d) => { d.veil = saved.veil; });
        },
      },
    };
  },
});
