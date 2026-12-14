import {
  definePage,
  type,
  lx,
  type BarcodeFormat,
  type CameraOptions,
  type CompressVideoOptions,
  type CompressVideoTask,
  type MediaKind,
  type PickMediaSource,
  type PreviewMediaAdvance,
  type PreviewMediaSource,
  type VideoThumbnailOptions,
} from '@lingxia/logic';

/** Options as JSON from the View: each exclusive form kept, its `signal` dropped. */
type WithoutSignal<T> = T extends unknown ? Omit<T, 'signal'> : never;
type Mode = 'Pictures' | 'Videos' | 'ScanCode' | 'ImageInfo' | 'VideoTools' | 'SaveToAlbum';

const MODES: readonly Mode[] = ['Pictures', 'Videos', 'ScanCode', 'ImageInfo', 'VideoTools', 'SaveToAlbum'];
const isMode = (value: unknown): value is Mode => MODES.includes(value as Mode);

/** One picked item; a video also carries its display size. */
interface Picked { path: string; kind: MediaKind; width?: number; height?: number }

const fileSize = (path: string) => lx.fs.file(path).stat().then(stat => stat.size);

async function pickOne(kind: MediaKind) {
  const picked = await lx.pick.media({ limit: 1, kinds: [kind] });
  return picked.status === 'canceled' ? null : picked.files[0].path;
}

export default definePage({
  params: type<{ type?: string }>(),
  data: { mode: 'Pictures' as Mode },
  setup(page) {
    // Handles, not state: a running preview and compression, each stopped by its cancel action.
    let preview: AbortController | undefined;
    let compression: CompressVideoTask | undefined;
    const stop = () => {
      preview?.abort();
      compression?.cancel();
    };
    page.signal.addEventListener('abort', stop);

    return {
      onLoad({ type }) {
        page.set({ mode: isMode(type) ? type : 'Pictures' });
      },
      onHide: stop,
      actions: {
        /** Index of the label the person chose from an action sheet, or `null`. */
        async choose(labels: string[]) {
          const result = await lx.ui.actionSheet({ items: labels.map((label, index) => ({ id: String(index), label })) });
          return result.status === 'canceled' ? null : Number(result.id);
        },

        async pick({ kind, sources, limit, camera }: { kind: MediaKind; sources: PickMediaSource[]; limit: number; camera?: CameraOptions }) {
          // One kind from the camera alone is a capture.
          const picked = sources.length === 1 && sources[0] === 'camera'
            ? await lx.pick.capture({ ...camera, kind })
            : await lx.pick.media({ sources, kinds: [kind], limit, camera });
          if (picked.status === 'canceled') return null;
          const files = 'file' in picked ? [picked.file] : picked.files;
          return Promise.all(files.map(async ({ path, type }): Promise<Picked> => {
            if (!type.startsWith('video/')) return { path, kind: 'image' };
            const { width, height } = await lx.media.videoInfo(path);
            return { path, kind: 'video', width, height };
          }));
        },

        async preview({ sources, advance, showIndexIndicator }: { sources: PreviewMediaSource[]; advance: PreviewMediaAdvance; showIndexIndicator?: boolean }) {
          preview?.abort();
          const controller = (preview = new AbortController());
          try {
            return await lx.media.preview(sources, { advance, showIndexIndicator, signal: controller.signal }).result;
          } finally {
            if (preview === controller) preview = undefined;
          }
        },
        cancelPreview() {
          preview?.abort();
        },

        async scan({ onlyFromCamera, format }: { onlyFromCamera: boolean; format?: BarcodeFormat }) {
          const result = await lx.pick.code({ onlyFromCamera, formats: format ? [format] : undefined });
          return result.status === 'canceled' ? null : { value: result.value, format: result.format };
        },

        async imageInfo() {
          const path = await pickOne('image');
          if (!path) return null;
          const [info, size] = await Promise.all([lx.media.imageInfo(path), fileSize(path)]);
          return { ...info, path, size };
        },
        async compressImage({ path, quality, maxWidth, maxHeight }: { path: string; quality: number; maxWidth?: number; maxHeight?: number }) {
          const result = await lx.media.compressImage(path, { quality, maxWidth, maxHeight });
          const [info, size] = await Promise.all([lx.media.imageInfo(result.path), fileSize(result.path)]);
          return { ...info, path: result.path, size };
        },

        async videoInfo() {
          const path = await pickOne('video');
          return path ? lx.media.videoInfo(path) : null;
        },
        videoThumbnail({ path, options }: { path: string; options: VideoThumbnailOptions }) {
          return lx.media.videoThumbnail(path, options);
        },
        /** Yields the percentage done, then returns the compressed video. */
        // A View payload is JSON: the stream's own cancel stands in for a signal.
        async *compressVideo({ path, options }: { path: string; options: WithoutSignal<CompressVideoOptions> }) {
          compression?.cancel();
          const task = lx.media.compressVideo(path, options);
          compression = task;
          try {
            for await (const { fraction = 0 } of task) yield Math.round(fraction * 100);
            return await task.result;
          } finally {
            if (compression === task) compression = undefined;
          }
        },
        cancelCompression() {
          compression?.cancel();
        },

        async saveCapture(kind: MediaKind) {
          const result = await lx.pick.capture(kind === 'video' ? { kind, maxDurationMs: 60_000 } : { kind });
          if (result.status === 'canceled') return;
          await lx.media.saveToLibrary(result.file.path);
          lx.ui.toast(lx.app.t(kind === 'video' ? 'media.videoSaved' : 'media.imageSaved'), { tone: 'success' });
        },
      },
    };
  },
});
