import { definePage, lx } from '@lingxia/logic';
import { createJinshuSources, type JinshuSource, type MinimalChannelEndpoint } from '@liulidesign/jinshu/source';

export interface Doc {
  id: string;
  title: string;
  /** Last saved, in ms since the epoch. */
  updated: number;
}

// Sample documents held in memory; read and write yours in load and save.
const docs: Doc[] = [
  { id: 'd-3', title: 'Beta launch plan', updated: Date.UTC(2026, 10, 30, 9, 42) },
  { id: 'd-2', title: 'Interview notes', updated: Date.UTC(2026, 10, 28, 15, 10) },
];
const files: Record<string, { text: string; version: number }> = {
  'd-3': { text: '# Beta launch plan\n\nInvite **forty teams** in March, then open the waitlist.\n\n- Write the invite\n- Set up the feedback form\n', version: 1 },
  'd-2': { text: '# Interview notes\n\nEvery team asked for *offline* drafts.\n', version: 1 },
};
let next = 4;

const titleOf = (text: string) => /^#\s+(.+)$/m.exec(text)?.[1].trim() ?? '';

// One source per document for as long as Logic runs: it keeps the draft, history and saving.
const sources = createJinshuSources(key => {
  if (!files[key]) return null;
  return {
    format: 'markdown',
    saveMode: 'auto',
    load: async () => ({ text: files[key].text, version: String(files[key].version) }),
    async save(_doc, _base, file) {
      files[key] = { text: file.text, version: files[key].version + 1 };
      return { ok: true, version: String(files[key].version) };
    },
    // An unsaved draft survives the app being closed.
    storage: {
      get: k => lx.storage.get(k),
      set: (k, value) => lx.storage.set(k, value as never),
      remove: k => lx.storage.delete(k),
    },
  };
});

export default definePage({
  data: { docs },
  setup(page) {
    const tracked = new Set<string>();
    // Each save of an open document renames it from its first heading and stamps the time.
    const track = (id: string, source: JinshuSource) => {
      if (tracked.has(id)) return;
      tracked.add(id);
      let saved = source.getState().savedRevision;
      const off = source.subscribe(state => {
        if (state.savedRevision === saved) return;
        saved = state.savedRevision;
        const title = titleOf(files[id].text);
        page.update(d => {
          const doc = d.docs.find(each => each.id === id);
          if (doc) Object.assign(doc, { title: title || doc.title, updated: Date.now() });
        });
      });
      page.signal.addEventListener('abort', off, { once: true });
    };
    return {
      actions: {
        /** The editor's channel: the source of the document it names serves it. */
        syncDoc(params: unknown, channel: MinimalChannelEndpoint) {
          const id = (params as { doc?: unknown } | undefined)?.doc;
          if (typeof id !== 'string') return;
          void sources.open(id).then(source => {
            if (!source) return;
            track(id, source);
            source.serve(channel, params as never);
          });
        },
        /** A new, empty document first in the list; returns its id to open. */
        create({ title }: { title: string }) {
          const id = `d-${next++}`;
          files[id] = { text: `# ${title}\n`, version: 1 };
          page.update(d => void d.docs.unshift({ id, title, updated: Date.now() }));
          return id;
        },
      },
    };
  },
});
