import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import test from 'node:test';
import vm from 'node:vm';
import ts from '../../../packages/node_modules/typescript/lib/typescript.js';

const read = path => readFile(new URL(`../lingxia/src/main/ets/lxapp/${path}`, import.meta.url), 'utf8');
const source = await read('WebFlowData.ets');
const ast = ts.createSourceFile('WebFlowData.ts', source, ts.ScriptTarget.Latest, true);
const script = ast.statements.flatMap(node => node.declarationList?.declarations ?? [])
  .find(node => node.name.text === 'NO_LASTING_STORES').initializer.text;

const site = setup => {
  const context = vm.createContext({});
  vm.runInContext(`'use strict'; var window = globalThis;
    class Window {} class Navigator {}
    ${setup}
    var navigator = new Navigator();`, context);
  vm.runInContext(script, context);
  return code => vm.runInContext(code, context);
};

test('a site finds no service worker and no cache storage', () => {
  const asks = site(`
    for (const name of ['serviceWorker', 'storageBuckets', 'language']) {
      Object.defineProperty(Navigator.prototype, name, { get: () => name, configurable: true });
    }
    Object.defineProperty(window, 'caches', { get: () => 'caches', configurable: true });
    Object.defineProperty(Window.prototype, 'caches', { get: () => 'caches', configurable: true });`);
  assert.equal(asks(`'serviceWorker' in navigator || 'storageBuckets' in navigator`), false);
  assert.equal(asks(`'caches' in window || 'caches' in Window.prototype`), false);
  assert.equal(asks('typeof caches'), 'undefined');
  assert.equal(asks('navigator.language'), 'language');
});

test('an insecure page, which has neither, is left as it is', () => {
  assert.equal(site('')(`'serviceWorker' in navigator`), false);
});

test('every view of the one incognito store runs the script', async () => {
  for (const path of ['LingXiaWebView.ets', 'APIs/LxAppSurface.ets', 'APIs/surface/FloatSurfaceWindow.ets']) {
    const text = await read(path);
    const views = text.split(/\bWeb\(\{/).slice(1).filter(view => view.slice(0, 400).includes('incognitoMode'));
    assert.equal(views.length, path === 'LingXiaWebView.ets' ? 1 : 0, path);
    if (!views.length) continue;
    const incognito = /incognitoMode: ([^\s}]+)/.exec(views[0])[1];
    assert.match(views[0], /\.javaScriptOnDocumentStart\(/, path);
    assert.ok(text.includes(`incognitoScripts(${incognito})`), path);
  }
});
