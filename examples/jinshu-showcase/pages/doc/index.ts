import { definePage, lx, type } from '@lingxia/logic';
import { extractOutline, type JinshuDocument, type OutlineItem } from '@liulidesign/jinshu/schema';
import { emptyJinshuPageState } from '@liulidesign/jinshu/source';
import {
  ensureLocalFileRegistered,
  getSavedDoc,
  isCourse,
  LESSON_KEY,
  markSeen,
  openAgentPage,
  runScenario,
  sources,
  sourceFile,
  takeImportNotes,
  watchRuns,
  type RunLog,
  type ScenarioId,
  type SourceFile,
} from '../../logic/store';
import { headOf, type ShownFile } from '../../shared/agent';

export type DocMode = 'read' | 'edit' | 'changes';

/** The file as the page shows it: a long one is cut, and says how much more there is. */
function clipFile(file: SourceFile): ShownFile {
  const head = headOf(file.text);
  if (file.format === 'markdown') return { ...file, text: head.text, more: head.more };
  const md = headOf(file.markdown);
  return { ...file, text: head.text, more: head.more, markdown: md.text, markdownMore: md.more };
}

export default definePage({
  // Strings: an agent's tool result opens this page too, so `onLoad` checks `mode` itself.
  params: type<{ doc?: string; mode?: string; at?: string }>(),
  data: {
    /** The document as the chrome shows it; empty until onLoad says which one. */
    doc: emptyJinshuPageState(),
    isCourse: false,
    mode: 'read' as DocMode,
    outline: [] as OutlineItem[],
    // Sent only while the page shows them: a long document is large.
    savedDoc: null as JinshuDocument | null,
    draftDoc: null as JinshuDocument | null,
    runs: [] as RunLog[],
    /** The block to open at: where an agent's change landed. */
    openAt: '',
    /** The file as `save` would write it, while the person looks at it. */
    file: null as ShownFile | null,
    /** What a just-imported Markdown text could not keep, shown once. */
    importNotes: [] as string[],
  },
  setup(thisPage) {
    let key = LESSON_KEY;
    let mode: DocMode = 'read';
    let unwatchRuns = () => {};
    let outlineDoc: JinshuDocument | null = null;
    let outlineItems: OutlineItem[] = [];
    // The chrome follows the document while the page shows it; hiding or leaving saves an auto-saving draft.
    const shown = sources.bind(thisPage, (d, doc, state) => {
      d.doc = doc;
      d.isCourse = isCourse(doc.key);
      d.mode = mode;
      if (!state) {
        outlineDoc = null;
        outlineItems = [];
      } else if (state.doc !== outlineDoc) {
        outlineDoc = state.doc;
        outlineItems = extractOutline(state.doc);
      }
      d.outline = outlineItems;
      // Sent only while the page shows them: a long document is large.
      d.savedDoc = state && mode === 'changes' ? getSavedDoc(doc.key) : null;
      d.draftDoc = state && mode === 'changes' ? state.doc : null;
    });

    return {
      async onLoad(query) {
        key = query.doc ?? LESSON_KEY;
        mode = query.mode === 'edit' || query.mode === 'changes' ? query.mode : 'read';
        const notes = takeImportNotes(key);
        thisPage.update(d => {
          d.openAt = query.at ?? '';
          d.importNotes = notes;
          // A page reused for another document never keeps the last one's file.
          d.file = null;
        });
        // Each page shows the runs started from it; another document's page starts clean.
        unwatchRuns = watchRuns(runs => thisPage.update(d => void (d.runs = runs.filter(r => r.doc === key))));
        await ensureLocalFileRegistered(key).catch(() => undefined);
        await shown.show(key);
        markSeen(key);
      },
      onUnload() {
        // The binding stops with the page; the source and its draft stay for other pages and the agent.
        markSeen(key);
        unwatchRuns();
      },
      actions: {
        syncDoc: sources.serve,
        setMode({ mode: next }: { mode: DocMode }) {
          mode = next;
          shown.refresh();
        },
        async showFile() {
          const file = await sourceFile(key);
          thisPage.update(d => void (d.file = file && clipFile(file)));
        },
        async copyFile({ as }: { as: 'file' | 'markdown' }) {
          const file = await sourceFile(key);
          if (!file) return;
          await lx.clipboard.writeText(as === 'markdown' && file.format === 'json' ? file.markdown : file.text);
          lx.ui.toast('已复制');
        },
        closeFile() {
          thisPage.update(d => void (d.file = null));
        },
        dismissNotes() {
          thisPage.update(d => void (d.importNotes = []));
        },
        run({ scenario }: { scenario: ScenarioId }) {
          void runScenario(scenario, key);
        },
        openPage({ page }: { page: string }) {
          return openAgentPage(page);
        },
        async back() {
          await lx.nav.back();
        },
      },
    };
  },
});
