import { definePage, lx } from '@lingxia/logic';
import { createJinshuSources, type JinshuSource } from '@liulidesign/jinshu/source';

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
    async save({ text }) {
      files[key] = { text, version: files[key].version + 1 };
      return { status: 'saved', version: String(files[key].version) };
    },
    // An unsaved draft survives the app being closed.
    storage: lx.storage,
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
      let saved = source.getState().baseVersion;
      const off = source.subscribe(state => {
        if (state.baseVersion === saved) return;
        saved = state.baseVersion;
        const title = titleOf(files[id].text);
        page.update(d => {
          const doc = d.docs.find(each => each.id === id);
          if (doc) Object.assign(doc, { title: title || doc.title, updated: Date.now() });
        });
      });
      page.signal.addEventListener('abort', off, { once: true });
    };
    /** The editor's channel: the source of the document it names serves it. */
    const syncDoc: typeof sources.serve = (params, channel) => {
      sources.serve(params, channel);
      const id = typeof params === 'object' && params !== null && 'doc' in params ? params.doc : undefined;
      // A document that cannot be opened closes the channel with the reason.
      if (typeof id === 'string' && id) void sources.open(id).then(source => { if (source) track(id, source); }, () => {});
    };
    return {
      actions: {
        syncDoc,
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
