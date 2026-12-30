import { inlineKind } from '../schema/helpers.ts';
import type { Inline, InlineRun } from '../schema/types.ts';
import { headOfBytes, utf8Bytes, wholeAt } from './wholeText.ts';

/** One `<text>` or text field holds 64 KiB of UTF-8, and one `<text>` 256 runs; both with room to spare. */
export const TEXT_BYTES = 60_000;
const TEXT_RUNS = 240;

/** Whether `text` may be over what one field or `<text>` holds; most text is told short by its length alone. */
export const isOverText = (text: string): boolean => text.length * 3 > TEXT_BYTES && utf8Bytes(text) > TEXT_BYTES;

/** Where to cut `text` so that at most `limit` bytes stay before: after a line, else a sentence, else a word. */
function cutAt(text: string, limit: number): number {
  let bytes = 0;
  let end = 0;
  for (; end < text.length; end++) {
    const code = text.charCodeAt(end);
    bytes += code < 0x80 ? 1 : code < 0x800 ? 2 : code >= 0xd800 && code < 0xe000 ? 2 : 3;
    if (bytes > limit) break;
  }
  if (end === text.length) return end;
  const floor = end >> 1;
  for (const stops of ['\n', '.!?。！？', ' ,;，；、']) {
    for (let at = end; at > floor; at--) if (stops.includes(text[at - 1])) return at;
  }
  return Math.max(1, wholeAt(text, end));
}

/** `text` in pieces of at most `limit` bytes. */
export function textPieces(text: string, limit = TEXT_BYTES): string[] {
  const pieces: string[] = [];
  for (let rest = text; ; ) {
    const at = rest.length * 3 > limit ? cutAt(rest, limit) : rest.length;
    pieces.push(rest.slice(0, at));
    if (at === rest.length) return pieces;
    rest = rest.slice(at);
  }
}

const sizeOf = (item: Inline): number => {
  const kind = inlineKind(item);
  if (kind === 'text') return utf8Bytes((item as InlineRun).text);
  return utf8Bytes(String((item as { math?: string; fallback?: string }).math ?? (item as { fallback?: string }).fallback ?? '')) + 1;
};

/** `text` cut to what one `<text>` holds, for a line nobody reads to the end of. */
export const lineOf = (text: string): string => headOfBytes(text, TEXT_BYTES);

const piecesCache = new WeakMap<readonly Inline[], readonly (readonly Inline[])[]>();

/** `runs` in pieces of at most `limit` bytes, by default what one `<text>` holds; the runs themselves when one holds them all. */
export function runPieces<T extends Inline>(runs: readonly T[], limit = TEXT_BYTES): readonly (readonly T[])[] {
  if (runs.length <= TEXT_RUNS) {
    let length = 0;
    for (const item of runs) length += inlineKind(item) === 'text' ? (item as InlineRun).text.length : 1_000;
    if (length * 3 <= limit) return [runs];
  }
  const hit = limit === TEXT_BYTES ? (piecesCache.get(runs) as readonly (readonly T[])[] | undefined) : undefined;
  if (hit) return hit;
  const pieces: T[][] = [[]];
  let bytes = 0;
  const add = (item: T, size: number) => {
    const last = pieces[pieces.length - 1];
    if (last.length > 0 && (last.length >= TEXT_RUNS || bytes + size > limit)) {
      pieces.push([item]);
      bytes = size;
    } else {
      last.push(item);
      bytes += size;
    }
  };
  for (const item of runs) {
    const size = sizeOf(item);
    if (size <= limit || inlineKind(item) !== 'text') add(item, size);
    else for (const text of textPieces((item as InlineRun).text, limit)) add({ ...item, text }, utf8Bytes(text));
  }
  if (limit === TEXT_BYTES) piecesCache.set(runs, pieces);
  return pieces;
}
