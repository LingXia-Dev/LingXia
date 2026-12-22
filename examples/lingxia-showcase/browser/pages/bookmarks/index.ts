import { definePage, lx } from '@lingxia/logic';
import { siteIconCache } from '../../logic/siteIcons';
import {
  addBookmark,
  createGroup,
  deleteGroup,
  exportAndSaveBookmarksHtml,
  moveBookmark,
  pickAndImportBookmarksHtml,
  readBookmarks,
  reconcilePins,
  removeBookmark,
  renameBookmark,
  renameGroup,
  reorderBookmarks,
  reorderGroups,
  setBookmarkPinned,
  watchBookmarks,
  type BookmarkEntry,
  type BookmarkGroup,
  type BookmarksSnapshot,
} from '../../logic/bookmarks';

interface ShellPinItem {
  kind: 'lxapp' | 'site';
  key?: string;
  id?: string;
  url?: string;
  title?: string;
}

interface ShellPinsView {
  items: ShellPinItem[];
  max: number;
}

interface BookmarksData {
  groups: BookmarkGroup[];
  entries: BookmarkEntry[];
  pinnedIds: string[];
  selectedGroupId: string;
  /** Cached site icons by origin; a site without one shows its monogram. */
  icons: Record<string, string>;
  loading: boolean;
}

/** A toast's text, translated here: the View's `t` works only while rendering. */
type Notice = { message: string };
/** Why a dialog's save failed, in the user's words; the dialog stays open with its input. */
type Problem = { problem: string } | null;

/** The pin limit travels as `data.max`; anything else is said plainly, never as the route's text. */
function problemOf(error: unknown): Problem {
  console.warn('bookmark save failed', error);
  const max = (error as { data?: { max?: unknown } } | null)?.data?.max;
  if (typeof max === 'number') return { problem: lx.app.t('bookmarks.problem.sidebarFull', { max }) };
  return { problem: lx.app.t('bookmarks.problem.failed') };
}

const WEB_URL = /^https?:\/\/[^\s/?#]+/i;

const initialData: BookmarksData = {
  groups: [],
  entries: [],
  pinnedIds: [],
  selectedGroupId: '__all__',
  icons: {},
  loading: true,
};

export default definePage({
  data: initialData,
  setup(page) {
    const icons = siteIconCache(page.native.shell, (found) => {
      page.update((d) => {
        for (const [origin, icon] of found) d.icons[origin] = icon;
      });
    });

    const shell = page.native.shell;
    let latestBookmarks: BookmarksSnapshot = { groups: [], entries: [] };

    function syncView() {
      const pinnedIds = latestBookmarks.entries.filter((entry) => entry.pinId).map((entry) => entry.id);
      void icons.want(latestBookmarks.entries.map((entry) => entry.url));
      page.update((d) => {
        d.groups = latestBookmarks.groups;
        d.entries = latestBookmarks.entries;
        d.pinnedIds = pinnedIds;
        // A scope whose rail entry went away falls back to All.
        const scope = d.selectedGroupId;
        const gone = scope === '__pinned__' ? !pinnedIds.length
          : scope === '__ungrouped__' ? !latestBookmarks.groups.length
            : scope !== '__all__' && !latestBookmarks.groups.some((group) => group.id === scope);
        if (gone) d.selectedGroupId = '__all__';
        d.loading = false;
      });
    }

    function applyPins(view: ShellPinsView) {
      const ids = new Set(view.items.flatMap((pin) => (pin.kind === 'site' && pin.id ? [pin.id] : [])));
      void reconcilePins(ids).catch((error) => console.warn('bookmark pins', error));
    }

    /** Creates a group, or renames group `id`; a name another group has is refused here, in words. */
    async function saveGroupName(name: string, id: string | undefined): Promise<Problem> {
      const trimmed = name.trim();
      if (!trimmed) return null;
      if (page.data.groups.some((group) => group.name === trimmed && group.id !== id)) {
        return { problem: lx.app.t('bookmarks.problem.groupExists', { name: trimmed }) };
      }
      try {
        if (id) await renameGroup(id, trimmed);
        else await createGroup(trimmed);
      } catch (error) {
        return problemOf(error);
      }
      return null;
    }

    /** The ids of `ids` with `id` swapped one step by `delta`, or null at an end. */
    function shifted(ids: string[], id: string, delta: -1 | 1): string[] | null {
      const from = ids.indexOf(id);
      const to = from + delta;
      if (from < 0 || to < 0 || to >= ids.length) return null;
      const next = ids.slice();
      [next[from], next[to]] = [next[to], next[from]];
      return next;
    }

    return {
      async onLoad() {
        // System pages open in their own stack; the bar shows back only when a page is under them.
        void page.navigationBar.update({ homeButton: 'hidden' });
        watchBookmarks((snapshot) => {
          latestBookmarks = snapshot;
          syncView();
        }, page.signal);
        shell.watchPins(applyPins, { signal: page.signal });
        await readBookmarks().then((snapshot) => {
          latestBookmarks = snapshot;
          syncView();
        }).catch(() => page.update((d) => { d.loading = false; }));
      },
      actions: {
        async selectGroup({ groupId }: { groupId: string }) {
          page.update((d) => { d.selectedGroupId = groupId; });
        },
        async addBookmark({ title, url, groupId }: { title: string; url: string; groupId: string }): Promise<Problem> {
          if (!WEB_URL.test(url.trim())) return { problem: lx.app.t('bookmarks.problem.url') };
          try {
            const added = await addBookmark({
              url: url.trim(),
              title: title.trim() || undefined,
              groupId: groupId.startsWith('__') ? undefined : groupId,
            });
            // Added while Pinned shows, it is pinned so it stays in view.
            if (groupId === '__pinned__') await setBookmarkPinned(added.id, true, shell);
          } catch (error) {
            return problemOf(error);
          }
          return null;
        },
        /** Applies the edit form: only what changed goes to the store. */
        async updateBookmark({ id, title, groupId, pinned }: { id: string; title: string; groupId: string; pinned: boolean }): Promise<Problem> {
          const entry = page.data.entries.find((item) => item.id === id);
          if (!entry) return { problem: lx.app.t('bookmarks.problem.gone') };
          const nextGroup = groupId.startsWith('__') ? undefined : groupId;
          const nextTitle = title.trim();
          try {
            if (nextTitle !== entry.title) await renameBookmark(id, nextTitle, shell);
            if (nextGroup !== entry.groupId) await moveBookmark(id, nextGroup);
            await setBookmarkPinned(id, pinned, shell);
          } catch (error) {
            return problemOf(error);
          }
          return null;
        },
        async removeBookmark({ id }: { id: string }) {
          await removeBookmark(id, shell);
        },
        async shiftBookmark({ id, delta }: { id: string; delta: -1 | 1 }) {
          const entry = page.data.entries.find((item) => item.id === id);
          if (!entry) return;
          // Reorder one group at a time: the entry's own group.
          const scope = page.data.entries
            .filter((item) => item.groupId === entry.groupId)
            .map((item) => item.id);
          const orderedIds = shifted(scope, id, delta);
          if (!orderedIds) return;
          await reorderBookmarks(entry.groupId, orderedIds);
        },
        async setPinned({ id, pinned }: { id: string; pinned: boolean }): Promise<Problem> {
          try {
            await setBookmarkPinned(id, pinned, shell);
          } catch (error) {
            return problemOf(error);
          }
          return null;
        },
        async createGroup({ name }: { name: string }): Promise<Problem> {
          return saveGroupName(name, undefined);
        },
        async renameGroup({ id, name }: { id: string; name: string }): Promise<Problem> {
          if (!page.data.groups.some((group) => group.id === id)) return { problem: lx.app.t('bookmarks.problem.gone') };
          return saveGroupName(name, id);
        },
        async shiftGroup({ id, delta }: { id: string; delta: -1 | 1 }) {
          const orderedIds = shifted(page.data.groups.map((group) => group.id), id, delta);
          if (!orderedIds) return;
          await reorderGroups(orderedIds);
        },
        async deleteGroup({ id }: { id: string }) {
          await deleteGroup(id);
        },
        async importHtml(): Promise<Notice | null> {
          const result = await pickAndImportBookmarksHtml();
          if (!result) return null;
          return { message: lx.app.t('bookmarks.status.imported', { count: result.imported }) };
        },
        async exportHtml(): Promise<Notice | null> {
          const result = await exportAndSaveBookmarksHtml();
          if (!result) return null;
          return { message: lx.app.t('bookmarks.status.exported', { count: result.count }) };
        },
        async openUrl({ url }: { url: string }) {
          await lx.nav.go({ url });
        },
      },
    };
  },
});
