import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import test from 'node:test';
import ts from '../../../packages/node_modules/typescript/lib/typescript.js';

const read = path => readFile(new URL(`../lingxia/src/main/ets/lxapp/APIs/${path}.ets`, import.meta.url), 'utf8');
const source = await read('LxAppSurface');
const chrome = await read('surface/SurfaceChrome');
const model = await read('surface/SurfaceModel');
const windows = await read('surface/FloatSurfaceWindow');
const { outputText } = ts.transpileModule(`
${model}
${source.slice(source.indexOf('const DOMAIN'), source.indexOf('@Component'))}
${windows.slice(windows.indexOf('export class FloatSurfaceWindowManager'), windows.indexOf('@Entry({ routeName:'))}
${chrome.slice(chrome.indexOf('export function surfaceLine'), chrome.indexOf('/** Shared close control'))}
const hilog = { info() {}, warn() {} };
const DevServiceMarkWindow = { raise() {} };
const FLOAT_ROUTE = 'float';
const hostRole = (role, dark) => role === 'line-on-overlay' ? (dark ? '#555555' : '#cccccc') : '';
export const rect = { left: 0, top: 0, width: 720, height: 1600 };
export const sizes = [];
const Lingxia = { windowStage: {
  getMainWindowSync: () => ({ getWindowProperties: () => ({ windowRect: rect }) }),
  createSubWindowWithOptions: async () => ({
    loadContentByName() {}, setWindowBackgroundColor() {}, showWindow() {}, moveWindowTo() {},
    resize(w, h) { sizes.push([w, h]); }
  })
} };
LxAppSurface.setManagerRef({ getUIContext: () => ({ px2vp: px => px / 2 }) });
`, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 } });
const { LxAppSurface, FloatSurfaceWindowManager: floats, surfaceLine, rect, sizes } =
  await import('data:text/javascript;base64,' + Buffer.from(outputText).toString('base64'));

test('a clamped drawer regains its width after unfolding and keeps its page through a turn', async () => {
  assert.ok(LxAppSurface.present('drawer', 'app', '7', '0', 'web', 'page', '', '1',
    '420', '', '', '1', '3', '2', 'false', 'true', 'false', 'false', 'false'));
  await new Promise(resolve => setImmediate(resolve));
  const layout = LxAppSurface.getActiveLayout();
  assert.ok(layout.frame.fullWidth && layout.frame.fullHeight);
  const frames = [];
  floats.watch('app::drawer', frame => frames.push(frame), () => {});
  for (const [w, h] of [[900, 800], [800, 900]]) {
    rect.width = w * 2;
    rect.height = h * 2;
    LxAppSurface.resizeFloats(w, h);
    await new Promise(resolve => setImmediate(resolve));
  }
  assert.deepEqual(sizes, [[720, 1600], [1800, 1600], [1600, 1800]]);
  assert.deepEqual(frames.map(f => [f.leftVp, f.widthVp, f.heightVp]), [[480, 420, 800], [380, 420, 900]]);
  assert.equal(floats.layoutFor('app::drawer'), layout);
  assert.deepEqual(surfaceLine(true, 1, layout.frame).width, { left: '1px', right: 0, top: 0, bottom: 0 });
});

test('a percentage sheet sits on the bottom and its exposed line follows the theme', () => {
  LxAppSurface.present('sheet', 'app', '7', '0', 'web2', 'page2', '', '1',
    '', '', '1', '0.5', '1', '2', 'false', 'true', 'false', 'false', 'false');
  LxAppSurface.resizeFloats(844, 390);
  const frame = LxAppSurface.getActiveLayout().frame;
  assert.deepEqual([frame.leftVp, frame.topVp, frame.widthVp, frame.heightVp], [0, 195, 844, 195]);
  assert.deepEqual(surfaceLine(false, 1, frame).width, { left: 0, right: 0, top: '1px', bottom: 0 });
  assert.equal(surfaceLine(false, 1, frame).color, '#cccccc');
  assert.equal(surfaceLine(true, 2, frame).color, '#555555');
});
