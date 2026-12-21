import { lx } from '@lingxia/logic';
import { formatNetscapeBookmarksHtml, parseNetscapeBookmarksHtml } from './bookmarksHtml';

export interface BookmarkGroup {
  id: string;
  name: string;
}

export interface BookmarkEntry {
  id: string;
  url: string;
  title: string;
  groupId?: string;
  /** The sidebar pin `shell.pinSite` made for it; matched by id, never by address. */
  pinId?: string;
}

/** The sidebar pin routes a bookmark's pin goes through. */
export interface PinShell {
  pinSite(input: { url: string; title?: string }): Promise<{ item: { kind: string; id?: string } }>;
  unpin(input: { kind: 'site'; id: string }): Promise<unknown>;
  updateSitePin(input: { id: string; title: string }): Promise<unknown>;
}

export interface BookmarksSnapshot {
  groups: BookmarkGroup[];
  entries: BookmarkEntry[];
}

const STORAGE_KEY = 'browserBookmarks';
const WEB_URL = /^https?:\/\/[^\s/?#]+/i;

let seq = 0;
function nextId(prefix: string): string {
  seq += 1;
  return `${prefix}-${Date.now().toString(36)}-${seq}`;
}

/** Canonical URL comparison key: trimmed, fragment/trailing slash stripped, scheme+host lowered. */
export function normalizeBookmarkUrl(raw: string): string {
  let s = raw.trim();
  const hash = s.indexOf('#');
  if (hash >= 0) s = s.slice(0, hash);
  if (s.endsWith('/')) s = s.slice(0, -1);
  const sep = s.indexOf('://');
  if (sep < 0) return s;
  const scheme = s.slice(0, sep).toLowerCase();
  const rest = s.slice(sep + 3);
  const splitIdx = rest.search(/[/?]/);
  if (splitIdx < 0) return `${scheme}://${rest.toLowerCase()}`;
  return `${scheme}://${rest.slice(0, splitIdx).toLowerCase()}${rest.slice(splitIdx)}`;
}

function defaultTitle(url: string): string {
  try {
    return new URL(url).host || url;
  } catch {
    return url;
  }
}

function ungrouped(entry: BookmarkEntry): BookmarkEntry {
  const { groupId: _, ...rest } = entry;
  return rest;
}

function unpinned(entry: BookmarkEntry): BookmarkEntry {
  const { pinId: _, ...rest } = entry;
  return rest;
}

function decode(value: unknown): BookmarksSnapshot | undefined {
  const stored = value as Partial<BookmarksSnapshot> | null;
  if (!stored || !Array.isArray(stored.groups) || !Array.isArray(stored.entries)) return undefined;
  const groups = stored.groups.filter((g): g is BookmarkGroup =>
    typeof g?.id === 'string' && typeof g.name === 'string');
  const entries = stored.entries.filter((e): e is BookmarkEntry =>
    typeof e?.id === 'string' && typeof e.url === 'string' && typeof e.title === 'string')
    .map((e) => ({
      id: e.id,
      url: e.url,
      title: e.title,
      ...(typeof e.groupId === 'string' && e.groupId ? { groupId: e.groupId } : {}),
      ...(typeof e.pinId === 'string' && e.pinId ? { pinId: e.pinId } : {}),
    }));
  return { groups, entries };
}

const watchers = new Set<(snapshot: BookmarksSnapshot) => void>();

async function load(): Promise<BookmarksSnapshot> {
  return (await lx.storage.get(STORAGE_KEY, { decode })) ?? { groups: [], entries: [] };
}

async function save(next: BookmarksSnapshot): Promise<BookmarksSnapshot> {
  await lx.storage.set(STORAGE_KEY, next as never);
  for (const watcher of watchers) watcher(next);
  return next;
}

export async function readBookmarks(): Promise<BookmarksSnapshot> {
  return load();
}

export function watchBookmarks(onSnapshot: (snapshot: BookmarksSnapshot) => void, signal: AbortSignal): void {
  watchers.add(onSnapshot);
  signal.addEventListener('abort', () => watchers.delete(onSnapshot), { once: true });
  void load().then((current) => { if (!signal.aborted) onSnapshot(current); });
}

export async function addBookmark(input: { url: string; title?: string; groupId?: string }): Promise<BookmarkEntry> {
  const url = input.url.trim();
  if (!WEB_URL.test(url)) throw new Error('invalid bookmark URL');
  const state = await load();
  const normalized = normalizeBookmarkUrl(url);
  const existing = state.entries.find((entry) => normalizeBookmarkUrl(entry.url) === normalized);
  if (existing) return existing;
  const groupId = input.groupId && state.groups.some((g) => g.id === input.groupId) ? input.groupId : undefined;
  const entry: BookmarkEntry = {
    id: nextId('bm'),
    url,
    title: input.title?.trim() || defaultTitle(url),
    ...(groupId ? { groupId } : {}),
  };
  await save({ groups: state.groups, entries: [...state.entries, entry] });
  return entry;
}

/** Renames bookmark `id`, and its sidebar pin with it. */
export async function renameBookmark(id: string, title: string, shell?: PinShell): Promise<BookmarksSnapshot> {
  const state = await load();
  const entry = state.entries.find((item) => item.id === id);
  if (!entry) return state;
  const nextTitle = title.trim() || defaultTitle(entry.url);
  if (entry.pinId && shell) await shell.updateSitePin({ id: entry.pinId, title: nextTitle });
  const entries = state.entries.map((item) => (item.id === id ? { ...item, title: nextTitle } : item));
  return save({ groups: state.groups, entries });
}

export async function moveBookmark(id: string, groupId: string | undefined): Promise<BookmarksSnapshot> {
  const state = await load();
  const validGroup = groupId && state.groups.some((g) => g.id === groupId) ? groupId : undefined;
  const entries = state.entries.map((entry) => {
    if (entry.id !== id) return entry;
    return validGroup ? { ...entry, groupId: validGroup } : ungrouped(entry);
  });
  return save({ groups: state.groups, entries });
}

/** Removes bookmark `id`, and its sidebar pin with it. */
export async function removeBookmark(id: string, shell?: PinShell): Promise<BookmarksSnapshot> {
  const state = await load();
  const entry = state.entries.find((item) => item.id === id);
  if (entry?.pinId && shell) await shell.unpin({ kind: 'site', id: entry.pinId });
  return save({ groups: state.groups, entries: state.entries.filter((item) => item.id !== id) });
}

/** The bookmark for `url`, as the address bar asks. */
export async function findBookmark(url: string): Promise<BookmarkEntry | undefined> {
  const normalized = normalizeBookmarkUrl(url);
  return (await load()).entries.find((entry) => normalizeBookmarkUrl(entry.url) === normalized);
}

/** The address bar's press: bookmarks `url`, or removes its bookmark; whether it is bookmarked now. */
export async function toggleBookmark(url: string, title: string, shell?: PinShell): Promise<boolean> {
  const existing = await findBookmark(url);
  if (existing) {
    await removeBookmark(existing.id, shell);
    return false;
  }
  await addBookmark({ url, title });
  return true;
}

// Pins made in this run that no pins snapshot has shown yet: an older snapshot may still be
// on its way, and must not read as the pin's removal.
const freshPins = new Set<string>();
/** The site pins in the newest sidebar snapshot; a pin already in it needs no grace. */
let lastSitePins: ReadonlySet<string> = new Set();

/** Pins bookmark `id` to the sidebar or unpins it; a full sidebar throws with `data.max`. */
export async function setBookmarkPinned(id: string, pinned: boolean, shell: PinShell): Promise<BookmarksSnapshot> {
  const state = await load();
  const entry = state.entries.find((item) => item.id === id);
  if (!entry || Boolean(entry.pinId) === pinned) return state;
  let pinId: string | undefined;
  if (pinned) {
    const { item } = await shell.pinSite({ url: entry.url, title: entry.title });
    pinId = item.kind === 'site' ? item.id : undefined;
    if (pinId && !lastSitePins.has(pinId)) freshPins.add(pinId);
  } else {
    await shell.unpin({ kind: 'site', id: entry.pinId! });
  }
  const current = await load();
  const entries = current.entries.map((item) => {
    if (item.id !== id) return item;
    return pinId ? { ...item, pinId } : unpinned(item);
  });
  return save({ groups: current.groups, entries });
}

/** The sidebar's site pins now: a bookmark whose pin the user removed there forgets it. */
export async function reconcilePins(sitePinIds: ReadonlySet<string>): Promise<void> {
  lastSitePins = sitePinIds;
  for (const id of sitePinIds) freshPins.delete(id);
  const state = await load();
  let changed = false;
  const entries = state.entries.map((entry) => {
    if (!entry.pinId || sitePinIds.has(entry.pinId) || freshPins.has(entry.pinId)) return entry;
    changed = true;
    return unpinned(entry);
  });
  if (changed) await save({ groups: state.groups, entries });
}

export async function reorderBookmarks(groupId: string | undefined, orderedIds: readonly string[]): Promise<BookmarksSnapshot> {
  const state = await load();
  const byId = new Map(state.entries.map((entry) => [entry.id, entry]));
  const inScope = state.entries.filter((entry) => entry.groupId === groupId);
  if (orderedIds.length !== inScope.length) return state;
  const reordered = orderedIds.map((id) => byId.get(id)).filter((e): e is BookmarkEntry => Boolean(e) && e!.groupId === groupId);
  if (reordered.length !== inScope.length) return state;
  let cursor = 0;
  const entries = state.entries.map((entry) => (entry.groupId === groupId ? reordered[cursor++] : entry));
  return save({ groups: state.groups, entries });
}

export async function createGroup(name: string): Promise<BookmarkGroup> {
  const trimmed = name.trim();
  if (!trimmed) throw new Error('group name must not be empty');
  const state = await load();
  const group: BookmarkGroup = { id: nextId('grp'), name: trimmed };
  await save({ groups: [...state.groups, group], entries: state.entries });
  return group;
}

export async function renameGroup(id: string, name: string): Promise<BookmarksSnapshot> {
  const trimmed = name.trim();
  if (!trimmed) return load();
  const state = await load();
  const groups = state.groups.map((group) => (group.id === id ? { ...group, name: trimmed } : group));
  return save({ groups, entries: state.entries });
}

export async function reorderGroups(orderedIds: readonly string[]): Promise<BookmarksSnapshot> {
  const state = await load();
  if (orderedIds.length !== state.groups.length) return state;
  const byId = new Map(state.groups.map((group) => [group.id, group]));
  const groups = orderedIds.map((id) => byId.get(id)).filter((g): g is BookmarkGroup => Boolean(g));
  if (groups.length !== state.groups.length) return state;
  return save({ groups, entries: state.entries });
}

export async function deleteGroup(id: string): Promise<BookmarksSnapshot> {
  const state = await load();
  const groups = state.groups.filter((group) => group.id !== id);
  const entries = state.entries.map((entry) => (entry.groupId === id ? ungrouped(entry) : entry));
  return save({ groups, entries });
}

export async function importBookmarksHtml(html: string): Promise<{ imported: number }> {
  const parsed = parseNetscapeBookmarksHtml(html);
  if (!parsed.length) return { imported: 0 };
  const state = await load();
  const groups = [...state.groups];
  const entries = [...state.entries];
  const seen = new Set(entries.map((entry) => normalizeBookmarkUrl(entry.url)));
  const groupByName = new Map(groups.map((group) => [group.name, group]));
  let imported = 0;

  for (const item of parsed) {
    const normalized = normalizeBookmarkUrl(item.url);
    if (seen.has(normalized)) continue;
    seen.add(normalized);
    let groupId: string | undefined;
    if (item.groupName) {
      let group = groupByName.get(item.groupName);
      if (!group) {
        group = { id: nextId('grp'), name: item.groupName };
        groups.push(group);
        groupByName.set(group.name, group);
      }
      groupId = group.id;
    }
    entries.push({
      id: nextId('bm'),
      url: item.url,
      title: item.title || defaultTitle(item.url),
      ...(groupId ? { groupId } : {}),
    });
    imported += 1;
  }

  if (imported > 0) await save({ groups, entries });
  return { imported };
}

export async function pickAndImportBookmarksHtml(): Promise<{ imported: number } | null> {
  let picked;
  try {
    picked = await lx.pick.file({ filters: [{ name: 'HTML', extensions: ['html', 'htm'] }] });
  } catch (error) {
    if ((error as { reason?: string } | null)?.reason === 'pickerOpen') return null;
    throw error;
  }
  if (picked.status !== 'ok') return null;
  const html = await lx.fs.file(picked.file.path).text();
  return importBookmarksHtml(html);
}

export async function exportAndSaveBookmarksHtml(): Promise<{ count: number } | null> {
  const state = await load();
  const html = formatNetscapeBookmarksHtml(state.groups, state.entries);
  let saved;
  try {
    saved = await lx.pick.saveFile({
      suggestedName: 'bookmarks.html',
      filters: [{ name: 'HTML', extensions: ['html', 'htm'] }],
      data: html,
    });
  } catch (error) {
    if ((error as { reason?: string } | null)?.reason === 'pickerOpen') return null;
    throw error;
  }
  if (saved.status !== 'ok') return null;
  return { count: state.entries.length };
}
