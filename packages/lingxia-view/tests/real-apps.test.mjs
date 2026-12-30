import test from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync, mkdtempSync, rmSync, statSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from './support/build.mjs';
import { lxappPages } from '../compiler/pages.mjs';

const packageRoot = resolve(fileURLToPath(new URL('..', import.meta.url)));
const repoRoot = resolve(packageRoot, '../..');

function extractPageTables(jsText) {
  const clsMatch = jsText.match(/\n(?:__lxView\.)?configureClasses\((.*)\);\n/);
  assert.ok(clsMatch, 'built page must emit configureClasses(...)');
  const classes = JSON.parse(clsMatch[1]);
  const fontMatch = jsText.match(/\n(?:__lxView\.)?configureFonts\((.*)\);\n/);
  const fonts = fontMatch ? JSON.parse(`[${fontMatch[1]}]`) : null;
  return { classes, fonts };
}

function discoverPages(appRoot) {
  return lxappPages(appRoot)
    .map(page => `${page.path}.tsx`)
    .filter(page => existsSync(join(appRoot, page)))
    .sort();
}

const APPS = [
  {
    name: 'showcase',
    root: join(repoRoot, 'examples/lingxia-showcase/lxapp'),
    // theme/index.css imports the tokens a `lingxia build` or `lingxia gen types` writes.
    required: ['node_modules', '.lingxia/theme/tokens.css'],
  },
  {
    name: 'gallery',
    root: join(repoRoot, 'packages/liuli/gallery'),
    // Gallery is a workspace member. npm hoists its packages to packages/node_modules.
    required: ['../../node_modules/@liulidesign/core'],
  },
];

// These builds compare class tables outside the CLI. Supply Gallery's authored
// colors and its two fill labels. The CLI separately checks the resolved theme.
function galleryLooks(root) {
  const { colors } = JSON.parse(readFileSync(join(root, 'theme.json'), 'utf8'));
  return Object.fromEntries(['light', 'dark'].map(look => {
    const palette = {};
    for (const [name, color] of Object.entries(colors)) {
      palette['app.' + name] = color[look];
      if (color.use === 'fill') palette['app.on-' + name] = look === 'light' ? '#ffffff' : '#000000';
    }
    return [look, palette];
  }));
}

async function buildApp(app, pages, chunks) {
  const outDir = mkdtempSync(join(tmpdir(), `lx-real-app-${app.name}-`));
  try {
    const looks = app.name === 'gallery' ? galleryLooks(app.root) : undefined;
    const result = await build(app.root, pages, outDir, {}, { dev: false, chunks, looks });
    const mode = chunks ? 'shared-chunk' : 'single-file';
    const uiErrors = result.warnings.filter(w => /VIEW_(?!PERF\b|INERT\b|STYLE_STATIC\b|BUDGET\b|POPOVER\b|TEXT_LITERAL\b)/.test(w));
    assert.deepEqual(uiErrors, [], `${app.name} ${mode}: unexpected VIEW_* diagnostics`);
    // Every className is followed to literals, so strictClasses would warn nowhere either.
    assert.deepEqual(result.untracedClasses, [], `${app.name} ${mode}: some className is not followed to literals`);
    const out = {};
    for (const page of pages) {
      const jsPath = join(outDir, page.replace(/\.tsx$/, '.js'));
      assert.ok(existsSync(jsPath), `${app.name} ${mode} ${page}: no output`);
      const js = readFileSync(jsPath, 'utf8');
      if (chunks) assert.match(js, /require\("lx:view\//, `${app.name} ${page}: does not require the shared chunk`);
      out[page] = extractPageTables(js);
    }
    return { tables: out, inputs: [...new Set(Object.values(result.inputs).flat())].sort() };
  } finally {
    rmSync(outDir, { recursive: true, force: true });
  }
}

// The inputs written since `since`, so a test can tell an edit made while it ran from builds that differ.
const editedSince = (root, files, since) => files.filter(file => {
  const path = resolve(root, file);
  return existsSync(path) && statSync(path).mtimeMs >= since;
});

// Invariants only, no stored answers: class forms are covered by behaviour tests elsewhere.
for (const app of APPS) {
  test(`real app ${app.name}: single-file and shared-chunk builds agree and every page has a consistent class table`, async t => {
    const missing = app.required.filter(rel => !existsSync(join(app.root, rel)));
    if (process.env.LX_REQUIRE_REAL_APPS === '1') assert.deepEqual(missing, [], app.name);
    if (missing.length) {
      t.skip(`${app.name} prerequisites missing under ${app.root}: ${missing.join(', ')}`);
      return;
    }

    const pages = discoverPages(app.root);
    assert.ok(pages.length > 0, `${app.name}: no pages discovered`);
    // The tree may be shared with someone editing it: builds an edit landed between are rerun once.
    let single, chunked;
    for (let attempt = 0; attempt < 2; attempt++) {
      const started = Date.now();
      const built = await buildApp(app, pages, false);
      single = built.tables;
      chunked = (await buildApp(app, pages, true)).tables;
      const edited = editedSince(app.root, built.inputs, started);
      if (!edited.length) break;
      t.diagnostic(`${app.name}: ${edited.join(', ')} changed while it built; building again`);
    }

    const records = new Map();
    for (const page of pages) {
      assert.deepEqual(chunked[page], single[page], `${app.name} ${page}: shared-chunk tables differ from single-file`);
      const { classes } = single[page];
      assert.ok(Array.isArray(classes) && classes.length > 0, `${app.name} ${page}: empty class table`);
      // One class compiles to one record app-wide; a difference means a page's build leaked into another's.
      const byName = Map.groupBy(classes, record => record.name);
      for (const [name, rules] of byName) {
        const seen = records.get(name);
        if (seen) assert.deepEqual(rules, seen.rules, `${app.name}: ${name} differs between ${seen.page} and ${page}`);
        else records.set(name, { rules, page });
      }
    }
  });
}
