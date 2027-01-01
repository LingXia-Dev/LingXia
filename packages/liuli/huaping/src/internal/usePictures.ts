import { type ImageBitmap, createImageBitmap, fetch, useAbortSignal, useLocal, useRef } from '@lingxia/view';
import { type Pictures, isEmbedded } from '../draw/paint';
import type { Drawing } from '../schema/types';
import { decodedPictures } from './decoded';

const none: ReadonlyMap<string, string> = new Map();
/** The embedded pictures that elements show, by file id. */
function addressesIn({ elements, files }: Drawing): ReadonlyMap<string, string> {
  if (!Object.keys(files).length) return none;
  const found = new Map<string, string>();
  for (const element of elements) {
    if (element.type !== 'image' || element.isDeleted || !element.fileId) continue;
    const address = files[element.fileId]?.dataURL;
    if (address && isEmbedded(address)) found.set(element.fileId, address);
  }
  return found;
}

/** Decodes the pictures a drawing carries in itself. `count` changes as each becomes ready, or proves unreadable. */
export function usePictures(drawing: Drawing | null): { readonly pictures: Pictures; readonly count: number; /** Whether the picture is still being decoded. */ readonly isComing: (fileId: string) => boolean } {
  const count = useLocal(0);
  const signal = useAbortSignal();
  const held = useRef<{ readonly decoded: ReturnType<typeof decodedPictures<ImageBitmap>>; seen: Drawing | null } | null>(null);
  if (!held.current) {
    let changes = 0;
    const decoded = decodedPictures<ImageBitmap>(
      async address => createImageBitmap(await (await fetch(address)).blob()),
      (image, resizeWidth) => createImageBitmap(image, { resizeWidth, resizeQuality: 'high' }),
      () => count.set(++changes),
    );
    signal.addEventListener('abort', decoded.end);
    held.current = { decoded, seen: null };
  }
  const { decoded, seen } = held.current;
  if (drawing && seen !== drawing) {
    held.current.seen = drawing;
    decoded.show(addressesIn(drawing));
  }
  return { pictures: decoded.pictures, count: count.value, isComing: decoded.isComing };
}
