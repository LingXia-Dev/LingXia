import { lx } from '@lingxia/logic';
import { type Clip, parseClip } from '../edit/clipboard.ts';
import { LIMITS } from '../schema/defaults.ts';
import type { PickedImage } from '../schema/types.ts';
import { report } from './report.ts';
import { parseShapes } from './shapes.ts';
import type { PickedFile } from './types.ts';

declare const crypto: { readonly subtle: { digest(algorithm: string, data: Uint8Array): Promise<ArrayBuffer> } };

type Path = Parameters<typeof lx.fs.file>[0];

/** What every app that opens the file can show; another kind is written as JPEG. */
const PORTABLE: ReadonlySet<string> = new Set(['image/png', 'image/jpeg', 'image/gif', 'image/webp']);
/** A photo as a camera takes it would fill the drawing's room for pictures by itself. */
const MOST_BYTES = 1_500_000;
const LONGEST = 1_920;
/** All the pictures a drawing may hold, and its elements. */
const MOST_DRAWING = 2 * LIMITS.pictureBytes;
/** The canvas shows nothing beyond this. */
const MOST_SIDE = 4_096;
const MOST_PIXELS = 12 * 1024 * 1024;

const isPicture = ({ type }: PickedFile) => type.startsWith('image/') || type === '' || type === 'application/octet-stream';

/** Reads a picture file into what a drawing keeps, for `sketch().image` or `pickImage`; a large one is made smaller. Rejects on what is no picture. */
export async function readImage(file: PickedFile): Promise<PickedImage> {
  const name = file.name ?? 'The file';
  if (!isPicture(file)) throw new Error(`${name} is ${file.type}, not a picture.`);
  if (file.type === 'image/svg+xml') throw new Error(`${name} is an SVG, which the board cannot show: use PNG, JPEG, WebP or GIF.`);
  let info = await lx.media.imageInfo(file.path);
  const { width, height } = info;
  if (file.size > MOST_BYTES || !PORTABLE.has(info.type) || Math.max(width, height) > MOST_SIDE || width * height > MOST_PIXELS) {
    // The words in a long screenshot would no longer be legible at the size of a photo.
    const most = Math.max(width, height) > 2 * Math.min(width, height) ? MOST_SIDE : LONGEST;
    const { path } = await lx.media.compressImage(file.path, { maxWidth: most, maxHeight: most });
    info = await lx.media.imageInfo(path);
    return stored(path, info);
  }
  return stored(file.path, info);
}

async function stored(path: Path, { width, height, type }: { readonly width: number; readonly height: number; readonly type: string }): Promise<PickedImage> {
  const file = lx.fs.file(path);
  const hash = new Uint8Array(await crypto.subtle.digest('SHA-1', await file.bytes()));
  return { id: [...hash].map(byte => byte.toString(16).padStart(2, '0')).join(''), mimeType: type, dataUrl: `data:${type};base64,${await file.base64()}`, width, height };
}

const MOST_NAME = 80;
/** Asks the person where a picture made on the page goes. Rejects when it could not be written. */
export const savePicture = (path: string, name: string): Promise<void> => saveFile(path, name, 'png');

/** Asks where to save words as a file, and writes it there. */
type TextFile = 'svg' | 'excalidraw' | 'excalidrawlib';

export async function saveText(text: string, name: string, extension: TextFile): Promise<void> {
  const path = `lx://usercache/huaping-export.${extension}` as const;
  await lx.fs.write(path, text);
  await saveFile(path, name, extension);
}

async function saveFile(path: string, name: string, extension: 'png' | TextFile): Promise<void> {
  const plain = name.replace(/[\\/:*?"<>|\u0000-\u001f]/g, ' ').trim().slice(0, MOST_NAME) || 'drawing';
  await lx.pick.saveFile({ suggestedName: `${plain}.${extension}`, from: path as Path, filters: [{ name: extension.length > 3 ? `.${extension}` : extension.toUpperCase(), extensions: [extension] }] });
}

/** A drawing dropped or pasted as a file, which goes in as it would from the clipboard. */
export const isDrawingFile = ({ name = '', type }: PickedFile) => /\.excalidraw$/i.test(name) || (type === 'application/json' && !/\.\w+$/.test(name));

export const isShapesFile = ({ name = '' }: PickedFile) => /\.excalidrawlib$/i.test(name);

const readShapes = async (path: string, name = 'The file') => {
  const found = parseShapes(await lx.fs.file(path as Path).text());
  if (!found) throw new Error(`${name} holds no shapes.`);
  return found;
};
export const readShapesFile = (file: PickedFile) => {
  if (file.size > MOST_DRAWING) throw new Error(`${file.name ?? 'The file'} is too large.`);
  return readShapes(file.path, file.name);
};

/** Asks for a file of shapes; null when the person chose none. */
export async function pickShapes(): Promise<ReturnType<typeof parseShapes>> {
  const picked = await lx.pick.file({ filters: [{ name: '.excalidrawlib', extensions: ['excalidrawlib'] }] });
  return picked.status === 'ok' ? readShapes(picked.file.path, picked.file.name) : null;
}

export async function readClip(file: PickedFile): Promise<Clip> {
  const clip = file.size <= MOST_DRAWING ? parseClip(await lx.fs.file(file.path as Path).text()) : null;
  if (!clip) throw new Error(`${file.name ?? 'The file'} is not a drawing with something on it.`);
  return clip;
}

export const copyPicture = (path: string): Promise<void> => lx.clipboard.write({ kind: 'image', path });

/** The words on the clipboard, or its picture where it has none; `text` is null when it could not be read. */
export async function readClipboard(): Promise<{ readonly text: string | null; readonly picture?: PickedFile }> {
  try {
    const answer = await lx.clipboard.readText();
    if (answer.status !== 'ok' || answer.text) return { text: answer.status === 'ok' ? answer.text! : '' };
    const found = await lx.clipboard.read({ kind: 'image' });
    const image = found.status === 'ok' ? found.items.find(item => item.kind === 'image') : undefined;
    if (!image) return { text: '' };
    const { size } = await lx.fs.file(image.path as Path).stat();
    return { text: '', picture: { path: image.path, type: 'image/png', size } };
  } catch (error) {
    // Refused by the system, which the board answers with what was copied on one.
    if ((error as { code?: unknown } | null)?.code !== 'E_PERMISSION_DENIED') report('the clipboard could not be read', error);
    return { text: null };
  }
}
