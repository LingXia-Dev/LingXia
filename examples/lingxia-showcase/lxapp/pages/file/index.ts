import { definePage, lx, type, type DownloadTask, type TransferProgress } from '@lingxia/logic';

const extension = (name: string) => {
  const file = name.split(/[?#]/)[0].split('/').pop() ?? '';
  const dot = file.lastIndexOf('.');
  return dot >= 0 ? file.slice(dot + 1).toLowerCase() : '';
};

/** A file name in user data for a fetched URL, safe for every file system. */
function savePath(url: string, type: string) {
  const name = url.split(/[?#]/)[0].split('/').pop() ?? '';
  const file = (name.includes('.') ? name : `fetched-file-${Date.now()}.${type}`)
    .replace(/[<>:"/\\|?*\x00-\x1F]/g, '-')
    .replace(/\s+/g, ' ')
    .trim();
  const root = lx.fs.userData;
  return `${root.replace(/\/+$/, '')}/${file}`;
}

export default definePage({
  params: type<{ section?: string }>(),
  data: { activeDemo: 'openFile' as 'openFile' | 'chooseFile', defaultFolder: '' },
  setup(page) {
    // The running download, for pause and resume; the stream below owns its outcome.
    let pdfTask: DownloadTask | null = null;
    return {
      onLoad({ section }) {
        page.set({ activeDemo: section === 'chooseFile' ? 'chooseFile' : 'openFile', defaultFolder: lx.fs.userData });
      },
      actions: {
        /** Download the PDF as one stream of progress, then open it; the stream returns the path. */
        async *downloadPdf(url: string): AsyncGenerator<TransferProgress, { path: string }> {
          const task = lx.network.download(url.trim());
          pdfTask = task;
          try {
            const { path } = yield* task;
            await lx.openFile(path, { viewer: 'auto' });
            return { path };
          } finally {
            if (pdfTask === task) pdfTask = null;
          }
        },
        async pausePdf() {
          await pdfTask?.pause();
        },
        async resumePdf() {
          await pdfTask?.resume();
        },
        /** The file the person chose from user data, with its extension, or `null` when they canceled. */
        async chooseFile() {
          const result = await lx.pick.file({ defaultPath: page.data.defaultFolder });
          return result.status === 'canceled' ? null : { path: result.file.path, type: extension(result.file.name) };
        },
        openFile(path: string) {
          return lx.openFile(path, { viewer: 'auto' });
        },
        /** Fetches the document into user data, yields its size, opens it and returns where it is. */
        async *openOffice({ url, type }: { url: string; type: string }) {
          const response = await fetch(url, { signal: page.signal });
          if (!response.ok) throw new Error(`Fetch failed with ${response.status}`);
          const data = await response.arrayBuffer();
          const path = savePath(response.url || url, type);
          await lx.fs.write(path, data, { overwrite: true });
          yield data.byteLength;
          await lx.openFile(path, { viewer: 'auto' });
          return path;
        },
      },
    };
  },
});
