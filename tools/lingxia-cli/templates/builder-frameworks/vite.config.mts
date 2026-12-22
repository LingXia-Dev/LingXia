import fs from 'node:fs';
import path from 'node:path';
import { defineConfig } from 'vite';
__PLUGIN_IMPORT__

const projectRoot = __PROJECT_ROOT_JSON__;
const buildDir = __BUILD_DIR_JSON__;
const inputEntries = __INPUT_ENTRIES_JSON__;

const findLingxiaWorkspaceRoot = (startDir) => {
  let current = path.resolve(startDir);
  while (true) {
    const candidate = path.join(current, 'packages', 'lingxia-webview', 'package.json');
    if (fs.existsSync(candidate)) return current;
    const parent = path.dirname(current);
    if (parent === current) return null;
    current = parent;
  }
};

const lingxiaWorkspaceRoot = findLingxiaWorkspaceRoot(projectRoot);

const resolveWorkspaceSourceEntry = (packageName, sourceEntry) => {
  if (lingxiaWorkspaceRoot) {
    const packageScopeParts = packageName.split('/');
    const packageLeaf = packageScopeParts[packageScopeParts.length - 1];
    const workspaceDir = path.join(lingxiaWorkspaceRoot, 'packages', packageLeaf);
    const workspaceEntry = path.join(workspaceDir, sourceEntry);
    if (fs.existsSync(workspaceEntry)) return workspaceEntry;
  }
  const packageDir = path.resolve(projectRoot, 'node_modules', ...packageName.split('/'));
  const entryPath = path.join(packageDir, sourceEntry);
  return fs.existsSync(entryPath) ? entryPath : null;
};

const normalizeModuleId = (id) => id.split('?')[0].replaceAll('\\', '/');

const manualChunks = (rawId) => {
  const id = normalizeModuleId(rawId);
  if (id.includes('/node_modules/react/') || id.includes('/node_modules/react-dom/') || id.includes('/node_modules/scheduler/')) return 'react-runtime';
  if (id.includes('/@lingxia/webview/') || id.includes('/packages/lingxia-webview/')) return 'lingxia-webview';
  return undefined;
};

__MAYBE_CONFIG_IMPORT__

const viewConfig = projectConfig.view ?? {};
const hasViewPlugins = Object.hasOwn(viewConfig, 'plugins');
const expectedViewConfig = __VIEW_CONFIG_JSON__;
// Rust selects the HTML pipeline before Vite evaluates this config.
if ((hasViewPlugins || expectedViewConfig.plugins) &&
    ((viewConfig.target ?? null) !== expectedViewConfig.target || hasViewPlugins !== expectedViewConfig.plugins)) {
  throw new Error('lxapp.config.ts view.target and view.plugins must be statically resolvable when using View plugins');
}
if (hasViewPlugins && !Array.isArray(viewConfig.plugins)) {
  throw new Error('lxapp.config.ts view.plugins must be an array of Vite plugins');
}
const css = typeof viewConfig.cssConfig === 'function' ? await viewConfig.cssConfig(buildDir) : undefined;
const buildTarget =
  typeof viewConfig.target === 'string' && viewConfig.target.length > 0
    ? viewConfig.target
    : 'esnext';

const workspaceAliasEntries = [
  ['@lingxia/webview', resolveWorkspaceSourceEntry('@lingxia/webview', 'src/index.ts')],
  ['@lingxia/webview/bridge', resolveWorkspaceSourceEntry('@lingxia/webview', 'src/bridge/index.ts')],
  ['@lingxia/webview/bridge/invocation', resolveWorkspaceSourceEntry('@lingxia/webview', 'src/bridge/invocation.ts')],
  ['@lingxia/webview/react', resolveWorkspaceSourceEntry('@lingxia/webview', 'src/react/index.ts')],
  ['@lingxia/webview/react/entry', resolveWorkspaceSourceEntry('@lingxia/webview', 'src/react/entry.tsx')],
];
// Exact matches: a string alias would also rewrite subpaths such as `@lingxia/webview/tailwind.css`.
const workspaceAliases = workspaceAliasEntries
  .filter(([, replacement]) => typeof replacement === 'string')
  .map(([find, replacement]) => ({ find: new RegExp(`^${find.replace(/[/.]/g, '\\$&')}$`), replacement }));
const workspaceAliasMap = new Map(
  workspaceAliasEntries.filter(([, replacement]) => typeof replacement === 'string')
);

const lingxiaWorkspaceResolver = {
  name: 'lingxia-workspace-resolver',
  enforce: 'pre',
  resolveId(source) {
    return workspaceAliasMap.get(source) ?? null;
  },
};

// Mocks never ship: a View module outside `mocks/` may not import from it.
const mocksDir = path.join(path.resolve(projectRoot), 'mocks') + path.sep;
const inMocks = (file) => path.resolve(file.split('?')[0]).startsWith(mocksDir);
const lingxiaMocksGuard = {
  name: 'lingxia-mocks-guard',
  enforce: 'pre',
  async resolveId(source, importer, options) {
    if (!importer || inMocks(importer)) return null;
    const resolved = await this.resolve(source, importer, { ...options, skipSelf: true });
    if (!resolved || resolved.external || !inMocks(resolved.id)) return resolved;
    const relative = (file) => path.relative(projectRoot, file.split('?')[0]).replaceAll('\\', '/');
    this.error(
      `View build failed: ${relative(importer)} imports from mocks/ (${relative(resolved.id)}). ` +
        'Product code never imports mocks; the app calls fetch and mocks/index.ts answers it in dev.',
    );
  },
};

// Dev sessions: the source files each page entry bundles, so the watcher can rebuild one page.
const pageInputsRecord = __PAGE_INPUTS_RECORD_JSON__;
const lingxiaPageInputs = {
  name: 'lingxia-page-inputs',
  generateBundle(_, bundle) {
    if (!pageInputsRecord) return;
    const chunks = new Map(
      Object.values(bundle)
        .filter((output) => output.type === 'chunk')
        .map((chunk) => [chunk.fileName, chunk]),
    );
    const record = {};
    for (const entry of chunks.values()) {
      if (!entry.isEntry) continue;
      const files = new Set();
      const seen = new Set();
      const pending = [entry];
      while (pending.length > 0) {
        const chunk = pending.pop();
        if (seen.has(chunk.fileName)) continue;
        seen.add(chunk.fileName);
        for (const id of Object.keys(chunk.modules)) {
          const file = id.split('?')[0];
          if (!file.startsWith('\0') && path.isAbsolute(file)) files.add(path.resolve(file));
        }
        for (const next of [...chunk.imports, ...chunk.dynamicImports]) {
          const imported = chunks.get(next);
          if (imported) pending.push(imported);
        }
      }
      record[entry.name] = [...files].sort();
    }
    fs.writeFileSync(pageInputsRecord, JSON.stringify(record));
  },
};

const alias = [
  { find: /^@\//, replacement: `${projectRoot}/` },
  { find: /^@lingxia\/native$/, replacement: path.resolve(projectRoot, '.lingxia/native.view.ts') },
  { find: /^\/public\//, replacement: `${path.resolve(projectRoot, 'public')}/` },
  ...workspaceAliases,
  ...Object.entries(projectConfig.alias ?? {})
    .map(([find, replacement]) => {
      if (typeof replacement !== 'string') return null;
      if (find === '@') {
        const normalized = replacement.endsWith('/') ? replacement : `${replacement}/`;
        return { find: /^@\//, replacement: path.resolve(projectRoot, normalized) };
      }
      return { find, replacement: path.resolve(projectRoot, replacement) };
    })
    .filter(Boolean),
];

export default defineConfig({
  root: buildDir,
  base: __VITE_BASE_JSON__,
  logLevel: 'warn',
  plugins: [
    lingxiaWorkspaceResolver,
    lingxiaMocksGuard,
    ...frameworkPlugins,
    ...(viewConfig.plugins ?? []),
    lingxiaPageInputs,
  ],
  css,
  resolve: { alias, dedupe: ['react', 'react-dom'] },
  build: {
    target: buildTarget,
    ...(viewConfig.cssTarget ? { cssTarget: viewConfig.cssTarget } : {}),
    outDir: path.join(buildDir, 'dist'),
    emptyOutDir: true,
    sourcemap: __SOURCEMAP__,
    minify: __MINIFY__,
    cssMinify: __CSS_MINIFY__,
    modulePreload: true,
    rollupOptions: {
      input: inputEntries,
      output: {
        entryFileNames: 'pages/[name]/[name].js',
        chunkFileNames: 'assets/[name]-[hash].js',
        assetFileNames: 'assets/[name]-[hash][extname]',
        manualChunks,
      },
    },
  },
});
