import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createLxMock, setLx } from '@lingxia/logic/testing';
import {
  addBookmark,
  createGroup,
  deleteGroup,
  importBookmarksHtml,
  moveBookmark,
  normalizeBookmarkUrl,
  readBookmarks,
  reconcilePins,
  removeBookmark,
  renameBookmark,
  reorderBookmarks,
  reorderGroups,
  setBookmarkPinned,
} from '../logic/bookmarks.ts';
import { runBookmarkAction } from '../logic/bookmarkAction.ts';
import { formatNetscapeBookmarksHtml, parseNetscapeBookmarksHtml } from '../logic/bookmarksHtml.ts';

function memoryStorage(values = new Map<string, unknown>()) {
  return {
    values,
    get: async (key: string, options?: { decode?: (value: unknown) => unknown }) => {
      if (!values.has(key)) return undefined;
      const value = structuredClone(values.get(key));
      return options?.decode ? options.decode(value) : value;
    },
    set: async (key: string, value: unknown) => { values.set(key, structuredClone(value)); },
    delete: async (key: string) => { values.delete(key); },
  };
}

test('bookmarks CRUD, dedup, grouping and ordering live in lx.storage', async () => {
  setLx(createLxMock({ storage: memoryStorage() } as never));
  const work = await createGroup('Work');
  const docs = await createGroup('Docs');
  const first = await addBookmark({ url: 'HTTPS://Example.COM/a/#frag', title: 'A', groupId: work.id });
  const dup = await addBookmark({ url: 'https://example.com/a/', title: 'Dup' });
  assert.equal(dup.id, first.id, 'normalized URL deduplicates');
  const second = await addBookmark({ url: 'https://b.example/', title: 'B', groupId: work.id });

  await renameBookmark(first.id, 'Alpha');
  await reorderBookmarks(work.id, [second.id, first.id]);
  let snap = await readBookmarks();
  assert.deepEqual(snap.entries.map((e) => [e.id, e.title]), [[second.id, 'B'], [first.id, 'Alpha']]);

  await moveBookmark(second.id, docs.id);
  await reorderGroups([docs.id, work.id]);
  snap = await readBookmarks();
  assert.deepEqual(snap.groups.map((g) => g.id), [docs.id, work.id]);

  await deleteGroup(docs.id);
  snap = await readBookmarks();
  assert.equal(snap.entries.find((e) => e.id === second.id)?.groupId, undefined);

  await removeBookmark(first.id);
  snap = await readBookmarks();
  assert.deepEqual(snap.entries.map((e) => e.id), [second.id]);
});

test('Netscape HTML roundtrip preserves groups and skips non-web schemes', async () => {
  setLx(createLxMock({ storage: memoryStorage() } as never));
  const html = formatNetscapeBookmarksHtml(
    [{ id: 'g1', name: 'Dev & Tools' }],
    [
      { url: 'https://root.example/', title: 'Root' },
      { url: 'https://rust-lang.org/', title: 'Rust', groupId: 'g1' },
    ],
  );
  const parsed = parseNetscapeBookmarksHtml(
    `${html}\n<DT><A HREF="javascript:alert(1)">Bad</A>`,
  );
  assert.deepEqual(parsed, [
    { url: 'https://root.example/', title: 'Root' },
    { url: 'https://rust-lang.org/', title: 'Rust', groupName: 'Dev & Tools' },
  ]);

  const { imported } = await importBookmarksHtml(html);
  assert.equal(imported, 2);
  const again = await importBookmarksHtml(html);
  assert.equal(again.imported, 0, 're-importing existing URLs is idempotent');
  assert.equal(normalizeBookmarkUrl('HTTPS://Rust-Lang.org/#top'), 'https://rust-lang.org');
});

/** The sidebar pin routes, recording each call; `full` makes the sidebar refuse a pin. */
function fakeShell(options: { full?: boolean } = {}) {
  const calls: Array<[string, unknown]> = [];
  let next = 0;
  return {
    calls,
    of: (route: string) => calls.filter(([name]) => name === route).map(([, input]) => input),
    async pinSite(input: { url: string; title?: string }) {
      calls.push(['pinSite', input]);
      if (options.full) throw Object.assign(new Error('the sidebar holds 8 Pins'), { code: 'SHELL_PIN_LIMIT', data: { max: 8 } });
      return { item: { kind: 'site', id: `pin-${++next}`, url: input.url, title: input.title ?? input.url } };
    },
    async unpin(input: { kind: 'site'; id: string }) { calls.push(['unpin', input]); },
    async updateSitePin(input: { id: string; title: string }) { calls.push(['updateSitePin', input]); },
  };
}

test('a stored value that is not a bookmarks list reads as none, and broken entries are dropped', async () => {
  for (const stored of ['garbage', 42, null, { groups: 'x', entries: [] }, { entries: [] }]) {
    setLx(createLxMock({ storage: memoryStorage(new Map([['browserBookmarks', stored]])) } as never));
    assert.deepEqual(await readBookmarks(), { groups: [], entries: [] }, JSON.stringify(stored));
  }
  setLx(createLxMock({
    storage: memoryStorage(new Map([['browserBookmarks', {
      groups: [{ id: 'g', name: 'G' }, { id: 7 }],
      entries: [{ id: 'a', url: 'https://a.example/', title: 'A', pinId: 'p1' }, { id: 'b', url: 3 }, null, { id: 'c', url: 'https://c.example/', title: 'C', pinId: 5 }],
    }]])),
  } as never));
  assert.deepEqual(await readBookmarks(), {
    groups: [{ id: 'g', name: 'G' }],
    entries: [{ id: 'a', url: 'https://a.example/', title: 'A', pinId: 'p1' }, { id: 'c', url: 'https://c.example/', title: 'C' }],
  });
});

test('a pinned bookmark keeps its pin through a rename, a move and a group delete, and loses it when removed', async () => {
  setLx(createLxMock({ storage: memoryStorage() } as never));
  const shell = fakeShell();
  const group = await createGroup('Work');
  const entry = await addBookmark({ url: 'https://a.example/', title: 'A', groupId: group.id });
  await setBookmarkPinned(entry.id, true, shell);
  const pinned = (await readBookmarks()).entries[0];
  assert.equal(pinned.pinId, 'pin-1', 'the id pinSite returned');
  assert.deepEqual(shell.of('pinSite'), [{ url: 'https://a.example/', title: 'A' }]);
  await setBookmarkPinned(entry.id, true, shell);
  assert.equal(shell.of('pinSite').length, 1, 'pinning a pinned bookmark asks nothing');

  await renameBookmark(entry.id, 'Alpha', shell);
  assert.deepEqual(shell.of('updateSitePin'), [{ id: 'pin-1', title: 'Alpha' }]);
  await moveBookmark(entry.id, undefined);
  await deleteGroup(group.id);
  assert.equal((await readBookmarks()).entries[0].pinId, 'pin-1');

  await removeBookmark(entry.id, shell);
  assert.deepEqual(shell.of('unpin'), [{ kind: 'site', id: 'pin-1' }]);
  assert.deepEqual((await readBookmarks()).entries, []);
});

test('a full sidebar refuses the pin with its limit and the bookmark stays unpinned', async () => {
  setLx(createLxMock({ storage: memoryStorage() } as never));
  const entry = await addBookmark({ url: 'https://a.example/', title: 'A' });
  await assert.rejects(setBookmarkPinned(entry.id, true, fakeShell({ full: true })), (error: { data?: { max?: number } }) => error.data?.max === 8);
  assert.equal((await readBookmarks()).entries[0].pinId, undefined);
});

test('a pin removed in the sidebar clears its bookmark, a pin just made is not lost to an older snapshot', async () => {
  setLx(createLxMock({ storage: memoryStorage() } as never));
  const shell = fakeShell();
  const kept = await addBookmark({ url: 'https://a.example/', title: 'A' });
  const gone = await addBookmark({ url: 'https://b.example/', title: 'B' });
  await setBookmarkPinned(kept.id, true, shell);
  await setBookmarkPinned(gone.id, true, shell);
  // Sent before either pin was made, and delivered after.
  await reconcilePins(new Set());
  assert.deepEqual((await readBookmarks()).entries.map((e) => e.pinId), ['pin-1', 'pin-2']);
  await reconcilePins(new Set(['pin-1', 'pin-2']));
  await reconcilePins(new Set(['pin-1']));
  assert.deepEqual((await readBookmarks()).entries.map((e) => e.pinId), ['pin-1', undefined]);
});

test('a snapshot that shows a new pin before pinSite answers does not keep that pin past its removal', async () => {
  setLx(createLxMock({ storage: memoryStorage() } as never));
  const shell = fakeShell();
  const entry = await addBookmark({ url: 'https://a.example/', title: 'A' });
  const pinSite = shell.pinSite.bind(shell);
  shell.pinSite = async (input) => {
    const answer = await pinSite(input);
    await reconcilePins(new Set([answer.item.id]));
    return answer;
  };
  await setBookmarkPinned(entry.id, true, shell);
  assert.equal((await readBookmarks()).entries[0].pinId, 'pin-1');
  await reconcilePins(new Set());
  assert.equal((await readBookmarks()).entries[0].pinId, undefined);
});

test('the address bar press bookmarks the page, then removes it, sending the button again each time', async () => {
  const t = (key: string) => key;
  setLx(createLxMock({ app: { t }, storage: memoryStorage() } as never));
  const watches = new Map<string, (event: any) => unknown>();
  const sent: Array<{ tabId: string; url: string; actions: Array<{ id: string; selected?: boolean; label: string; key?: string }> }> = [];
  const watch = (route: string) => (onEvent: (event: any) => unknown) => { watches.set(route, onEvent); };
  const native = {
    tabs: { watchActive: watch('tabs.watchActive') },
    addressBar: {
      setActions: async (input: (typeof sent)[number]) => { sent.push(input); },
      watchActionPresses: watch('addressBar.watchActionPresses'),
    },
    shell: { ...fakeShell(), watchPins: watch('shell.watchPins') },
  };
  const stop = new AbortController();
  runBookmarkAction(native as never, stop.signal);
  const settle = () => new Promise((resolve) => setTimeout(resolve, 10));
  watches.get('tabs.watchActive')!({ tabId: 'tab-1', atStart: false, url: 'https://a.example/x', title: 'X' });
  await settle();
  assert.deepEqual(sent.at(-1), {
    tabId: 'tab-1',
    url: 'https://a.example/x',
    actions: [{ id: 'bookmark', icon: 'public/icons/bookmark.svg', selectedIcon: 'public/icons/bookmark-filled.svg', label: 'bookmarks.action.add', selected: false, key: 'd' }],
  });
  watches.get('addressBar.watchActionPresses')!({ tabId: 'tab-1', id: 'bookmark', url: 'https://a.example/x', title: 'X' });
  await settle();
  assert.deepEqual((await readBookmarks()).entries.map((e) => [e.url, e.title]), [['https://a.example/x', 'X']]);
  assert.equal(sent.at(-1)!.actions[0].selected, true);
  assert.equal(sent.at(-1)!.actions[0].label, 'bookmarks.action.remove');
  watches.get('addressBar.watchActionPresses')!({ tabId: 'tab-1', id: 'bookmark', url: 'https://a.example/x', title: 'X' });
  await settle();
  assert.deepEqual((await readBookmarks()).entries, []);
  assert.equal(sent.at(-1)!.actions[0].selected, false);
  const before = sent.length;
  watches.get('tabs.watchActive')!({ tabId: 'tab-1', atStart: true, url: null });
  await settle();
  assert.equal(sent.length, before, 'a tab at its start gets no actions');
  stop.abort();
});
