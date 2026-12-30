import { definePage, lx, type } from '@lingxia/logic';
import type { JinshuDocument } from '@liulidesign/jinshu/schema';
import { emptyJinshuPageState, type JinshuMissingReason } from '@liulidesign/jinshu/source';
import {
  ensureLocalFileRegistered,
  getSavedDoc,
  isCourse,
  LESSON_KEY,
  markSeen,
  openAgentPage,
  reopenLocalFile,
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
    /** Why a local file's document cannot reach its file; empty while it can. */
    fileProblem: '' as JinshuMissingReason | '',
  },
  setup(thisPage) {
    let key = LESSON_KEY;
    let mode: DocMode = 'read';
    let unwatchRuns = () => {};
    // Found before the source opened: a restored draft is then made to look at its file.
    let fileProblem: JinshuMissingReason | undefined;
    // The chrome follows the document while the page shows it; hiding or leaving saves an auto-saving draft.
    const shown = sources.bind(thisPage, (d, doc, state) => {
      d.doc = doc;
      d.isCourse = isCourse(doc.key);
      d.mode = mode;
      // Sent only while the page shows them: a long document is large.
      d.savedDoc = state && mode === 'changes' ? getSavedDoc(doc.key) : null;
      d.draftDoc = state && mode === 'changes' ? state.doc : null;
      // Jinshu speaks for a missing file: the editor's notice, or in place of a document that could
      // not load. Only a document read from a file that has since gone needs the page's banner.
      d.fileProblem = (mode !== 'edit' ? state?.missing : undefined) ?? '';
    });

    return {
      async onLoad(query) {
        key = query.doc ?? LESSON_KEY;
        mode = query.mode === 'edit' || query.mode === 'changes' ? query.mode : 'read';
        const notes = takeImportNotes(key);
        thisPage.update(d => {
          // Before the document is read, so the page does not show another mode first.
          d.mode = mode;
          d.openAt = query.at ?? '';
          d.importNotes = notes;
          // A page reused for another document never keeps the last one's file.
          d.file = null;
        });
        // Each page shows the runs started from it; another document's page starts clean.
        unwatchRuns = watchRuns(runs => thisPage.update(d => void (d.runs = runs.filter(r => r.doc === key))));
        fileProblem = await ensureLocalFileRegistered(key).catch(() => undefined);
        const source = await shown.show(key);
        // A restored draft does not look at its file: make the source see what the check found.
        if (fileProblem && source) await source.refresh();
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
          shown.writeAgain();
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
        /** Picks the file again and shows it in place of the one that was lost. */
        async reopenFile() {
          const next = await reopenLocalFile(key);
          if (next) await lx.nav.go({ page: 'doc', params: { doc: next, mode: 'edit' } }, { replace: true });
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
        /** To the library, also where a link opened this document first and nothing is behind it. */
        async back() {
          await lx.nav.go({ page: 'home' }, { reuse: true, replace: true });
        },
      },
    };
  },
});
