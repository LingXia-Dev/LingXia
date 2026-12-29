import { existsSync, readdirSync, readFileSync, statSync, join } from './host.mjs';

// The same rule as the CLI's; both are tested against one case table.
const VIEW_FILES = ['index.tsx', 'index.jsx', 'index.html'];
const PAGE_FILES = ['index.ts'];
const validName = name => /^[A-Za-z0-9_][A-Za-z0-9_-]*$/.test(name);
const isDir = path => statSync(path).isDirectory();
const listed = dir => readdirSync(dir).filter(name => !name.startsWith('.') && name !== 'node_modules' && isDir(join(dir, name))).sort();

/**
 * An lxapp's pages as the runtime lists them, entry first: every directory under `pages/` with an
 * `index.tsx` (or `.jsx`, `.html`) is a page named by the directory. Throws what `lingxia check` reports.
 * @returns {{ name: string, path: string }[]}
 */
export function lxappPages(root, manifestName = ['lxapp.json', 'lxplugin.json'].find(name => existsSync(join(root, name))) ?? 'lxapp.json') {
  const manifest = JSON.parse(readFileSync(join(root, manifestName), 'utf8'));
  return discover(root, manifest, manifestName);
}

export function discover(root, manifest, manifestName) {
  if ('pages' in manifest)
    throw Error(`${manifestName} pages: remove it; every directory under pages/ with an index.tsx or index.html is a page, named by the directory`);
  const pages = [];
  const nested = (page, dir) => {
    for (const name of listed(join(root, dir))) {
      const relative = `${dir}/${name}`;
      if (PAGE_FILES.some(file => existsSync(join(root, relative, file))) && VIEW_FILES.some(file => existsSync(join(root, relative, file))))
        throw Error(`${relative} looks like a page inside the page ${page}; move it beside it, or remove ${page}/${VIEW_FILES.find(file => existsSync(join(root, page, file)))} so ${page} only groups`);
      nested(page, relative);
    }
  };
  const walk = dir => {
    for (const name of listed(join(root, dir))) {
      const relative = `${dir}/${name}`;
      if (VIEW_FILES.some(file => existsSync(join(root, relative, file)))) {
        if (!validName(name)) throw Error(`${relative}: a page is named by its directory, which must use letters, numbers, '_' or '-'`);
        nested(relative, relative);
        pages.push({ name, path: `${relative}/index` });
      } else if (existsSync(join(root, relative, 'index.ts'))) {
        throw Error(`${relative}: index.ts is a page's Logic, but the page has no index.tsx or index.html`);
      } else walk(relative);
    }
  };
  if (existsSync(join(root, 'pages'))) walk('pages');
  pages.sort((a, b) => (a.path < b.path ? -1 : a.path > b.path ? 1 : 0));
  pages.forEach((page, index) => {
    const other = pages.slice(0, index).find(other => other.name.toLowerCase() === page.name.toLowerCase());
    if (other) throw Error(`${other.path.replace(/\/index$/, '')} and ${page.path.replace(/\/index$/, '')} are both named ${JSON.stringify(page.name)}: a page is named by its directory, so rename one`);
  });
  if (!pages.length) {
    if (manifestName === 'lxapp.json') throw Error(`${manifestName}: no pages; add pages/<name>/index.tsx (or index.html)`);
    return pages;
  }
  const entry = entryName(manifest, pages, manifestName);
  const at = pages.findIndex(page => page.name === entry);
  if (at > 0) pages.unshift(...pages.splice(at, 1));
  return pages;
}

function entryName(manifest, pages, manifestName) {
  const named = name => pages.some(page => page.name === name);
  if ('entry' in manifest) {
    if (typeof manifest.entry !== 'string') throw Error(`${manifestName} entry: expected a page name`);
    if (!named(manifest.entry)) throw Error(`${manifestName} entry: ${JSON.stringify(manifest.entry)} is not a page (no pages/**/${manifest.entry}/index.tsx)`);
    return manifest.entry;
  }
  // A tab some forms hide cannot be where every form starts.
  const tab = (manifest.tabBar?.items ?? []).find(item => !item.showOn)?.page;
  if (named(tab)) return tab;
  if (named('home')) return 'home';
  if (pages.length <= 1) return undefined;
  const or = manifestName === 'lxapp.json' ? 'or give it a tabBar, or a page named home' : 'or name a page home';
  throw Error(`${manifestName}: name the first page with "entry" (${or})`);
}
