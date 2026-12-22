import { readFile, writeFile } from 'node:fs/promises';
import { resolve, join } from 'node:path';
import { buildPages, lxappPages } from './compiler/index.mjs';

// Builds a Logic-free lxapp whose pages are all GPU Views; `lingxia build` covers the rest.
const args = process.argv.slice(2);
const root = resolve(args.find(arg => !arg.startsWith('--')) ?? '.');
const manifest = JSON.parse(await readFile(join(root, 'lxapp.json'), 'utf8'));
if (manifest.logic !== false) throw Error('Use lingxia build to compile pages with Logic');
const discovered = lxappPages(root);
// No shared chunk: a bare host hands the View one page's source and serves no `_view/` modules.
await buildPages(root, discovered.map(page => `${page.path}.tsx`), join(root, 'dist'), {}, { messages: null, inputsRecord: join(root, '.lingxia', 'gpu-inputs.json'), chunks: false });
const pages = discovered.map(page => ({ ...page, path: `${page.path}.js` }));
const { entry, $schema, framework, ...rest } = manifest;
await writeFile(join(root, 'dist/lxapp.json'), JSON.stringify({ ...rest, renderer: 'gpu', pages }, null, 2) + '\n');
