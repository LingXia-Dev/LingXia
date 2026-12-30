import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import test from 'node:test';
import ts from '../../../packages/node_modules/typescript/lib/typescript.js';

const source = await readFile(new URL('../lingxia/src/main/ets/lxapp/LxAppNavigation.ets', import.meta.url), 'utf8');
const method = name => {
  const start = source.search(new RegExp('  (public|private) ' + name + '\\('));
  assert.ok(start >= 0, name);
  return source.slice(start, source.indexOf('\n  }', start) + 4);
};
const { outputText } = ts.transpileModule(`
${source.slice(source.indexOf('const DOMAIN'), source.indexOf('// Far enough'))}
${source.slice(source.indexOf('class GuestSlot'), source.indexOf('// Back handling'))}
const hilog = { info() {}, warn() {} };
const LxAppSurface = { releaseDeclaredPanel() {} };
const LxAppContainer = { present: () => false, notifyForeground() {} };
const onLxappOpened = (app, path, session) => app + '#' + session;
let current = {};
const getCurrentLxapp = () => current;
export const paused = [];
const pauseAllComponentsByAppId = id => paused.push(id);
let result = 0;
const onLxappClosed = () => result;
export class Navigation {
  guests = [new GuestSlot('app', 'first', true, false, false, 8).at('second')];
  homeAppId = 'home';
  homeWebTag = '';
  homeSessionId = 0;
  navigationTrigger = 0;
  close(session, answer, app = 'app', next = {}) {
    current = next;
    result = answer;
    this.closeLxAppWithSession(app, session);
  }
  openLxAppWithSession(app, path, session) { this.revealed = { app, path, session }; }
  ${['guest', 'guestIndexOf', 'setGuest', 'hideGuest', 'closeLxAppWithSession',
    'openAndPresent', 'presentHomePage'].map(method).join('\n')}
}
`, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 } });
const { Navigation, paused } = await import('data:text/javascript;base64,' + Buffer.from(outputText).toString('base64'));

test('a late close only removes the guest that was terminated', () => {
  const nav = new Navigation();
  nav.close(7, 2);
  nav.close(8, 0);
  assert.deepEqual(paused, []);
  assert.equal(nav.guest(0).visible, true);
  nav.close(8, 2);
  assert.equal(nav.guest(0).visible, false);
  nav.close(8, 2);
  assert.deepEqual(paused, ['app']);
});

test('a home that is gone leaves, and its restart shows whichever of the two comes first', () => {
  const nav = new Navigation();
  const opens = session => nav.openAndPresent('home', '', session, '');
  opens(3);
  assert.equal(nav.homeWebTag, 'home#3');
  nav.close(3, 1, 'home');
  assert.equal(nav.homeWebTag, 'home#3', 'a restart keeps the page until the next one comes');
  nav.close(3, 2, 'home');
  assert.equal(nav.homeWebTag, '');
  opens(4);
  nav.close(3, 0, 'home');
  nav.close(3, 2, 'home');
  assert.equal(nav.homeWebTag, 'home#4');
});

test('closing a guest resumes the underlying session without asking it to reopen a stale route', () => {
  const nav = new Navigation();
  nav.close(8, 1, 'app', { appid: 'home', path: 'pages/native/index.js', sessionId: 3 });
  assert.deepEqual(nav.revealed, { app: 'home', path: '', session: 3 });
});
