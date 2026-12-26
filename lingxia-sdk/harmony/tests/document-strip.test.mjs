import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import test from 'node:test';
import ts from '../../../packages/node_modules/typescript/lib/typescript.js';

const source = await readFile(new URL('../lingxia/src/main/ets/lxapp/APIs/surface/SurfaceChrome.ets', import.meta.url), 'utf8');
const ast = ts.createSourceFile('SurfaceChrome.ts', source, ts.ScriptTarget.Latest, true);
const wanted = ['DOCUMENT_STRIP_HEIGHT', 'hasDocumentStrip', 'documentTopVp', 'followSafeTop'];
const parts = ast.statements.filter(node =>
  wanted.includes(node.name?.text ?? node.declarationList?.declarations[0].name.text));
assert.equal(parts.length, wanted.length, 'the strip\'s geometry exists');
const { outputText } = ts.transpileModule(`${parts.map(node => node.getText(ast)).join('\n')}
const window = { AvoidAreaType: { TYPE_SYSTEM: 0, TYPE_CUTOUT: 1 } };
const Lingxia = { windowStage: undefined };
export const showIn = (win) => { Lingxia.windowStage = { getMainWindowSync: () => win }; };`, {
  compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 },
});
const { hasDocumentStrip, documentTopVp, followSafeTop, showIn } = await import('data:text/javascript;base64,' + Buffer.from(outputText).toString('base64'));

test('only a document of native code that has a close button gets the strip', () => {
  assert.equal(hasDocumentStrip({ urlCallback: true, closeButton: true }), true);
  assert.equal(hasDocumentStrip({ urlCallback: true, closeButton: false }), false);
  assert.equal(hasDocumentStrip({ urlCallback: false, closeButton: true }), false);
});

test('the strip starts below the status bar and the notch, wherever the surface starts', () => {
  assert.equal(documentTopVp(0, 40), 88);
  assert.equal(documentTopVp(25, 40), 63);
  assert.equal(documentTopVp(300, 40), 48);
});

test('the strip follows the status bar and the notch while the surface is open', () => {
  const tops = [100, 0], listeners = new Set(), told = [];
  showIn({
    getWindowAvoidArea: type => ({ topRect: { height: tops[type] } }),
    on: (_event, listener) => listeners.add(listener),
    off: (_event, listener) => listeners.delete(listener),
  });
  const stop = followSafeTop({ px2vp: px => px / 2 }, top => told.push(top));
  const turned = (system, notch) => { [tops[0], tops[1]] = [system, notch]; listeners.forEach(listener => listener({})); };
  turned(0, 0);
  turned(60, 140);
  assert.deepEqual(told, [50, 0, 70]);
  stop();
  turned(100, 0);
  assert.equal(told.length, 3);
});
