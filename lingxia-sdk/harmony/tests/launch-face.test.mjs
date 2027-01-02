import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import test from 'node:test';
import ts from '../../../packages/node_modules/typescript/lib/typescript.js';

const source = await readFile(new URL('../lingxia/src/main/ets/lxapp/LaunchFace.ets', import.meta.url), 'utf8');
const { outputText } = ts.transpileModule(source,
  { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 } });
const { chooseLaunchFace } =
  await import('data:text/javascript;base64,' + Buffer.from(outputText).toString('base64'));

// The same cases as the CLI's `a_window_chooses_its_face`.
test('a tablet window chooses its face', () => {
  const image = [1024, 2048];
  const squarish = [1200, 1600];
  const none = [0, 0];
  for (const [width, height, scale, size, landscape, face] of [
    [1000, 600, 1, image, true, 'landscape'],
    [1000, 600, 1, image, false, 'icon'],
    [600, 1000, 1, image, true, 'image'],
    [600, 1000, 1, image, false, 'image'],
    [700, 700, 1, image, true, 'icon'],
    [1179, 2556, 3, image, true, 'image'],
    [2556, 1179, 3, image, false, 'icon'],
    [701, 700, 1, image, true, 'landscape'],
    // An upright window under 600 points shows any image.
    [1179, 2556, 3, squarish, true, 'image'],
    [320, 1024, 1, image, true, 'image'],
    [1799, 2400, 3, image, false, 'image'],
    [1800, 2400, 3, image, false, 'icon'],
    [599, 599, 1, image, true, 'image'],
    // Exactly 70 %, then just under it, at either side.
    [1000, 1400, 1, image, true, 'image'],
    [2000, 2800, 3, image, true, 'image'],
    [1001, 1400, 1, image, true, 'icon'],
    [700, 2000, 1, image, true, 'image'],
    [699, 2000, 1, image, true, 'icon'],
    [1179, 2556, 3, none, true, 'icon'],
    [2556, 1179, 3, none, true, 'landscape'],
    [1179, 2556, 3, none, false, 'icon'],
  ]) {
    assert.equal(chooseLaunchFace('tablet', width, height, scale, ...size, landscape), face,
      `${width}x${height}@${scale} ${size} ${landscape}`);
  }
});

test('a phone keeps its start image, and without one chooses like a tablet', () => {
  assert.equal(chooseLaunchFace('phone', 2556, 1179, 3, 1024, 2048, true), 'image');
  assert.equal(chooseLaunchFace('phone', 0, 0, 3, 1024, 2048, true), 'image');
  assert.equal(chooseLaunchFace('phone', 0, 0, 3, 0, 0, true), null);
  assert.equal(chooseLaunchFace('phone', 2556, 1179, 3, 0, 0, true), 'landscape');
  assert.equal(chooseLaunchFace('phone', 1179, 2556, 3, 0, 0, true), 'icon');
});

test('the cover keeps the start image through layout and rotation except on tablets', async () => {
  const navigation = await readFile(new URL('../lingxia/src/main/ets/lxapp/LxAppNavigation.ets', import.meta.url), 'utf8');
  const overlay = await readFile(new URL('../lingxia/src/main/ets/lxapp/SplashOverlay.ets', import.meta.url), 'utf8');
  const start = navigation.indexOf('  private applySplashFace(');
  const method = navigation.slice(start, navigation.indexOf('\n  }', start) + 4);
  const { outputText } = ts.transpileModule(`
    ${source}
    ${overlay.replace(/^import .*$/gm, '')}
    const DOMAIN = 0, TAG = '', hilog = { warn(...args) { throw new Error(args.join(' ')); } };
    export const deviceInfo = { deviceType: 'phone' };
    export const rect = { width: 0, height: 0 };
    export const loaded = [];
    const Lingxia = { windowStage: { getMainWindowSync: () => ({ getWindowProperties: () => ({ windowRect: rect }) }) } };
    SplashResources.open = () => ({ getImageInfoSync: () => ({ size: { width: 1024, height: 2048 } }) });
    SplashResources.load = (context, face) => { loaded.push(face); return face; };
    export class Navigation {
      plainBackground = false;
      splashFace = null;
      splashPicture = null;
      getUIContext() { return { getHostContext: () => ({}), vp2px: vp => vp * 2, px2vp: px => px / 2 }; }
      ${method}
    }`, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 } });
  const { Navigation, deviceInfo, rect, loaded } =
    await import('data:text/javascript;base64,' + Buffer.from(outputText).toString('base64'));
  const phone = new Navigation();
  phone.applySplashFace();
  assert.equal(phone.splashPicture, 'image');
  Object.assign(rect, { width: 1400, height: 800 });
  phone.applySplashFace();
  Object.assign(rect, { width: 1600, height: 1600 });
  phone.applySplashFace();
  assert.deepEqual(loaded, ['image']);

  deviceInfo.deviceType = 'tablet';
  loaded.length = 0;
  Object.assign(rect, { width: 0, height: 0 });
  const nav = new Navigation();
  nav.applySplashFace();
  assert.equal(nav.splashPicture, null);
  Object.assign(rect, { width: 800, height: 1400 });
  nav.applySplashFace();
  nav.applySplashFace();
  assert.deepEqual(loaded, ['image']);
  Object.assign(rect, { width: 1400, height: 800 });
  nav.applySplashFace();
  assert.deepEqual(loaded, ['image', 'landscape']);
});
