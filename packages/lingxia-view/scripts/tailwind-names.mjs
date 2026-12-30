// The names that already make a color class of Tailwind's, so that a theme file's own colors keep
// off them. `node scripts/tailwind-names.mjs` writes the list the CLI reads.
import { readFile, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { compileUtilities } from '../compiler/tailwind.mjs';

export const namesFile = new URL('../../../crates/lingxia-theme/src/reader/tailwind-names.json', import.meta.url);
const prefixes = ['bg', 'text', 'border', 'outline', 'ring', 'divide', 'fill', 'stroke', 'from', 'via', 'to', 'decoration', 'shadow', 'accent', 'caret', 'placeholder'];

/** `names`: a name to its class. `shades`: what stands before `-50` to `-950`, to its prefix. */
export async function tailwindNames() {
  const require = createRequire(import.meta.url);
  const dir = require.resolve('tailwindcss/package.json').replace('package.json', '');
  const { __unstable__loadDesignSystem: load } = await import(pathToFileURL(`${dir}dist/lib.mjs`));
  const system = await load(`${await readFile(`${dir}theme.css`, 'utf8')}@tailwind utilities;`, { base: dir });
  const found = new Set(system.getClassList().flatMap(([name]) => prefixes
    .filter(prefix => name.startsWith(`${prefix}-`)).map(prefix => name.slice(prefix.length + 1)))
    .filter(name => /^[a-z][a-z0-9]*(-[a-z0-9]+)*$/.test(name)));
  const classes = name => prefixes.map(prefix => `${prefix}-${name}`);
  const taken = new Set((await compileUtilities(new Set([...found].flatMap(classes)))).map(rule => rule.name));
  const names = {}, shades = {};
  for (const name of [...found].sort()) {
    const utility = classes(name).find(each => taken.has(each));
    if (!utility) continue;
    const shade = name.match(/^(.+)-(?:50|[1-9]00|950)$/);
    if (shade) shades[shade[1]] ??= utility.slice(0, -name.length - 1);
    else names[name] = utility;
  }
  return { names, shades };
}

if (process.argv[1] === fileURLToPath(import.meta.url)) await writeFile(namesFile, `${JSON.stringify(await tailwindNames(), null, 1)}\n`);
