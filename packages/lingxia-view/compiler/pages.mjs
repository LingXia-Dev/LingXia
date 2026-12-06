import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';

const VIEW_FILES = ['index.tsx', 'index.jsx', 'index.html'];

/**
 * An lxapp's pages as the runtime lists them, entry first: every directory under `pages/` with an
 * `index.tsx` (or `.jsx`, `.html`) is a page named by the directory. `lingxia check` reports a bad
 * layout; this only reads it.
 * @returns {{ name: string, path: string }[]}
 */
export function lxappPages(root) {
  const pages = [];
  const walk = dir => {
    for (const name of readdirSync(join(root, dir)).sort()) {
      if (name.startsWith('.') || name === 'node_modules' || !statSync(join(root, dir, name)).isDirectory()) continue;
      const relative = `${dir}/${name}`;
      if (VIEW_FILES.some(file => existsSync(join(root, relative, file)))) pages.push({ name, path: `${relative}/index` });
      else walk(relative);
    }
  };
  if (existsSync(join(root, 'pages'))) walk('pages');
  pages.sort((a, b) => (a.path < b.path ? -1 : a.path > b.path ? 1 : 0));
  const manifestFile = ['lxapp.json', 'lxplugin.json'].map(file => join(root, file)).find(existsSync);
  const manifest = manifestFile ? JSON.parse(readFileSync(manifestFile, 'utf8')) : {};
  const named = name => pages.some(page => page.name === name);
  const tab = manifest.tabBar?.items?.[0]?.page;
  const entry = manifest.entry ?? (named(tab) ? tab : named('home') ? 'home' : undefined);
  const at = pages.findIndex(page => page.name === entry);
  if (at > 0) pages.unshift(...pages.splice(at, 1));
  return pages;
}
