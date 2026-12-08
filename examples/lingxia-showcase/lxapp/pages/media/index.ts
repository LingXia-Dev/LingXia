import {
  definePage,
  type,
  lx,
  type BarcodeFormat,
  type CameraOptions,
  type CompressVideoOptions,
  type CompressVideoTask,
  type PickMediaSource,
  type PreviewMediaAdvance,
  type PreviewMediaSource,
  type VideoThumbnailOptions,
} from '@lingxia/logic';

type Mode = 'Pictures' | 'Videos' | 'ScanCode' | 'ImageInfo' | 'VideoTools' | 'SaveToAlbum';

const MODES: Record<string, Mode> = {
  pictures: 'Pictures',
  videos: 'Videos',
  scancode: 'ScanCode',
  imageinfo: 'ImageInfo',
  videotools: 'VideoTools',
  videoinfo: 'VideoTools',
  videothumbnail: 'VideoTools',
  savetoalbum: 'SaveToAlbum',
};

/** One picked item; a video also carries its display size. */
interface Picked { path: string; type: 'image' | 'video'; width?: number; height?: number }

const fileSize = (path: string) => lx.fs.file(path).stat().then(stat => stat.size);

async function pickOne(type: 'image' | 'video') {
  const picked = await lx.pick.media({ limit: 1, types: [type] });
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
        page.set({ mode: MODES[String(type ?? '').toLowerCase()] ?? 'Pictures' });
      },
      onHide: stop,
      actions: {
        /** Index of the label the person chose from an action sheet, or `null`. */
        async choose(labels: string[]) {
          const result = await lx.ui.actionSheet({ items: labels.map((label, index) => ({ id: String(index), label })) });
          return result.status === 'canceled' ? null : Number(result.id);
        },

        async pick({ type, sources, limit, camera }: { type: 'image' | 'video'; sources: PickMediaSource[]; limit: number; camera?: CameraOptions }) {
          // One kind from the camera alone is a capture.
          const picked = sources.length === 1 && sources[0] === 'camera'
            ? await lx.pick.capture({ ...camera, type })
            : await lx.pick.media({ sources, types: [type], limit, camera });
          if (picked.status === 'canceled') return null;
          const files = 'file' in picked ? [picked.file] : picked.files;
          return Promise.all(files.map(async ({ path, type }): Promise<Picked> => {
            if (!type.startsWith('video/')) return { path, type: 'image' };
            const { width, height } = await lx.media.videoInfo(path);
            return { path, type: 'video', width, height };
          }));
        },

        async preview({ sources, advance, showIndexIndicator }: { sources: PreviewMediaSource[]; advance: PreviewMediaAdvance; showIndexIndicator?: boolean }) {
          preview?.abort();
          const controller = (preview = new AbortController());
          try {
            const options = { advance, showIndexIndicator, signal: controller.signal };
            return await lx.media.preview(sources.length === 1 ? { ...sources[0], ...options } : { sources, ...options }).completed;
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
        async *compressVideo({ path, options }: { path: string; options: CompressVideoOptions }) {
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

        async saveCapture(type: 'image' | 'video') {
          const result = await lx.pick.capture(type === 'video' ? { type, maxDurationMs: 60_000 } : { type });
          if (result.status === 'canceled') return;
          await lx.media.saveToLibrary(result.file.path);
          lx.ui.toast(lx.app.t(type === 'video' ? 'media.videoSaved' : 'media.imageSaved'), { tone: 'success' });
        },
      },
    };
  },
});
