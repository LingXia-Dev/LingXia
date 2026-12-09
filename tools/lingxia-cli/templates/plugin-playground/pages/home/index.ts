import { definePage, lx } from '@lingxia/logic';
import { playground } from '../../playground/manifest';
import { callExport, clearLog, closeOpen, describePlacement, openPage, report, resetData, runScenario, snapshot, subscribe } from '../../playground/run';
import type { NativePluginPlacement } from '@lingxia/logic/automation';
import type { OpenPage, RunEntry } from '../../playground/types';

/** What the editors held at their last run, so a reload keeps them. */
const EDITORS_KEY = 'playground.editors';

type Shape = 'cover' | 'sheet' | 'drawer';

export interface PageEditor {
  params: string;
  shape: Shape;
  /** Sheet height ratio or drawer width, as typed; empty for the default. */
  size: string;
}

export interface Editors {
  pages: Record<string, PageEditor>;
  /** Each export's args, a JSON array as typed. */
  exports: Record<string, string>;
}

const blankPage: PageEditor = { params: '{}', shape: 'sheet', size: '' };

function editorsFrom(saved: unknown): Editors {
  const stored = (saved && typeof saved === 'object' ? saved : {}) as Partial<Editors>;
  const pages: Record<string, PageEditor> = {};
  for (const name of playground.pages) pages[name] = { ...blankPage, ...stored.pages?.[name] };
  const exports: Record<string, string> = {};
  for (const name of playground.exports) exports[name] = stored.exports?.[name] ?? '[]';
  return { pages, exports };
}

function placementOf(editor: PageEditor): NativePluginPlacement {
  const size = editor.size.trim() === '' ? undefined : Number(editor.size);
  if (editor.shape === 'sheet' && size !== undefined) return { sheet: { heightRatio: size } };
  if (editor.shape === 'drawer' && size !== undefined) return { drawer: { width: size } };
  return editor.shape;
}

function scenarioSummary(scenario: (typeof playground.scenarios)[number]): string {
  if ('page' in scenario) {
    return `open ${scenario.page} · ${describePlacement(scenario.placement ?? 'sheet')}`;
  }
  const count = scenario.args?.length ?? 0;
  return `${scenario.call}(${count === 0 ? '' : count === 1 ? '1 arg' : `${count} args`})`;
}

export default definePage({
  data: {
    plugin: playground.plugin,
    pages: playground.pages,
    exports: playground.exports,
    scenarios: playground.scenarios.map(scenario => ({ name: scenario.name, summary: scenarioSummary(scenario) })),
    grants: playground.grants,
    /** `null` until the saved editors are read. */
    editors: null as Editors | null,
    runs: [] as RunEntry[],
    open: null as OpenPage | null,
  },
  setup(page) {
    const sync = () => page.set(snapshot());

    async function remember(change: (editors: Editors) => void) {
      const editors: Editors = JSON.parse(JSON.stringify(page.data.editors ?? editorsFrom(undefined)));
      change(editors);
      page.set({ editors });
      try {
        await lx.storage.set(EDITORS_KEY, editors);
      } catch (error) {
        console.warn('[playground] editors not saved', error);
      }
    }

    return {
      async onLoad() {
        page.signal.addEventListener('abort', subscribe(sync));
        sync();
        let saved: unknown;
        try {
          saved = await lx.storage.get(EDITORS_KEY);
        } catch (error) {
          console.warn('[playground] saved editors unreadable', error);
        }
        page.set({ editors: editorsFrom(saved) });
      },
      actions: {
        async open({ page: name, editor }: { page: string; editor: PageEditor }) {
          await remember(editors => {
            editors.pages[name] = editor;
          });
          let params: unknown;
          try {
            params = JSON.parse(editor.params.trim() || '{}');
          } catch (error) {
            void report(`open ${name}`, editor.params, error);
            return;
          }
          // The run settles when the page closes; the log shows it.
          void openPage(name, { params, placement: placementOf(editor) });
        },
        async call({ name, args }: { name: string; args: string }) {
          await remember(editors => {
            editors.exports[name] = args;
          });
          let parsed: unknown;
          try {
            parsed = JSON.parse(args.trim() || '[]');
          } catch (error) {
            void report(`${name}()`, args, error);
            return;
          }
          void callExport(name, ...(Array.isArray(parsed) ? parsed : [parsed]));
        },
        run({ name }: { name: string }) {
          void runScenario(name);
        },
        async close() {
          await closeOpen();
        },
        clear() {
          clearLog();
        },
        async reset() {
          await resetData();
        },
      },
    };
  },
});
