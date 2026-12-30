// Shared per-lxapp View chunk and per-language catalogue emission (`lx:view/<id>`).
import { build, createHash, existsSync, mkdir, readFile, dirname, join, relative, resolve } from './host.mjs';
import { moduleManifest, viewScript, wrapScript, PREFIX_LINES } from './compatibility.mjs';
import { boundedRuntime, insertCheckpoints, patternSites, BOUNDED } from './checkpoints.mjs';
import { authored, namedSources, packageOf, sourceLabel, viewPackage } from './packages.mjs';
import { parseSource, scriptModule, scriptLoader } from './source.mjs';

// The View modules a page may import by name. Each resolves to the compiler's own copy (or the
// shared chunk), so a node one makes is a node the others accept.
export const viewImport = /^@lingxia\/view(?:\/jsx(?:-dev)?-runtime)?$/;
export const viewModule = (publicEntry, path) => path === '@lingxia/view' ? publicEntry : join(dirname(publicEntry), `${path.slice('@lingxia/view/'.length)}.js`);

/** A module of re-exports and types only: a copy per page holds no state of its own. */
function pureReexports(path, contents) {
  const file = parseSource(path, contents);
  return file.body.every(node =>
    node.type === 'ExportAllDeclaration' ||
    (node.type === 'ExportNamedDeclaration' && !node.declaration && (Boolean(node.source) || node.exportKind === 'type' || node.specifiers.every(s => s.exportKind === 'type'))) ||
    (node.type === 'ExportNamedDeclaration' && Boolean(node.declaration) && (node.declaration.type === 'TSInterfaceDeclaration' || node.declaration.type === 'TSTypeAliasDeclaration')) ||
    (node.type === 'ImportDeclaration' && (node.importKind === 'type' || (node.specifiers.length > 0 && node.specifiers.every(s => s.importKind === 'type')))) ||
    node.type === 'TSInterfaceDeclaration' ||
    node.type === 'TSTypeAliasDeclaration');
}

// esbuild's load paths and metafile paths can differ in drive-letter case on Windows.
const pathKey = path => process.platform === 'win32' ? path.toLowerCase() : path;

/** Each metafile input's imports, keyed and listed by `pathKey` of the absolute path. */
function importGraph(root, metafile) {
  const graph = new Map();
  for (const [rel, input] of Object.entries(metafile?.inputs ?? {})) {
    graph.set(pathKey(resolve(root, rel)), (input.imports ?? []).filter(i => !i.external).map(i => pathKey(resolve(root, i.path))));
  }
  return graph;
}

/**
 * Discovers package modules imported by pages that belong in the shared chunk:
 * `@liulidesign/*` modules used by any page, any other package module used by 2+ pages, and every
 * package module those import, so no stateful module is bundled both in the chunk and in a page.
 */
export async function discoverSharedPackages(root, pages, {
  tsconfig,
  runtimeRoot,
  publicEntry,
  jsx,
  compiledMessages,
  scanFiles = null,
}) {
  const entryPoints = pages.map(page => resolve(root, page));
  if (!entryPoints.length) return [];
  const i18nDir = compiledMessages && dirname(compiledMessages).toLowerCase();
  // `@lingxia/view` resolves to the compiler's own runtime, which is never a shared package module.
  const viewEntry = {
    name: 'lingxia-chunk-scan',
    setup(builder) {
      builder.onResolve({ filter: viewImport }, ({ path }) => ({ path: viewModule(publicEntry, path) }));
      builder.onLoad({ filter: /\.css$/ }, () => ({ contents: '', loader: 'js' }));
    },
  };
  let scan;
  try {
    scan = await build({
      entryPoints,
      bundle: true,
      write: false,
      metafile: true,
      format: 'esm',
      target: 'es2020',
      jsxFactory: 'h',
      jsxFragment: 'Fragment',
      inject: [jsx],
      outdir: join(root, '.lingxia', '_chunk-scan'),
      absWorkingDir: root,
      logLevel: 'silent',
      tsconfigRaw: tsconfig,
      plugins: [viewEntry],
    });
  } catch {
    // The page build reports what does not compile; meanwhile nothing is shared.
    return [];
  }
  if (scanFiles) {
    for (const rel of Object.keys(scan.metafile?.inputs ?? {})) {
      if (rel !== '<stdin>') scanFiles.add(resolve(root, rel));
    }
  }
  // CommonJS stays per page: a proxy cannot give its named imports esbuild's interop.
  const commonjs = new Set(Object.entries(scan.metafile?.inputs ?? {})
    .filter(([, input]) => input.format === 'cjs').map(([rel]) => resolve(root, rel)));
  const eligible = abs => {
    const lower = abs.toLowerCase();
    return scriptModule.test(abs) && !commonjs.has(abs) && !lower.startsWith(runtimeRoot)
      && !(i18nDir && lower.startsWith(i18nDir)) && !authored(root, abs);
  };
  const counts = new Map();
  for (const out of Object.values(scan.metafile?.outputs ?? {})) {
    for (const rel of new Set(Object.keys(out.inputs ?? {}))) {
      const abs = resolve(root, rel);
      if (eligible(abs)) counts.set(abs, (counts.get(abs) ?? 0) + 1);
    }
  }
  const barrels = new Map();
  const barrel = async abs => {
    if (!barrels.has(abs)) {
      let pure = true;
      try { pure = pureReexports(abs, await readFile(abs, 'utf8')); } catch {}
      barrels.set(abs, pure);
    }
    return barrels.get(abs);
  };
  // Pure barrels stay per page, so a page proxies and styles only the leaves it imports.
  const graph = importGraph(root, scan.metafile);
  const realPath = new Map(Object.keys(scan.metafile?.inputs ?? {}).map(rel => [pathKey(resolve(root, rel)), resolve(root, rel)]));
  const selected = new Set();
  const stack = [];
  for (const [abs, count] of counts) {
    if (packageOf(abs)?.name?.startsWith('@liulidesign/') || count >= 2) stack.push(abs);
  }
  const visited = new Set();
  while (stack.length) {
    const abs = stack.pop();
    if (visited.has(abs) || !eligible(abs)) continue;
    visited.add(abs);
    // Only what some page bundles can be bundled twice; the chunk build pulls in the rest itself.
    if (counts.has(abs) && !(await barrel(abs))) selected.add(abs);
    for (const next of graph.get(pathKey(abs)) ?? []) stack.push(realPath.get(next) ?? next);
  }
  if (!selected.size) return [];

  // Bundled, so `export *` inside a selected module lists the names it re-exports.
  let exportScan;
  try {
    exportScan = await build({
      entryPoints: [...selected],
      bundle: true,
      splitting: true,
      write: false,
      metafile: true,
      format: 'esm',
      target: 'es2020',
      jsxFactory: 'h',
      jsxFragment: 'Fragment',
      inject: [jsx],
      outdir: join(root, '.lingxia', '_chunk-exports'),
      absWorkingDir: root,
      logLevel: 'silent',
      tsconfigRaw: tsconfig,
      plugins: [viewEntry],
    });
  } catch {
    return [];
  }
  const byEntry = new Map();
  for (const out of Object.values(exportScan.metafile?.outputs ?? {})) {
    if (!out.entryPoint) continue;
    const exports = (out.exports ?? []).filter(name => name && name !== '__esModule');
    if (exports.length) byEntry.set(resolve(root, out.entryPoint), exports);
  }
  return [...selected]
    .filter(abs => byEntry.has(abs))
    .sort()
    .map((abs, idx) => ({ abs, idx, exports: byEntry.get(abs) }));
}

/**
 * Emits the shared View framework chunk (`_view/<id>.js`) and per-language catalogue modules
 * (`_view/<id>/<tag>.js`) when the compiled i18n module is present. `closure(abs)` lists what a
 * page proxying shared module `abs` takes on: each chunk module it reaches, with the classes,
 * source file, problems and package that bundling the module into the page would have added.
 */
export async function buildSharedChunk(root, output, {
  version,
  dev,
  sdk,
  appColors,
  tsconfig,
  runtime,
  publicEntry,
  host,
  jsx,
  runtimeRoot,
  compiledMessages,
  sharedPackages,
  analyze,
  writeAtomic,
  shimDir,
}) {
  const modules = new Map();

  const pkgExports = sharedPackages
    .map(({ abs, idx }) => `export * as __lxPkg_${idx} from ${JSON.stringify(abs)};`)
    .join('\n');

  const sdkModule = 'lx:sdk-view/1';
  const chunkEntry = sdk ? `export * from "${sdkModule}";\n${pkgExports}` : [
    `export * from ${JSON.stringify(publicEntry)};`,
    `export * from ${JSON.stringify(host)};`,
    `export { configureClasses, configureFonts, configureI18n, configureRelease, configureSourceMap, enableHotSwap, registerCatalogues, registerLanguageCatalogue } from ${JSON.stringify(runtime)};`,
    `export { h, __lxFn, __lxIn, __lxOut } from ${JSON.stringify(jsx)};`,
    `export { jsx, jsxs } from ${JSON.stringify(viewModule(publicEntry, '@lingxia/view/jsx-runtime'))};`,
    `export { jsxDEV } from ${JSON.stringify(viewModule(publicEntry, '@lingxia/view/jsx-dev-runtime'))};`,
    pkgExports,
  ].join('\n');

  const bundled = await build({
    stdin: { contents: chunkEntry, resolveDir: root },
    bundle: true,
    write: false,
    metafile: true,
    format: 'cjs',
    target: 'es2020',
    minify: !dev,
    jsxFactory: 'h',
    jsxFragment: 'Fragment',
    inject: [jsx],
    ...(sdk ? { external: [sdkModule] } : {}),
    logLevel: 'silent',
    tsconfigRaw: tsconfig,
    absWorkingDir: root,
    ...(dev ? { sourcemap: 'external', outfile: join(root, 'chunk.js') } : {}),
    plugins: [boundedRuntime, {
      name: 'lingxia-view-chunk',
      setup(builder) {
        builder.onResolve({ filter: viewImport }, ({ path }) => sdk ? { path: sdkModule, external: true } : { path: viewModule(publicEntry, path) });
        builder.onLoad({ filter: /\.css$/ }, () => ({ contents: '', loader: 'js' }));
        builder.onLoad({ filter: /\.json$/ }, async ({ path }) => {
          const names = new Set();
          const walk = value => {
            if (typeof value === 'string') { for (const name of value.split(/\s+/)) if (name) names.add(name); }
            else if (value && typeof value === 'object') Object.values(value).forEach(walk);
          };
          try { walk(JSON.parse(await readFile(path, 'utf8'))); } catch {}
          modules.set(pathKey(path), { names, file: null, problems: [], owner: null });
          return undefined;
        });
        builder.onLoad({ filter: scriptModule }, async ({ path }) => {
          // Only the SDK linker understands this virtual import. Keep the
          // published JSX entry usable by ordinary Node consumers.
          if (sdk && pathKey(path) === pathKey(jsx)) {
            return { contents: `export { h, Fragment, __lxFn, __lxIn, __lxOut } from "${sdkModule}";`, loader: 'js' };
          }
          if (path.toLowerCase().startsWith(runtimeRoot)) return;
          const contents = await readFile(path, 'utf8');
          const owner = authored(root, path) ? null : packageOf(path);
          // Plain JavaScript from a package not written for the View (three.js) bundles as it is,
          // as it does in a page of its own (D10): its DOM references are behind its own guards.
          if (owner && !viewPackage(owner.dir) && /\.[cm]?js$/.test(path) && !contents.includes('@lingxia/view')) {
            modules.set(pathKey(path), { names: new Set(), file: null, problems: [], owner });
            return undefined;
          }
          const loader = scriptLoader(path);
          const label = relative(root, path).split('\\').join('/');
          const analyzed = analyze(path, contents, label, sourceLabel(root, path), loader, dev, appColors);
          modules.set(pathKey(path), { names: analyzed.names, file: analyzed.file, problems: analyzed.problems, owner });
          return { contents: analyzed.annotated, loader, resolveDir: dirname(path) };
        });
      },
    }],
  });

  const graph = importGraph(root, bundled.metafile);
  const closures = new Map();
  const closure = abs => {
    abs = pathKey(abs);
    if (closures.has(abs)) return closures.get(abs);
    const reached = [], seen = new Set(), stack = [abs];
    while (stack.length) {
      const path = stack.pop();
      if (seen.has(path)) continue;
      seen.add(path);
      const record = modules.get(path);
      if (record) reached.push({ path, ...record });
      stack.push(...(graph.get(path) ?? []));
    }
    closures.set(abs, reached);
    return reached;
  };

  const rawBody = bundled.outputFiles.find(file => !file.path.endsWith('.map')).text.replace(/\n\/\/# sourceMappingURL=.*\n?$/, '\n');
  // The bounded directive is random per compiler process and stripped from the output: hash without it.
  const contentHash = createHash('sha256').update(rawBody.replaceAll(BOUNDED, '')).digest('hex').slice(0, 12);
  const chunkId = dev ? 'dev' : contentHash;
  // Deterministic content hash keeps untouched sibling pages valid across single-page dev swaps.
  const chunkBuildId = dev ? contentHash : undefined;
  const specifier = `lx:view/${chunkId}`;

  const writtenOutputs = {};
  const viewDir = join(output, '_view');
  await mkdir(viewDir, { recursive: true });
  const chunkOut = join(viewDir, `${chunkId}.js`);
  const spliced = insertCheckpoints(rawBody);
  let body = spliced.code, map;
  if (dev) {
    const { sources, mappings } = JSON.parse(bundled.outputFiles.find(file => file.path.endsWith('.map')).text);
    map = { ...namedSources(root, runtimeRoot, sources), mappings };
    const shifted = { ...map, mappings: spliced.remap(mappings, PREFIX_LINES) };
    body += `module.exports.configureSourceMap(${JSON.stringify(shifted)}, ${JSON.stringify(specifier)});\n`;
  }
  const patterns = patternSites(spliced.remaining, map, [...modules.values()].map(m => m.file), specifier);
  const chunkContent = wrapScript(moduleManifest(version, { chunkBuildId, checkpoints: spliced.count }), body);
  writtenOutputs[`_view/${chunkId}.js`] = chunkContent;
  const existingChunk = existsSync(chunkOut) ? await readFile(chunkOut, 'utf8').catch(() => null) : null;
  // A dev chunk that moved invalidates every page built against the one it replaces.
  const replacedBuildId = dev && existingChunk && existingChunk !== chunkContent
    ? (/"chunkBuildId":"([^"]+)"/.exec(existingChunk.split('\n', 1)[0])?.[1] ?? null)
    : null;
  if (existingChunk !== chunkContent) {
    await writeAtomic(chunkOut, chunkContent);
  }

  // Collect chunk inputs for the dev inputs record (`"lx:view"`).
  const chunkInputs = new Set();
  for (const relPath of Object.keys(bundled.metafile?.inputs ?? {})) {
    if (relPath === '<stdin>' || relPath.split(/[\\/]/).includes('node_modules')) continue;
    chunkInputs.add(relPath.split('\\').join('/'));
  }

  // Emit per-language catalogue modules `_view/<chunkId>/<tag>.js` when i18n is present.
  let catalogueChunk, catalogueSource, catalogueLanguages = [];
  if (compiledMessages) {
    catalogueChunk = specifier;
    const i18nDir = dirname(compiledMessages);
    const indexSrc = await readFile(compiledMessages, 'utf8');
    chunkInputs.add(relative(root, compiledMessages).split('\\').join('/'));
    const sourceMatch = indexSrc.match(/export\s+const\s+source\s*=\s*("[^"]+"|'[^']+')/);
    if (!sourceMatch) throw Error(`${relative(root, compiledMessages)}: no \`export const source\`; rebuild the lxapp's i18n`);
    const sourceTag = JSON.parse(sourceMatch[1].replace(/^'|'$/g, '"'));
    catalogueSource = sourceTag;
    const langImports = [...indexSrc.matchAll(/import\s+\w+\s+from\s+['"]\.\/([^'"]+)\.js['"]\s*;/g)]
      .map(m => m[1]);
    catalogueLanguages = langImports.filter(tag => existsSync(join(i18nDir, `${tag}.js`)));
    // Keep only the formatter helper (strip other languages' imports and the combined `languages` map).
    const formatterSrc = indexSrc
      .replace(/^\s*import\s+\w+\s+from\s+['"]\.\/[^'"]+['"]\s*;\s*$/gm, '')
      .replace(/^\s*export\s+const\s+languages\s*=\s*\{[^}]*\}\s*;\s*$/gm, '');
    const langOutDir = join(viewDir, chunkId);
    await mkdir(langOutDir, { recursive: true });
    for (const tag of catalogueLanguages) {
      const langFile = join(i18nDir, `${tag}.js`);
      chunkInputs.add(relative(root, langFile).split('\\').join('/'));
      // The declared order goes along, so a language resolves as it does with every catalogue loaded.
      const langBundle = await build({
        stdin: {
          contents: `import __lxMessages from ${JSON.stringify(langFile)};\n${formatterSrc}\nglobalThis.__lingxiaRegisterCatalogue(${JSON.stringify(tag)}, __lxMessages, formatter, ${JSON.stringify(sourceTag)}, ${JSON.stringify(catalogueLanguages)});\n`,
          resolveDir: i18nDir,
        },
        bundle: true,
        write: false,
        format: 'cjs',
        target: 'es2020',
        charset: 'utf8',
        minify: !dev,
        logLevel: 'silent',
      });
      const langScript = viewScript(version, dev ? { chunkBuildId } : {}, langBundle.outputFiles[0].text);
      writtenOutputs[`_view/${chunkId}/${tag}.js`] = langScript;
      await writeAtomic(join(langOutDir, `${tag}.js`), langScript);
    }
  }

  // One shim per mode beside the inputs record, so a dev session and a build never share one.
  await mkdir(shimDir, { recursive: true });
  const jsxShim = join(shimDir, dev ? '_view-jsx-dev.js' : '_view-jsx-build.js');
  await writeAtomic(jsxShim, `export { h, Fragment, __lxFn, __lxIn, __lxOut } from ${JSON.stringify(specifier)};\n`);

  const sharedByPath = new Map(sharedPackages.map(entry => [entry.abs.toLowerCase(), entry]));

  return {
    patterns,
    chunkId,
    specifier,
    chunkBuildId,
    replacedBuildId,
    catalogueChunk,
    catalogueSource,
    catalogueLanguages,
    jsxShim,
    sharedByPath,
    closure,
    chunkInputs: [...chunkInputs],
    writtenOutputs,
  };
}

const VALID_ID = /^[A-Za-z_$][A-Za-z0-9_$]*$/;

/** Generates a tiny ES module proxy that re-exports a shared package module from the View chunk,
 *  using alias bindings so reserved-word exports (e.g. `switch`) remain valid ESM. */
export function packageProxySource(specifier, entry) {
  const ns = `__lxPkg_${entry.idx}`;
  const lines = [`import { ${ns} } from ${JSON.stringify(specifier)};`];
  const named = entry.exports.filter(name => name !== 'default');
  named.forEach((name, i) => {
    const local = `__lxE_${i}`;
    const exportName = VALID_ID.test(name) ? name : JSON.stringify(name);
    lines.push(`const ${local} = ${ns}[${JSON.stringify(name)}]; export { ${local} as ${exportName} };`);
  });
  if (entry.exports.includes('default')) {
    lines.push(`export default ${ns}.default;`);
  }
  return lines.join('\n') + '\n';
}
