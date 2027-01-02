import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import test from 'node:test';
import vm from 'node:vm';
import ts from '../../../packages/node_modules/typescript/lib/typescript.js';

async function load(path, imports) {
  const source = await readFile(new URL(`../lingxia/src/main/ets/${path}.ets`, import.meta.url), 'utf8');
  const { outputText } = ts.transpileModule(source, {
    compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS },
  });
  const exports = {};
  vm.runInNewContext(outputText, { exports, require: () => imports });
  return exports;
}

const SlotType = { SOCIAL_COMMUNICATION: 1, CONTENT_INFORMATION: 3 };
const posts = [], reminders = [];
const kit = {
  Lingxia: { context: { abilityInfo: {} }, inForeground: true },
  preferences: { getPreferencesSync: () => null },
  wantAgent: { OperationType: {}, WantAgentFlags: {}, getWantAgent: async () => ({}) },
  notificationManager: {
    SlotType, ContentType: {}, isNotificationEnabled: async () => true, cancel: async () => {},
    publish: async request => posts.push(request),
  },
  reminderAgentManager: {
    ReminderType: { REMINDER_TYPE_TIMER: 0 },
    publishReminder: async request => reminders.push(request),
  },
};
const { LxAppNotification } = await load('lxapp/APIs/LxAppNotification', kit);
const bridge = await load('app/NativeBridge', { LxAppNotification, hilog: { info() {} } });
bridge.initNativeBridge();
const call = bridge.getNativeCallbackFunction();

function show(silent, frontmost, at = 0, mayPrompt = true) {
  return new Promise(resolve => {
    kit.onCallback = (_id, _ok, status) => resolve(status);
    call(JSON.stringify(['notificationShow', 'cb', 'same-id', 'Title', 'Body', 'token',
      String(at), String(silent), String(frontmost), String(mayPrompt)]));
  });
}

test('replacing a silent post restores ordinary alerts independently of foreground suppression', async () => {
  assert.equal(await show(true, false), 'suppressed');
  assert.equal(await show(true, true), 'posted');
  assert.equal(await show(false, true), 'posted');
  assert.deepEqual(posts.map(post => post.notificationSlotType),
    [SlotType.CONTENT_INFORMATION, SlotType.SOCIAL_COMMUNICATION]);
});

test('a post that may not prompt stops where the permission was never asked for', async t => {
  const allowed = kit.notificationManager.isNotificationEnabled;
  t.after(() => { kit.notificationManager.isNotificationEnabled = allowed; });
  const posted = posts.length;
  assert.equal(await show(true, true, 0, false), 'posted');
  kit.notificationManager.isNotificationEnabled = async () => false;
  assert.equal(await show(true, false, 0, false), 'suppressed');
  assert.equal(await show(true, true, 0, false), 'unasked');
  assert.equal(await show(true, false, Date.now() + 60_000, false), 'unasked');
  assert.equal(posts.length, posted + 1);
  assert.equal(reminders.length, 0);
});

test('a silent timer uses the panel slot and does not ring separately', async () => {
  const at = Date.now() + 60_000;
  assert.equal(await show(true, false, at), 'scheduled');
  assert.equal(await show(false, false, at), 'scheduled');
  assert.deepEqual(reminders.map(timer => timer.slotType),
    [SlotType.CONTENT_INFORMATION, SlotType.SOCIAL_COMMUNICATION]);
  assert.equal(reminders[0].ringDuration, 0);
  assert.notEqual(reminders[1].ringDuration, 0);
});
