#!/usr/bin/env node
// Makes HuapingHand.ttf from the whole font: `node scripts/subset.mjs Xiaolai-Regular.ttf`, with `hb-subset` (HarfBuzz) installed.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

/** Release v3.126 of https://github.com/lxgw/kose-font. */
const SOURCE = 'e2f68daf0e72777a8cf58bc83de1b98634b251e537ddbfca24b0ae50d1802da2';

const range = (from, to) => Array.from({ length: to - from + 1 }, (_, i) => from + i);
/** The characters of a double-byte code whose first byte is in `leads`. */
const coded = (encoding, leads, trails) => {
  const decoder = new TextDecoder(encoding, { fatal: true });
  return leads.flatMap(lead => trails.flatMap(trail => {
    try { return [decoder.decode(Uint8Array.of(lead, trail)).codePointAt(0)]; } catch { return []; }
  }));
};

export const characters = () => new Set([
  ...range(0x20, 0x7e), ...range(0xa0, 0xff),
  ...range(0x2010, 0x203f), 0x20ac, 0x2103, ...range(0x2190, 0x2193), 0x2713, 0x2717,
  ...range(0x3000, 0x301f), ...range(0x3041, 0x30ff), ...range(0xff01, 0xff5e), 0xffe5,
  // All of GB 2312, and the 5,401 everyday characters of Big5.
  ...coded('gb18030', range(0xb0, 0xf7), range(0xa1, 0xfe)).filter(code => code < 0xe000),
  ...coded('big5', range(0xa4, 0xc6), [...range(0x40, 0x7e), ...range(0xa1, 0xfe)]).filter(code => code < 0xe000),
]);

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [source] = process.argv.slice(2);
  if (!source) throw new Error('Name the whole font: node scripts/subset.mjs Xiaolai-Regular.ttf');
  const found = createHash('sha256').update(readFileSync(source)).digest('hex');
  if (found !== SOURCE) throw new Error(`${source} is another version: ${found}`);
  const at = mkdtempSync(join(tmpdir(), 'huaping-font-'));
  try {
    const list = join(at, 'characters.txt');
    writeFileSync(list, [...characters()].sort((a, b) => a - b).map(code => code.toString(16)).join());
    execFileSync('hb-subset', [source, `--unicodes-file=${list}`, '--no-hinting', '--layout-features=kern,liga,mark', `--output-file=${fileURLToPath(new URL('../HuapingHand.ttf', import.meta.url))}`], { stdio: 'inherit' });
  } finally {
    rmSync(at, { recursive: true });
  }
}
