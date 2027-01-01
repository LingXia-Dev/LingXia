import type { Fixture } from '@lingxia/test';
import type { Point } from './board';

/** How light the page is drawn at these places, 0 to 255. */
export async function lightness(t: Fixture, places: readonly Point[]): Promise<number[]> {
  const [{ base64 }, { width: wide }] = [await t.app.view.screenshot(), await t.app.view.viewport()];
  const bytes = Uint8Array.from(atob(base64), each => each.charCodeAt(0));
  const file = new DataView(bytes.buffer);
  const parts: Uint8Array<ArrayBuffer>[] = [];
  for (let at = 8; at < bytes.length; at += 12 + file.getUint32(at)) if (String.fromCharCode(...bytes.subarray(at + 4, at + 8)) === 'IDAT') parts.push(bytes.slice(at + 8, at + 8 + file.getUint32(at)));
  const inflate = new DecompressionStream('deflate');
  const writer = inflate.writable.getWriter();
  for (const part of parts) void writer.write(part);
  void writer.close();
  const lines = new Uint8Array(await new Response(inflate.readable).arrayBuffer());
  const [width, channels] = [file.getUint32(16), bytes[25] === 6 ? 4 : 3];
  const span = width * channels;
  const rows = places.map(([, y]) => Math.round((y * width) / wide));
  // A line of a PNG says how it differs from the one above it.
  let above = new Uint8Array(span);
  const found = new Array<number>(places.length).fill(NaN);
  for (let y = 0; y <= Math.max(...rows); y++) {
    const start = y * (span + 1);
    const line = lines.slice(start + 1, start + 1 + span);
    for (let i = 0; i < span; i++) {
      const [a, b, c] = [i < channels ? 0 : line[i - channels], above[i], i < channels ? 0 : above[i - channels]];
      const p = a + b - c;
      const [pa, pb, pc] = [Math.abs(p - a), Math.abs(p - b), Math.abs(p - c)];
      line[i] += [0, a, b, (a + b) >> 1, pa <= pb && pa <= pc ? a : pb <= pc ? b : c][lines[start]];
    }
    rows.forEach((row, i) => {
      const at = Math.round((places[i][0] * width) / wide) * channels;
      if (row === y) found[i] = (line[at] + line[at + 1] + line[at + 2]) / 3;
    });
    above = line;
  }
  return found;
}
