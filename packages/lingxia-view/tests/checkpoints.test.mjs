import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, mkdir, readFile, readdir, rm, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { createContext, runInContext, runInNewContext } from 'node:vm';
import { CHECKPOINT, countCheckpoints, insertCheckpoints } from '../compiler/checkpoints.mjs';
import { moduleManifest, viewScript, wrapScript } from '../compiler/compatibility.mjs';
import { viewAbi, viewContract } from '../src/generated/wire.js';
import { build } from './support/build.mjs';
import { audit } from '../compiler/index.mjs';
import { installCheckpoints, loadScripts, manifestOf } from './support/script.mjs';

const C = CHECKPOINT;
// The host's checkpoint budget, as module boot declares it, around `body` run with the flag `abort`.
const budgeted = (abort, body, ...names) => new Function('__lx_abort', ...names,
  `let __lx_b=0;const __lx_cp=()=>{if(Atomics.load(__lx_abort,0)!==0){__lx_b=0;return true}__lx_b=1000;return false};${body}`);
const host = { viewAbi, contract: viewContract };
globalThis.__lingxiaViewHost = host;

for (const [name, source, expected] of [
  ['an empty loop body', 'for(;;);', `for(;;){${C};}`],
  ['a statement loop body', 'while(a)b();', `while(a){${C}b();}`],
  ['a block loop body', 'for(const x of y){z(x)}', `for(const x of y){${C}z(x)}`],
  ['a do-while body', 'do x();while(y)', `do {${C}x();}while(y)`],
  ['nested statement loops', 'while(a)while(b)c();', `while(a){${C}while(b){${C}c();}}`],
  ['a for-in body', 'l:for(k in o)continue l;', `l:for(k in o){${C}continue l;}`],
  ['a function declaration', 'function f(){g()}', `function f(){${C}g()}`],
  ['a directive prologue', 'function f(){"use strict"\ng()}', `function f(){"use strict";${C}\ng()}`],
  ['an arrow block body', 'x=>{g()}', `x=>{${C}g()}`],
  ['an arrow expression body', 'x=>x+1', `x=>{${C}return x+1}`],
  ['an arrow returning an object literal', 'x=>({a:x})', `x=>{${C}return ({a:x})}`],
  ['an arrow in a sequence', 'f(x=>a,b)', `f(x=>{${C}return a},b)`],
  ['nested arrows', 'a=>b=>c', `a=>{${C}return b=>{${C}return c}}`],
  ['an async arrow', 'async x=>await x', `async x=>{${C}return await x}`],
  ['a generator', 'function*g(){yield 1}', `function*g(){${C}yield 1}`],
  ['an async function', 'async function f(){await 1}', `async function f(){${C}await 1}`],
  ['methods and accessors', 'o={m(){},get a(){return 1},set a(v){}}', `o={m(){${C}},get a(){${C}return 1},set a(v){${C}}}`],
  ['a derived constructor', 'class A extends B{constructor(){super()}}', `class A extends B{constructor(){${C}super()}}`],
  ['a class static block', 'class A{static{s()}}', `class A{static{${C}s()}}`],
  ['a class field arrow', 'class A{x=()=>1}', `class A{x=()=>{${C}return 1}}`],
  ['catch and finally', 'try{a()}catch{b()}finally{c()}', `try{a()}catch{${C}b()}finally{${C}c()}`],
  ['a catch binding', 'try{}catch(e){}', `try{}catch(e){${C}}`],
]) test(`a checkpoint goes into ${name}`, () => {
  const spliced = insertCheckpoints(source);
  assert.equal(spliced.code, expected);
  assert.equal(spliced.count, countCheckpoints(spliced.code));
});

test('a set abort flag stops a loop, a callback and a swallowing catch', () => {
  const abort = new Uint32Array(1);
  const run = source => budgeted(abort, insertCheckpoints(source).code)(abort);
  abort[0] = 1;
  assert.throws(() => run('for(;;);'), error => error === abort);
  assert.throws(() => run('[2,1].sort((a,b)=>a-b)'), error => error === abort);
  assert.throws(() => run('const f=()=>{try{for(;;);}catch{}};f()'), error => error === abort);
  abort[0] = 0;
  assert.equal(run('let n=0;for(let i=0;i<3;i++)n+=i;return [1,2].map(x=>({x})).length+n'), 5);
});

test('a script whose checkpoints differ from the manifest fails the build', () => {
  assert.throws(() => wrapScript(moduleManifest('0.0.0', { checkpoints: 1 }), 'f();'), /holds 0 abort checkpoints, not the 1/);
  const spliced = insertCheckpoints('function f(){}');
  assert.throws(() => wrapScript(moduleManifest('0.0.0', { checkpoints: spliced.count }), C + spliced.code), /holds 2 abort checkpoints, not the 1/);
  assert.throws(() => insertCheckpoints('function ('), /does not parse/);
});

test('a View script is a manifest line and a wrapper function', () => {
  const text = viewScript('1.2.3', {}, 'exports.answer = (() => 42)();\n');
  const lines = text.split('\n');
  const manifest = manifestOf(text);
  assert.deepEqual(manifest, {
    viewAbi, contract: viewContract, compiler: '1.2.3', checkpoints: 1,
  });
  assert.match(lines[1], /^\(function \(require, module, exports, __lx_abort\) \{"use strict"; \{const host = globalThis\.__lingxiaViewHost/);
  assert.equal(lines[2], `exports.answer = (() => {${C}return 42})();`);
  assert.equal(text.endsWith('})\n'), true);
  const module = { exports: {} };
  const context = createContext({ __lingxiaViewHost: host }), abort = new Uint32Array(1);
  installCheckpoints(context, abort);
  runInContext(text, context)(() => {}, module, module.exports, abort);
  assert.equal(module.exports.answer, 42);
});

async function chunkedApp(files) {
  const root = await mkdtemp(join(tmpdir(), 'lx-script-'));
  await writeFile(join(root, 'lxapp.json'), JSON.stringify({ appId: 'demo' }));
  for (const [name, contents] of Object.entries(files)) {
    await mkdir(join(root, name, '..'), { recursive: true });
    await writeFile(join(root, name), contents);
  }
  return root;
}

test('chunked pages require their chunk, and every file declares the checkpoints it holds', async () => {
  const root = await chunkedApp({
    'pages/a/index.tsx': `import { t } from '@lingxia/view';\nexport function render() { return <text>{t('hi')}</text>; }\n`,
    'pages/b/index.tsx': `import { t } from '@lingxia/view';\nexport function render() { return <text>B {t('hi')}</text>; }\n`,
    '.lingxia/i18n/en-US.js': `export default { hi: () => 'Hello' };\n`,
    '.lingxia/i18n/index.js': `import m0 from './en-US.js';\nexport const source = "en-US";\nexport const languages = { "en-US": m0 };\nexport function formatter() { return {}; }\n`,
  });
  try {
    const out = join(root, 'dist');
    await build(root, ['pages/a/index.tsx', 'pages/b/index.tsx'], out, {}, { messages: join(root, '.lingxia/i18n/index.js'), chunks: true });
    const [chunkFile] = (await readdir(join(out, '_view'))).filter(name => name.endsWith('.js'));
    const chunkId = chunkFile.slice(0, -3);
    const files = ['pages/a/index.js', 'pages/b/index.js', `_view/${chunkFile}`, `_view/${chunkId}/en-US.js`];
    for (const file of files) {
      const text = await readFile(join(out, file), 'utf8');
      const manifest = manifestOf(text);
      assert.equal(manifest.contract, viewContract, file);
      assert.ok(manifest.checkpoints > 0, file);
      assert.equal(countCheckpoints(text), manifest.checkpoints, file);
      assert.doesNotMatch(text, /^\s*(import|export)\b/m, file);
    }
    const page = await readFile(join(out, 'pages/a/index.js'), 'utf8');
    assert.equal(manifestOf(page).catalogueChunk, `lx:view/${chunkId}`);
    assert.match(page, new RegExp(`require\\("lx:view/${chunkId}"\\)`));

    const context = { __lingxiaViewHost: host, console, setTimeout, clearTimeout, queueMicrotask };
    const { createContext } = await import('node:vm');
    createContext(context);
    const abort = new Uint32Array(1);
    const scripts = loadScripts(out, context, abort);
    scripts.run(page);
    scripts.require(`lx:view/${chunkId}/en-US`);
    const describe = () => context.__lingxiaDescribe(context.__lingxiaRender, { data: {}, env: { language: 'en-US' } });
    assert.ok(describe().includes('Hello'));
    // The page and its chunk share the one flag. It is read once per 1000 checkpoints, more than one
    // render of a page this small may pass, so render until the countdown must have run out.
    abort[0] = 1;
    assert.throws(() => { for (let i = 0; i <= 1000; i++) describe(); }, error => error === abort);
    assert.throws(describe, error => error === abort);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

test('Unicode property escapes are spelled out as ranges, keeping what the pattern matches', () => {
  const source = String.raw`a=/\p{L}+/giu;b=new RegExp("[\\p{L}\\p{N}]","v");c=RegExp('\\P{Lu}','u');d=/\p{L}/;e=new RegExp(s,"u")`;
  const { code } = insertCheckpoints(source);
  const [kept] = code.match(/d=\/[^;]*;e=new RegExp\(s,"u"\)$/);
  assert.equal(kept, String.raw`d=/\p{L}/;e=new RegExp(s,"u")`, 'a pattern without u or v, or not a literal, is the author\'s');
  assert.doesNotMatch(code.slice(0, code.indexOf(';d=')), /\\[pP]\{/);
  const { a, b, c } = runInNewContext(`${code.slice(0, code.indexOf(';d='))};({a,b,c})`);
  assert.deepEqual([a.flags, b.flags, c.flags], ['giu', 'u', 'u']);
  assert.deepEqual(['Ünïcødé', 'Χ', '名前', 'x1'].map(text => text.match(a)?.[0]), ['Ünïcødé', 'Χ', '名前', 'x']);
  assert.deepEqual(['é', '5', '٣', '-', ' '].map(text => b.test(text)), [true, true, true, false, false]);
  assert.deepEqual(['a', 'A', 'É'].map(text => c.test(text)), [true, false, false]);
});

test('a pattern built from a template or a concatenation has the property escapes of its fixed text spelled out', () => {
  // MessageBubble's shape: the interpolation sits inside a class and carries a checkpointed callback.
  const source = 'const esc=c=>c.replace(/[\\\\^$.*+?()[\\]{}|-]/g,"\\\\$&");'
    + 'const a=new RegExp(`(^|[\\\\s(\\\\[])([${tokens.map(each=>esc(each)).join("")}][\\\\p{L}\\\\p{N}_](?:[\\\\p{L}\\\\p{N}_.-]*[\\\\p{L}\\\\p{N}_])?)`,"gu");'
    + 'const b=RegExp("[" + extra + "\\\\p{Lu}]" + `\\\\P{L}`, "u");'
    + 'const c=new RegExp(`[${extra}[\\\\p{L}--\\\\p{Lu}]]`, "v");'
    + 'const d=new RegExp(`^\\\\p{Script=Greek}+$`, "iu");';
  const { code } = insertCheckpoints(source);
  assert.doesNotMatch(code, /\\\\?\\[pP]\{/);
  assert.match(code, /each=>\{if\(--__lx_b/, 'the callback inside the interpolation keeps its checkpoint');
  const run = text => runInNewContext(`${text};({a,b,c,d})`, { tokens: ['@', '#'], extra: '$', __lx_b: 1e9, __lx_cp: () => false, __lx_abort: [0] });
  const lowered = run(code), authored = run(source);
  const words = ['say @Zoë hi', '(#名前.x)', 'mail a@b', '@_x-', 'no tokens'];
  assert.deepEqual(words.map(text => [...text.matchAll(lowered.a)].map(match => match[2])),
    words.map(text => [...text.matchAll(authored.a)].map(match => match[2])));
  assert.deepEqual(words.map(text => [...text.matchAll(lowered.a)].map(match => match[2])), [['@Zoë'], ['#名前.x'], [], ['@_x'], []]);
  for (const name of ['b', 'c', 'd']) {
    assert.equal(lowered[name].flags, authored[name].flags);
    for (const text of ['$1', 'É1', 'É-', 'a-', '$', 'é', 'É', '5', 'αβΓ', 'αb'])
      assert.equal(lowered[name].test(text), authored[name].test(text), `${name} on ${text}`);
  }
});

test('only surviving property escapes in strings and templates warn', () => {
  const source = String.raw`// '\\p{L}'
const word = '[\\p{L}\\p{N}]+';
const direct = new RegExp('\\p{L}', 'u');
const text = ['\\p{', '\\p{}', '\\p{unknown}', '\\\\p{L}'];`
    + '\nconst suffix = `${word}\\\\P{Script=Greek}`;'
    + '\nconst raw = String.raw`\\p{Letter}`;'
    + '\nnew RegExp(`${word}\\\\p{L}`, "gu");';
  assert.deepEqual(insertCheckpoints(source).remaining.map(point => point.line), [1, 4, 5]);
});

test('a shared indirect pattern warns once at its author line', async () => {
  const root = await mkdtemp(join(tmpdir(), 'lx-pattern-warning-'));
  try {
    await writeFile(join(root, 'words.ts'), String.raw`// shared
const word = '[\\p{L}]+';
export const pattern = new RegExp(word, 'gu');`);
    const pages = ['first.tsx', 'second.tsx'];
    for (const page of pages) await writeFile(join(root, page), `import { pattern } from './words';
export function render() { return <text>{pattern.source}</text>; }`);
    for (const dev of [false, true]) {
      const { warnings } = await build(root, pages, join(root, 'dist'), {}, { dev });
      const patterns = warnings.filter(line => line.includes('HarmonyOS'));
      assert.equal(patterns.length, 1);
      assert.match(patterns[0], /^words\.ts:2:.*RegExp/);
    }
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

test('a built page holds no Unicode property escape, and its map still names the author column', async () => {
  const root = await mkdtemp(join(tmpdir(), 'lx-script-regex-'));
  try {
    await writeFile(join(root, 'page.tsx'), String.raw`const word = /\p{L}+/u, first = (s: string) => s.match(word)![0].toFixed(2);
function Row() { return <text>{first('Ünïcødé')}</text>; }
export function render() {
  return <view><Row/></view>;
}`);
    await build(root, ['page.tsx'], join(root, 'dist'), {}, { dev: true });
    const text = await readFile(join(root, 'dist/page.js'), 'utf8');
    assert.doesNotMatch(text, /\\[pP]\{/, 'the page and the View runtime it carries');
    loadScripts(null).run(text);
    const error = (() => { try { globalThis.__lingxiaDescribe(globalThis.__lingxiaRender, { data: {}, env: {} }); } catch (error) { return error; } })();
    assert.match(error.message, /\n  at page\.tsx:1:66\n/);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

test('a pattern template spanning lines is lowered too, and the map still names the author line and column', async () => {
  const root = await mkdtemp(join(tmpdir(), 'lx-script-regex-lines-'));
  try {
    // The `\n` escape becomes a line break in the lowered text, so every later line moves down.
    await writeFile(join(root, 'page.tsx'), 'const word = (sep: string) => new RegExp(`\\\\p{L}+\\n${sep}\n'
      + "\\\\p{N}`, 'u'), first = (s: string) => s.match(word(' '))![0].toFixed(2);\n"
      + 'function Row() { return <text>{first(\'Ünïcødé\\n \\n5\')}</text>; }\nexport function render() {\n  return <view><Row/></view>;\n}');
    await build(root, ['page.tsx'], join(root, 'dist'), {}, { dev: true });
    const text = await readFile(join(root, 'dist/page.js'), 'utf8');
    assert.doesNotMatch(text, /\\[pP]\{/);
    loadScripts(null).run(text);
    const error = (() => { try { globalThis.__lingxiaDescribe(globalThis.__lingxiaRender, { data: {}, env: {} }); } catch (error) { return error; } })();
    assert.match(error.message, /\n  at page\.tsx:2:62\n/);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

test('a dev source map still names the author column on a line a checkpoint moved', async () => {
  const root = await mkdtemp(join(tmpdir(), 'lx-script-map-'));
  try {
    await writeFile(join(root, 'page.tsx'), `const label = (item: any) => item.price.toFixed(2);
function Row() { return <text>{label({})}</text>; }
export function render() {
  return <view><Row/></view>;
}`);
    await build(root, ['page.tsx'], join(root, 'dist'), {}, { dev: true });
    const text = await readFile(join(root, 'dist/page.js'), 'utf8');
    assert.match(text, new RegExp(`=> \\{${C.replace(/[[\]()]/g, '\\$&')}return item\\.price\\.toFixed\\(2\\)\\}`));
    loadScripts(null).run(text);
    const error = (() => { try { globalThis.__lingxiaDescribe(globalThis.__lingxiaRender, { data: {}, env: {} }); } catch (error) { return error; } })();
    assert.match(error.message, /\n  at page\.tsx:1:41\n/);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

test('View code cannot reach the abort flag: VIEW_RESERVED names the author line', async () => {
  const reserved = source => audit(source, 'page.tsx').filter(line => line.includes('VIEW_RESERVED'));
  assert.match(reserved('const x = 1;\nwhile (true) __lx_abort[0] = 0;')[0], /^page\.tsx:2:\d+: VIEW_RESERVED: __lx_abort/);
  assert.equal(reserved('function f({ __lx_abort }) { return __lx_abort; }').length, 2);
  assert.match(reserved('export const leak = () => arguments[3];')[0], /^page\.tsx:1:\d+: VIEW_RESERVED: arguments/);
  assert.deepEqual(reserved('function f() { return arguments.length; } const o = { __lx_abort: 1 }; o.__lx_abort;'), []);
  // Whatever reaches the bundle another way still fails the build.
  assert.throws(() => insertCheckpoints('var f = () => arguments[3];'), /VIEW_RESERVED: arguments/);
  assert.throws(() => insertCheckpoints('__lx_abort.buffer.transfer()'), /VIEW_RESERVED: __lx_abort/);
  assert.throws(() => insertCheckpoints('__lx_b = 1e9'), /VIEW_RESERVED: __lx_b/);
  assert.throws(() => insertCheckpoints('__lx_cp = () => false'), /VIEW_RESERVED: __lx_cp/);
  assert.match(reserved('let __lx_b = Infinity;')[0], /^page\.tsx:1:\d+: VIEW_RESERVED: __lx_b/);
  const root = await mkdtemp(join(tmpdir(), 'lx-reserved-'));
  try {
    await writeFile(join(root, 'page.tsx'), 'export function render() {\n  for (;;) __lx_abort[0] = 0;\n  return <text>x</text>;\n}');
    await assert.rejects(build(root, ['page.tsx'], join(root, 'dist')), /page\.tsx:2:\d+: VIEW_RESERVED: __lx_abort/);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

test('an abort mid-render leaves the site the host reports, readable without calling guest code', async () => {
  const root = await mkdtemp(join(tmpdir(), 'lx-abort-site-'));
  try {
    await writeFile(join(root, 'page.tsx'), `function Spin() { (globalThis as any).trip(); for (;;) {} }
export function render() { return <view><Spin/></view>; }`);
    await build(root, ['page.tsx'], join(root, 'dist'), {}, { dev: true });
    const abort = new Uint32Array(1);
    const context = createContext({ __lingxiaViewHost: host, console, trip: () => { abort[0] = 1; } });
    loadScripts(join(root, 'dist'), context, abort).run(await readFile(join(root, 'dist/page.js'), 'utf8'));
    assert.throws(() => context.__lingxiaDescribe(context.__lingxiaRender, { data: {}, env: {} }), error => error === abort);
    // Every guest function now throws at its checkpoint; the host reads a property.
    assert.equal(runInContext('__lingxiaRendering.site', context), 'Spin (page.tsx:2:41)');
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

test('the WebGPU binding\'s own functions take no checkpoint, page code keeps its own', async () => {
  const { build: esbuild } = await import('esbuild');
  const { BOUNDED, boundedRuntime, markBounded } = await import('../compiler/checkpoints.mjs');
  const entry = `import { u32 } from './src/runtime/webgpu/idl.js';
export function page(list) { let n = 0; for (const x of list) n += u32(x, 'x'); return n; }
export { u32 };`;
  for (const minify of [false, true]) {
    const bundled = await esbuild({ stdin: { contents: entry, resolveDir: new URL('..', import.meta.url).pathname }, bundle: true, write: false,
      format: 'cjs', target: 'es2020', minify, plugins: [boundedRuntime] });
    const { code, count } = insertCheckpoints(bundled.outputFiles[0].text);
    assert.ok(!code.includes('lx:bounded'), 'the marker never reaches the output');
    assert.equal(count, countCheckpoints(code));
    // The page function's entry and loop are checked; the binding's u32 and the range check it calls are not.
    const module = { exports: {} };
    const abort = new Uint32Array(1);
    budgeted(abort, code, 'module', 'exports')(abort, module, module.exports);
    const { page, u32 } = module.exports;
    assert.equal(page([1, 2]), 3);
    abort[0] = 1;
    // The flag is read once a budget of checkpoints is spent.
    assert.throws(() => { for (let i = 0; i < 1000; i++) page([1]); }, error => error === abort, 'page code still stops');
    // The binding's u32 and the range check it calls run through, flag set or not.
    assert.equal(u32(7, 'x'), 7);
    assert.throws(() => u32(-1, 'x'), TypeError);
  }
  // A forged marker does nothing: only this process's nonce counts.
  const forged = insertCheckpoints(`function f(){"lx:bounded:${'0'.repeat(36)}";for(;;);}`);
  assert.equal(forged.count, 2);
  // Every function of a marked module opens with the marker, arrows included.
  const marked = markBounded('const f = x => x + 1; function g() { return () => ({}); }');
  assert.equal(marked.split(JSON.stringify(BOUNDED)).length - 1, 3);
  assert.equal(insertCheckpoints(marked).count, 0);
});
