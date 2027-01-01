import { definePage, lx, type DownloadTask, type TransferProgress } from '@lingxia/logic';
import type {
  ConptyStatus,
  ControlSurfaceTerminalApi,
  TerminalFontSettings,
  TerminalSettingsPatch,
  TerminalSettingsSnapshot,
  TerminalSettingsWriteResult,
} from '@lingxia/logic/internal/terminal-settings';
import { mergeSchemes, type SchemeEntry } from './schemes.ts';

type Status = 'loading' | 'ready' | 'unavailable';

interface SettingsData {
  status: Status;
  snapshot: TerminalSettingsSnapshot | null;
  schemes: SchemeEntry[];
  /** Installed monospaced families, plus the one in use, sorted. */
  fonts: string[];
  /** Null off Windows, where there is no console runtime to choose. */
  inlineImages: InlineImages | null;
  inlineImagesProgress: TransferProgress | null;
  /** The keyboard has an Option key: only on macOS. */
  optionKey: boolean;
}

/** The console runtime's state as the page shows it; its package URL stays in Logic. */
interface InlineImages {
  enabled: boolean;
  installed: boolean;
}

function inlineImagesOf({ enabled, installed }: ConptyStatus): InlineImages {
  return { enabled, installed };
}

export type ImportOutcome =
  | { status: 'imported'; name: string }
  | { status: 'canceled' };

const initialData: SettingsData = {
  status: 'loading',
  snapshot: null,
  schemes: [],
  fonts: [],
  inlineImages: null,
  inlineImagesProgress: null,
  optionKey: false,
};

// This lxapp's runtime mounts the settings members the public `lx` type leaves out.
function terminal() {
  return lx.control.terminal as ControlSurfaceTerminalApi;
}

const MAX_FONT_OPTIONS = 64;

function fontFamilies(fonts: readonly { family: string; monospace: boolean }[], current: string): string[] {
  const families = new Set(fonts.filter((font) => font.monospace).map((font) => font.family));
  if (current) families.add(current);
  const sorted = [...families].sort((a, b) => a.localeCompare(b));
  if (sorted.length <= MAX_FONT_OPTIONS) return sorted;
  const capped = sorted.slice(0, MAX_FONT_OPTIONS);
  if (current && !capped.includes(current)) {
    capped[MAX_FONT_OPTIONS - 1] = current;
    capped.sort((a, b) => a.localeCompare(b));
  }
  return capped;
}

/** What WCAG asks of text. */
const READABLE_CONTRAST = 4.5;

export default definePage({
  data: initialData,
  setup(page) {
    let download: DownloadTask | null = null;
    // Writes run one at a time against the latest revision, so quick changes never race each other.
    let queue: Promise<unknown> = Promise.resolve();
    function serial<T>(work: () => Promise<T>): Promise<T> {
      const next = queue.then(work, work);
      queue = next.catch(() => {});
      return next;
    }

    function show(snapshot: TerminalSettingsSnapshot) {
      page.update((d) => { d.snapshot = snapshot; });
    }

    /** A field-level write; another writer moving the revision only means trying once more on top of it. */
    async function write(attempt: (baseRevision: number) => Promise<TerminalSettingsWriteResult>): Promise<void> {
      return serial(async () => {
        const revision = page.data.snapshot?.revision ?? (await terminal().settings.get()).revision;
        const first = await attempt(revision);
        show(first.snapshot);
        if (first.outcome === 'saved') return;
        const retry = await attempt(first.snapshot.revision);
        show(retry.snapshot);
        if (retry.outcome !== 'saved') {
          throw new Error('terminal settings changed while saving');
        }
      });
    }

    function patch(value: TerminalSettingsPatch) {
      return write((baseRevision) => terminal().settings.update({ ...value, baseRevision }));
    }

    async function refreshSchemes() {
      const schemes = mergeSchemes(await terminal().colorSchemes.list());
      page.update((d) => { d.schemes = schemes; });
    }

    return {
      async onLoad() {
        // A single-page app opened on its own; the bar has nothing to go home to.
        void page.navigationBar.update({ homeButton: 'hidden' });
        if (!lx.supports('control.terminal')) {
          page.update((d) => { d.status = 'unavailable'; });
          return;
        }
        const api = terminal();
        api.settings.onChange(show, { signal: page.signal });
        try {
          const onWindows = lx.supports('control.terminal.conpty');
          const [snapshot, schemes, fonts, inlineImages] = await Promise.all([
            api.settings.get(),
            api.colorSchemes.list(),
            api.fonts.list(),
            onWindows ? api.conpty.status() : Promise.resolve(null),
          ]);
          page.update((d) => {
            d.snapshot = snapshot;
            d.schemes = mergeSchemes(schemes);
            d.fonts = fontFamilies(fonts, snapshot.effective.font.family);
            d.inlineImages = inlineImages && inlineImagesOf(inlineImages);
            // The terminal has two hosts, and this app's runtime has no `lx.device` to ask.
            d.optionKey = !onWindows;
            d.status = 'ready';
          });
        } catch (error) {
          console.warn('terminal settings failed to load', error);
          page.update((d) => { d.status = 'unavailable'; });
        }
      },
      async onUnload() {
        download?.cancel();
        download = null;
      },
      actions: {
        /** Uses `name` for the appearance the product is in now; a packaged scheme is imported first. */
        /** Sets the scheme for one appearance slot; the other slot keeps its own. */
        async setScheme({ name, slot }: { name: string; slot: 'light' | 'dark' }): Promise<void> {
          const entry = page.data.schemes.find((scheme) => scheme.name === name);
          if (!entry) throw new Error(`no color scheme named ${name}`);
          if (!entry.installed) {
            await terminal().colorSchemes.import({ text: JSON.stringify(entry.scheme), name, overwrite: true });
            page.update((d) => {
              const listed = d.schemes.find((scheme) => scheme.name === name);
              if (listed) listed.installed = true;
            });
          }
          await write((baseRevision) => terminal().settings.update({ theme: { [slot]: name }, baseRevision }));
        },
        async setReadable({ enabled }: { enabled: boolean }): Promise<void> {
          await patch({ theme: { minimumContrast: enabled ? READABLE_CONTRAST : 1 } });
        },
        async setFont(font: Partial<Omit<TerminalFontSettings, 'family'>> & { family?: string }): Promise<void> {
          const { family, ...rest } = font;
          await patch({ font: family === undefined ? rest : { ...rest, family: [family] } });
        },
        async setOptionAsAlt({ enabled }: { enabled: boolean }): Promise<void> {
          await patch({ keyboard: { optionAsAlt: enabled } });
        },
        async setCursor(cursor: NonNullable<TerminalSettingsPatch['cursor']>): Promise<void> {
          await patch({ cursor });
        },
        async setScrollback({ lines }: { lines: number }): Promise<void> {
          await patch({ scrollback: { lines } });
        },
        async setCopyOnSelect({ enabled }: { enabled: boolean }): Promise<void> {
          await patch({ selection: { copyOnSelect: enabled } });
        },
        async setRestoreTabs({ enabled }: { enabled: boolean }): Promise<void> {
          await patch({ startup: { restoreTabs: enabled } });
        },
        async setNotifications(notifications: NonNullable<TerminalSettingsPatch['notifications']>): Promise<void> {
          await patch({ notifications });
        },
        async resetAll(): Promise<void> {
          await write((baseRevision) => terminal().settings.reset({ baseRevision }));
        },
        /** Picks a scheme file and imports it; the new scheme joins the list, chosen or not. */
        async importScheme(): Promise<ImportOutcome> {
          const picked = await terminal().colorSchemes.importFile();
          if (picked.status === 'canceled') return { status: 'canceled' };
          await refreshSchemes();
          return { status: 'imported', name: picked.scheme.scheme.name || picked.scheme.name };
        },
        /** Turning it on downloads and installs Microsoft's runtime first, if it is not installed yet. */
        async setInlineImages({ enabled }: { enabled: boolean }): Promise<void> {
          const api = terminal().conpty;
          if (!enabled) {
            download?.cancel();
            download = null;
            const status = await api.setEnabled({ enabled: false });
            page.update((d) => { d.inlineImages = inlineImagesOf(status); d.inlineImagesProgress = null; });
            return;
          }
          const current = await api.status();
          if (current.installed) {
            const status = await api.setEnabled({ enabled: true });
            page.update((d) => { d.inlineImages = inlineImagesOf(status); });
            return;
          }
          const task = lx.network.download(String(current.package.url));
          download = task;
          try {
            for await (const progress of task) {
              page.update((d) => { d.inlineImagesProgress = progress; });
            }
            const status = await api.install({ path: (await task.result).path });
            page.update((d) => { d.inlineImages = inlineImagesOf(status); });
          } finally {
            if (download === task) download = null;
            page.update((d) => { d.inlineImagesProgress = null; });
          }
        },
      },
    };
  },
});
