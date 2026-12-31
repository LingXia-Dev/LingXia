#!/usr/bin/env node
// Pictures of Liuli's components with and without each typesetting item, drawn on this host with its
// own fonts, for a person to choose from: target/corpus/typesetting/index.html.
//
//   node scripts/typesetting.mjs [--item <name>] [--blind]
//   node scripts/typesetting.mjs --reveal     what the letters of the last --blind run stand for
//
// Without an item a component is as it was before it: a copy of Liuli's sources with that item taken
// out again (`without`). Each picture changes one item and has none of the others.
// `--blind` numbers the samples and letters their pictures in a random order. Everything that tells
// which is which stays beside the folder, in target/corpus/typesetting.work.
import { copyFileSync, cpSync, mkdirSync, readFileSync, readdirSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { randomInt } from 'node:crypto';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { buildPages } from '../../lingxia-view/compiler/index.mjs';

const liuli = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const repo = resolve(liuli, '../..');
const out = join(repo, 'target/corpus/typesetting');
const work = join(repo, 'target/corpus/typesetting.work');
const args = process.argv.slice(2);
const only = args.includes('--item') ? args[args.indexOf('--item') + 1] : undefined;
const isBlind = args.includes('--blind');
if (args.includes('--reveal')) {
  console.log(readFileSync(join(work, 'key.json'), 'utf8'));
  process.exit(0);
}

const replaced = (path, pairs) => {
  let text = readFileSync(path, 'utf8');
  for (const [from, to] of pairs) {
    if (!text.includes(from)) throw Error(`${path}: no ${JSON.stringify(from)} to take out; bring this script up to date`);
    text = text.replaceAll(from, to);
  }
  writeFileSync(path, text);
};
const recipes = (root, from, to) => {
  const files = ['core', 'jinshu'].flatMap(each => readdirSync(join(root, each, 'src'), { recursive: true }).filter(file => file.endsWith('.recipe.ts')).map(file => join(root, each, 'src', file)))
    .filter(file => readFileSync(file, 'utf8').includes(from));
  if (!files.length) throw Error(`no recipe has ${from}; bring this script up to date`);
  for (const file of files) replaced(file, [[from, to]]);
};
const without = {
  balance: root => recipes(root, 'text-balance', 'text-wrap'),
  pretty: root => recipes(root, 'text-pretty', 'text-wrap'),
  tracking: root => replaced(join(root, 'core/src/internal/title.ts'), [['!untightened.test(text)', 'true']]),
  headings: root => replaced(join(root, 'core/src/Markdown/Markdown.recipe.ts'), [
    ["1: 'text-title', 2: 'text-callout'", "1: 'text-title pt-1', 2: 'text-callout pt-1'"],
    ["{ 1: 'mt-2', 2: 'mt-2', 3: 'mt-0.5', 4: 'mt-0.5' }", "{ 1: '', 2: '', 3: '', 4: '' }"],
    ["{ 1: 'mt-3', 2: 'mt-3', 3: 'mt-1', 4: 'mt-1' }", "{ 1: '', 2: '', 3: '', 4: '' }"],
    ["{ sm: '-mb-0.5', md: '-mb-1' }", "{ sm: '', md: '' }"],
  ]),
};

// Each item's pictures: which of Liuli's sources, and the page's state. The first is without it.
const sources = item => [{ name: 'without', liuli: 'before' }, { name: 'with', liuli: item }];
const items = {
  autospace: { samples: ['lines', 'code', 'labels', 'prices', 'titles', 'chat'], pictures: [{ name: 'without', liuli: 'before' }, { name: 'with', liuli: 'before', state: { isSpaced: true } }] },
  balance: { samples: ['titles', 'dialog', 'headings', 'document'], pictures: sources('balance') },
  pretty: { samples: ['article', 'chat'], pictures: sources('pretty') },
  tracking: { samples: ['titles', 'dialog', 'headings', 'document'], pictures: sources('tracking'), locales: ['zh-CN', 'en'] },
  headings: { samples: ['guide', 'comment'], pictures: sources('headings') },
  streaming: { samples: ['reply'], pictures: [{ name: 'without', liuli: 'pretty' }, { name: 'with', liuli: 'pretty', state: { waits: true } }], widths: [360, 600] },
};
if (only !== undefined && !items[only]) throw Error(`--item is one of ${Object.keys(items).join(', ')}`);
const chosen = Object.entries(items).filter(([item]) => only === undefined || item === only);

for (const dir of [out, work]) {
  rmSync(dir, { recursive: true, force: true });
  mkdirSync(dir, { recursive: true });
}
const modules = new Map();
for (const name of new Set(chosen.flatMap(([, { pictures }]) => pictures.map(picture => picture.liuli)))) {
  const root = join(work, name), packages = join(root, 'node_modules/@liulidesign');
  for (const each of ['core', 'jinshu'])
    for (const part of ['src', 'messages', 'package.json', 'tokens.css', 'catalog.json']) cpSync(join(liuli, each, part), join(packages, each, part), { recursive: true });
  symlinkSync(join(repo, 'packages/node_modules/@lingxia'), join(root, 'node_modules/@lingxia'));
  for (const [item, take] of Object.entries(without)) if (item !== name) take(packages);
  writeFileSync(join(root, 'lxapp.json'), '{}');
  copyFileSync(join(liuli, 'scripts/typesetting.page.tsx'), join(root, 'page.tsx'));
  await buildPages(root, ['page.tsx'], join(root, 'dist'), {}, { messages: null, inputsRecord: join(root, 'inputs.json'), chunks: false });
  modules.set(name, join(root, 'dist/page.js'));
}

// A reply on its way, four characters at a time, then the whole of it once more when it is done.
const frames = [...Array(26).keys()].map(step => (step < 25 ? { shown: (step + 1) * 4 } : { shown: 1000, isDone: true }));
const jobs = [], rows = [];
for (const [item, { samples, pictures, widths = [360, 600, 960], locales = ['zh-CN'] }] of chosen)
  for (const sample of samples) for (const locale of locales) for (const width of widths) for (const dark of [false, true]) for (const textScale of [1, 2]) {
    const isMoving = sample === 'reply';
    if (isMoving && (dark || textScale > 1)) continue;
    const row = { name: [item, sample, locale, width, dark ? 'dark' : 'light', `${textScale}x`].join('-'), pictures: [] };
    rows.push(row);
    for (const { name, liuli: from, state } of pictures) {
      const files = (isMoving ? frames : [{}]).map((frame, step) => {
        const id = `${row.name}.${name}.${step}`;
        const png = join(work, `${id}.png`);
        // A frame is 4096 pixels at most; a dialog has come in after two seconds.
        jobs.push({ id, module: modules.get(from), width, height: isMoving ? 240 : textScale > 1 ? 2040 : 900, scale: 2, dark, locale, png,
          state: { sample, isSpaced: false, __textScale: textScale, __time: 2000, ...state, ...frame } });
        return png;
      });
      row.pictures.push({ name, files });
    }
  }
writeFileSync(join(work, 'jobs.json'), JSON.stringify(jobs));
execFileSync('cargo', ['run', '-q', '-p', 'lingxia-view', '--example', 'corpus', '--', join(work, 'jobs.json'), join(work, 'results.json')], { cwd: repo, stdio: 'inherit' });
const failed = JSON.parse(readFileSync(join(work, 'results.json'), 'utf8')).filter(result => result.error);
for (const { id, error } of failed) console.error(`${id}: ${error}`);
if (failed.length) process.exit(1);

const key = {};
const sections = rows.map((row, index) => {
  const title = isBlind ? String(index + 1).padStart(3, '0') : row.name;
  const shown = [...row.pictures];
  if (isBlind) for (let at = shown.length - 1; at > 0; at -= 1) {
    const other = randomInt(at + 1);
    [shown[at], shown[other]] = [shown[other], shown[at]];
  }
  const figures = shown.map(({ name, files }, order) => {
    const label = isBlind ? 'AB'[order] : name;
    (key[title] ??= { sample: row.name })[label] = name;
    const copies = files.map((file, step) => {
      const copy = `${title}.${label}.${step}.png`;
      copyFileSync(file, join(out, copy));
      return copy;
    });
    return `<figure><figcaption>${label}</figcaption><img src="${copies[0]}"${copies.length > 1 ? ` data-frames='${JSON.stringify(copies)}'` : ''}></figure>`;
  });
  return `<h2>${title}</h2><div>${figures.join('')}</div>`;
});
writeFileSync(join(work, 'key.json'), `${JSON.stringify(key, null, 1)}\n`);
writeFileSync(join(out, 'index.html'), `<!doctype html><meta charset="utf-8"><title>Samples</title>
<style>body{font:14px system-ui;margin:24px}div{display:flex;gap:16px;align-items:start;overflow-x:auto}figure{margin:0;flex:none}img{zoom:.5;border:2px solid #8888}</style>
${sections.join('\n')}
<script>let step=0;const moving=[...document.querySelectorAll('[data-frames]')].map(image=>[image,JSON.parse(image.dataset.frames)]);
setInterval(()=>{step+=1;for(const[image,frames]of moving)image.src=frames[Math.min(step%(frames.length+8),frames.length-1)]},250)</script>
`);
console.log(`${jobs.length} pictures: ${join(out, 'index.html')}`);
