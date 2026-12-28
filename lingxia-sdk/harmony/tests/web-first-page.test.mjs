import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import test from 'node:test';
import ts from '../../../packages/node_modules/typescript/lib/typescript.js';

const source = await readFile(new URL('../lingxia/src/main/ets/lxapp/WebFirstPage.ets', import.meta.url), 'utf8');
const { outputText } = ts.transpileModule(source.replace(/^import .*$/gm, ''), {
  compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 },
});
const { WebFirstPages } = await import('data:text/javascript;base64,' + Buffer.from(outputText).toString('base64'));

const BLANK = 'about:blank', PAGE = 'https://example.com/';

/** A view whose blank page has ended; `loads` and `cleared` count. */
function opened(t) {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const pages = new WebFirstPages(), view = { loads: 0, cleared: 0, clearHistory() { this.cleared += 1; } };
  pages.open(view, () => { view.loads += 1; });
  return { pages, view };
}

test('the tab loads once its blank page has ended, and hears nothing of that page', t => {
  const { pages, view } = opened(t);
  assert.ok(pages.begins(view, BLANK));
  assert.equal(view.loads, 0);
  assert.ok(pages.ends(view, BLANK));
  assert.equal(view.loads, 1);
  assert.ok(pages.shows(view, BLANK), 'it is shown after its end');
  assert.ok(pages.isBlank(view));
  t.mock.timers.tick(2000);
  assert.equal(view.loads, 1);
});

test('the first page takes the blank one out of the history, the pages after it stay', t => {
  const { pages, view } = opened(t);
  pages.ends(view, BLANK);
  assert.ok(!pages.begins(view, PAGE));
  assert.ok(!pages.isBlank(view));
  assert.ok(pages.shows(view, BLANK), 'late, still not the page of the tab');
  assert.equal(view.cleared, 0);
  assert.ok(!pages.shows(view, PAGE));
  assert.equal(view.cleared, 1);
  assert.ok(!pages.ends(view, PAGE));
  for (const step of ['begins', 'shows', 'ends']) assert.ok(!pages[step](view, `${PAGE}next`));
  assert.equal(view.cleared, 1);
});

test('a page that ends without having been shown does the same', t => {
  const { pages, view } = opened(t);
  pages.ends(view, BLANK);
  pages.begins(view, PAGE);
  assert.ok(!pages.ends(view, PAGE));
  assert.equal(view.cleared, 1);
});

test('a tab that starts blank keeps its start in the history', t => {
  const { pages, view } = opened(t);
  pages.ends(view, BLANK);
  assert.ok(!pages.begins(view, BLANK));
  assert.ok(!pages.shows(view, BLANK));
  assert.ok(!pages.ends(view, BLANK));
  assert.equal(view.cleared, 1, 'one blank entry, not two');
  for (const step of ['begins', 'shows', 'ends']) assert.ok(!pages[step](view, PAGE));
  assert.equal(view.cleared, 1);
});

test('a blank page that takes too long keeps neither the tab from loading nor itself in the history', t => {
  for (const ended of [true, false]) {
    const { pages, view } = opened(t);
    t.mock.timers.tick(1000);
    assert.equal(view.loads, 1);
    assert.ok(pages.begins(view, BLANK), 'late');
    if (ended) assert.ok(pages.ends(view, BLANK));
    assert.ok(!pages.begins(view, PAGE));
    assert.ok(!pages.shows(view, PAGE));
    assert.deepEqual([view.loads, view.cleared], [1, 1]);
    t.mock.timers.reset();
  }
});

test('a tab whose first address becomes a download loads its next page as the first', t => {
  const { pages, view } = opened(t);
  pages.ends(view, BLANK);
  pages.shows(view, BLANK);
  assert.ok(!pages.begins(view, PAGE));
  assert.ok(!pages.ends(view, PAGE));
  assert.equal(view.cleared, 1);
});

test('a crash of the blank page lets the tab load, a later one is the page\'s', t => {
  const { pages, view } = opened(t);
  assert.ok(pages.crashes(view));
  assert.equal(view.loads, 1);
  assert.ok(!pages.crashes(view));
  assert.equal(view.loads, 1);
});
