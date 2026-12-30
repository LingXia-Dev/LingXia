import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import test from 'node:test';
import ts from '../../../packages/node_modules/typescript/lib/typescript.js';

const read = path => readFile(new URL(`../lingxia/src/main/ets/${path}.ets`, import.meta.url), 'utf8');
const floats = await read('lxapp/APIs/surface/FloatSurfaceWindow');
const overlays = await read('view/GpuOverlays');
const { outputText } = ts.transpileModule(`
${floats.slice(floats.indexOf('export class FloatSurfaceWindowManager'), floats.indexOf('@Entry({ routeName:'))}
${overlays.slice(overlays.indexOf('class InputWindow'), overlays.indexOf('@Entry({ routeName:'))}
export const Lingxia = {};
export const pages = [];
const GpuPages = {
  all: () => pages,
  byWebTag: tag => pages.find(page => page.webTag === tag),
  byToken: token => pages.find(page => page.token === token)
};
const display = { getDefaultDisplaySync: () => ({ densityPixels: 2 }) };
const CAPSULE_ID = 'capsule', CAPSULE_ROW_ID = 'row';
const EventQueryType = { ON_CLICK: 1 };
`, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 } });
const { GpuOverlays: driver, FloatSurfaceWindowManager: manager, Lingxia, pages } =
  await import('data:text/javascript;base64,' + Buffer.from(outputText).toString('base64'));

function mockWindow(id, left, top, token) {
  const node = {
    getId: () => `lx-gpu-page-${token}`,
    getPositionToWindowWithTransform: () => ({ x: 5, y: 25 }),
    getMeasuredSize: () => ({ width: 300, height: 400 }),
    isVisible: () => true,
    getParent: () => null,
    getChildrenCount: () => 0,
    getInspectorInfo: () => ({}),
  };
  const win = {
    focused: false, showing: true,
    isFocused: () => win.focused,
    isWindowShowing: () => win.showing,
    getWindowProperties: () => ({ id, touchable: true, windowRect: { left, top, width: 720, height: 1600 } }),
    getUIContext: () => ({ getAttachedFrameNodeById: name => name === node.getId() ? node : null }),
  };
  return win;
}

test('a real press resolves the page and injects into the same float window, including window offsets', () => {
  const main = mockWindow(1, 20, 30, 1);
  const panel = mockWindow(2, 60, 90, 2);
  Lingxia.windowStage = { getMainWindowSync: () => main };
  pages.push({ webTag: 'home', token: 1, pageInstanceId: 'home' }, { webTag: 'child', token: 2, pageInstanceId: 'child' });
  const rootId = manager.rootId('panel');
  manager.entries.set('panel', { win: panel, rootId, layout: { webTag: 'child' } });
  const panelUi = panel.getUIContext();
  panel.getUIContext = () => ({
    getAttachedFrameNodeById: name => name === rootId
      ? panelUi.getAttachedFrameNodeById('lx-gpu-page-2')
      : main.getUIContext().getAttachedFrameNodeById(name) ?? panelUi.getAttachedFrameNodeById(name),
  });
  panel.focused = true;
  const receive = () => JSON.parse(driver.inputReceiverAt(33, 65, manager.focusedWindow()));
  const inject = () => JSON.parse(driver.inputWindowAt(33, 65, manager.focusedWindow()));
  assert.deepEqual(JSON.parse(driver.pageWindowOrigin('child', manager.windowForPage('child'))), [25, 55]);
  assert.deepEqual(JSON.parse(driver.pageWindowOrigin('home', manager.windowForPage('home'))), [5, 25]);
  assert.equal(receive().receiver.page_instance_id, 'child');
  assert.deepEqual(receive().localPoint, [8, 10]);
  assert.deepEqual(receive().windowPoint, [33, 65]);
  assert.deepEqual(inject(), { id: 2, left: 40, top: 60, density: 2, displayLeft: 20, displayTop: 30 });

  // Feedback is above the float. A system dialog takes focus away from both app windows.
  driver.overlays.set(3, { win: mockWindow(3, 20, 30, 3) });
  assert.equal(receive().receiver.kind, 'feedback');
  assert.equal(inject().id, 3);
  driver.overlays.clear();
  panel.focused = false;
  assert.equal(receive().receiver.kind, 'system');

  // During a minimize, a stale focus bit cannot make the hidden window the target.
  panel.showing = false;
  panel.focused = true;
  main.focused = true;
  assert.equal(receive().receiver.page_instance_id, 'home');
  assert.equal(inject().id, 1);
});
