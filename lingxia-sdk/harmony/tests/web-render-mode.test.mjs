import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import test from 'node:test';
import { runInNewContext } from 'node:vm';
import ts from '../../../packages/node_modules/typescript/lib/typescript.js';

const source = await readFile(new URL('../lingxia/src/main/ets/app/Lingxia.ets', import.meta.url), 'utf8');
const { outputText } = ts.transpileModule(source.slice(source.indexOf('const DOMAIN')), {
  compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS },
});

function boot({ quickStart = true, mode, web = true } = {}) {
  const calls = [];
  const engineStarted = new Error('stop before native initialization');
  const host = { exports: {},
    LxApp: { getInstance: () => ({ getHomeAppId: () => null }) },
    PermissionManager: { initialize() {} }, DevPairingManager: { bootstrap() {}, startBrowsing() {} },
    hilog: { info() {} }, initNativeBridge() {}, getNativeCallbackFunction() {},
    isWebViewSupported: () => web,
    deviceInfo: { deviceType: 'phone' }, setPad() {},
    i18n: { System: {
      getPreferredLanguageList: () => ['en'], getSystemLanguage: () => 'en', getSystemRegion: () => 'US',
    } },
    ConfigurationConstant: { ColorMode: { COLOR_MODE_DARK: 0 } },
    lingxiaInit() { calls.push('native'); throw engineStarted; },
    registerCustomSchemes() { calls.push('schemes'); return true; },
    webview: { RenderProcessMode: { MULTIPLE: 1 }, WebviewController: {
      setRenderProcessMode(mode) { calls.push(mode); },
      initializeWebEngine() { calls.push('engine'); throw engineStarted; },
    } },
  };
  runInNewContext(outputText, host);
  const { Lingxia } = host.exports;
  const context = { getApplicationContext: () => ({}) };
  const stage = { getMainWindowSync: () => ({ async setWindowLayoutFullScreen() {} }) };
  if (quickStart) Lingxia.quickStart(context, stage, mode);
  assert.deepEqual(calls, []);
  assert.throws(() => Lingxia.initializeRuntime(context, stage), error => error === engineStarted);
  return calls;
}

test('product startup isolates renderers before ArkWeb boots and respects explicit SINGLE', () => {
  assert.deepEqual(boot(), ['schemes', 1, 'engine']);
  assert.deepEqual(boot({ mode: 0 }), ['schemes', 0, 'engine']);
});

test('manual hosts and product hosts opting out retain their process-wide ArkWeb setting', () => {
  assert.deepEqual(boot({ quickStart: false }), ['schemes', 'engine']);
  assert.deepEqual(boot({ mode: null }), ['schemes', 'engine']);
});

test('a build without WebView starts its native side without touching ArkWeb', () => {
  assert.deepEqual(boot({ web: false }), ['native']);
  assert.deepEqual(boot({ web: false, mode: 0 }), ['native']);
});
