import { lx } from '@lingxia/logic';

/** The start page's photo, an `lx://userdata` path, and the veil drawn over it. */
export interface Background {
  photo: string | null;
  veil: number;
}

export type ChooseOutcome = Background | 'canceled' | 'tooLarge' | 'unreadable';

const STORAGE_KEY = 'startPageBackground';
export const MAX_VEIL = 0.8;
const DEFAULT_VEIL = 0.35;
const MAX_EDGE = 2560;
// A picked image larger than this is refused before it is decoded.
const MAX_PIXELS = 40_000_000;
const QUALITY = 85;
const PHOTO_DIR = 'start-page';

function decode(value: unknown): Background | undefined {
  const stored = value as Partial<Background> | null;
  if (typeof stored?.veil !== 'number') return undefined;
  return { photo: typeof stored.photo === 'string' ? stored.photo : null, veil: stored.veil };
}

/** The default background keeps no key, so nothing stored outlives what it names. */
async function store(next: Background): Promise<void> {
  if (next.photo === null && next.veil === DEFAULT_VEIL) await lx.storage.delete(STORAGE_KEY);
  else await lx.storage.set(STORAGE_KEY, next as never);
}

export async function readBackground(): Promise<Background> {
  const stored = await lx.storage.get(STORAGE_KEY, { decode });
  if (!stored) return { photo: null, veil: DEFAULT_VEIL };
  // A photo removed behind the app's back is forgotten, not shown as a broken image.
  if (stored.photo && !(await lx.fs.file(stored.photo).exists().catch(() => false))) {
    const kept = { photo: null, veil: stored.veil };
    await store(kept);
    return kept;
  }
  return stored;
}

const watchers = new Set<(background: Background) => void>();

/** Saves `next`, deletes a photo it no longer names and tells every page. */
async function save(next: Background): Promise<Background> {
  const previous = await readBackground();
  await store(next);
  if (previous.photo && previous.photo !== next.photo) {
    await lx.fs.remove(previous.photo).catch((error) => console.warn('old start page photo', error));
  }
  for (const watcher of watchers) watcher(next);
  return next;
}

/** Calls back with the background now, then after each change any page makes. */
export function watchBackground(onBackground: (background: Background) => void, signal: AbortSignal): void {
  watchers.add(onBackground);
  signal.addEventListener('abort', () => watchers.delete(onBackground), { once: true });
  void readBackground().then((current) => { if (!signal.aborted) onBackground(current); });
}

export function clampVeil(veil: number): number {
  return Number.isFinite(veil) ? Math.min(Math.max(veil, 0), MAX_VEIL) : DEFAULT_VEIL;
}

export async function setVeil(veil: number): Promise<Background> {
  return save({ ...(await readBackground()), veil: clampVeil(veil) });
}

export async function clearPhoto(): Promise<Background> {
  return save({ ...(await readBackground()), photo: null });
}

/** Picks a photo, refuses one too large before decoding it, and keeps a bounded re-encoded copy. */
export async function choosePhoto(): Promise<ChooseOutcome> {
  let picked;
  try {
    picked = await lx.pick.media({ kinds: ['image'], limit: 1 });
  } catch (error) {
    if ((error as { reason?: string } | null)?.reason === 'pickerOpen') return 'canceled';
    throw error;
  }
  if (picked.status === 'canceled') return 'canceled';
  const source = picked.files[0].path;
  let compressed: string;
  try {
    const info = await lx.media.imageInfo(source);
    if (info.width * info.height > MAX_PIXELS) return 'tooLarge';
    ({ path: compressed } = await lx.media.compressImage(source, { quality: QUALITY, maxWidth: MAX_EDGE, maxHeight: MAX_EDGE }));
  } catch (error) {
    console.warn('start page photo', error);
    return 'unreadable';
  }
  const photo = `${lx.fs.userData}/${PHOTO_DIR}/${Date.now().toString(36)}.jpg`;
  await lx.fs.rename(compressed, { to: photo, overwrite: true });
  return save({ ...(await readBackground()), photo });
}
