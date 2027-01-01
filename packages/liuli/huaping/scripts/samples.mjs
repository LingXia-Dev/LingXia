/** The samples of README.md and of the pages in docs/, as one app: a sample that starts with `// <path>` is that file. */
import { readFileSync, readdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const root = new URL('..', import.meta.url);
const read = page => readFileSync(new URL(page, root), 'utf8');
// The blocks of source.md are signatures, not programs, and so are those of schema.md that name no file.
const isPage = page => page.endsWith('.md') && page !== 'docs/source.md';

export const packageFolder = fileURLToPath(root);
export const samples = ['README.md', ...readdirSync(new URL('docs', root)).map(name => `docs/${name}`).filter(isPage).sort()].flatMap(page => {
  const text = read(page);
  return [...text.matchAll(/^```(tsx?)\n([\s\S]*?)^```$/gm)].filter(([, , code]) => page !== 'docs/schema.md' || code.startsWith('// ')).map(({ index, 1: lang, 2: code }) => {
    const line = text.slice(0, index).split('\n').length;
    return { page, line, code, path: /^\/\/ (\S+\.tsx?)\n/.exec(code)?.[1] ?? `${page.replace(/\W/g, '-')}-${line}.${lang}` };
  });
});
