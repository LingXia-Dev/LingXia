import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import ts from 'typescript';
import { render } from '@lingxia/view/testing';

async function withPage(source, run, view = {}) {
  const root = await mkdtemp(join(tmpdir(), 'lingxia-view-testing-screen-'));
  try {
    await writeFile(join(root, 'lxapp.json'), '{}');
    await writeFile(join(root, 'page.tsx'), source);
    await run(await render(join(root, 'page.tsx'), view));
  } finally { await rm(root, { recursive: true, force: true }); }
}

test('a held key spans sync and async actions, follows renders and always releases', () => withPage(`
import { useLocal } from '@lingxia/view';
export function render() {
  const text = useLocal(''), log = useLocal(''), remove = useLocal(false);
  return <page>
    <input aria-label="Field" bind={text} heldKeys={remove.value ? {} : {
      Space: e => log.set(log.value + (e.held ? '+' : '-'))
    }} />
    <view middleButton onPointer={e => log.set(log.value + e.button + e.pointerType)}>
      <button data-testid="remove" onClick={() => remove.set(true)}>Remove</button>
    </view>
    <text data-testid="log">{log.value || 'empty'}</text>
  </page>;
}`, async screen => {
  const field = screen.getByRole('textbox'), log = screen.getByTestId('log');
  const point = { phase: 'down', x: 1, y: 2, width: 30, height: 40 };
  assert.throws(() => screen.holdKey(field, 'Space', () => {
    assert.equal(log.text, '+');
    screen.pointer(screen.getByTestId('remove'), { ...point, button: 'middle' });
    throw Error('sync');
  }), /sync/);
  assert.equal(log.text, '+middlemouse-');
  await assert.rejects(screen.holdKey(field, 'Space', async () => {
    await Promise.resolve();
    assert.equal(log.text, '+middlemouse-+');
    throw Error('async');
  }), /async/);
  assert.equal(log.text, '+middlemouse-+-');
  screen.holdKey(field, 'Space', () => {
    screen.blur(field);
    assert.equal(log.text, '+middlemouse-+-+-');
  });
  screen.holdKey(field, 'Space', () => {
    screen.click(screen.getByTestId('remove'));
    assert.equal(log.text, '+middlemouse-+-+-+-');
  });
  assert.equal(log.text, '+middlemouse-+-+-+-');
  assert.equal(field.value, '');
}));

const form = `import { useLocal } from '@lingxia/view';
export function render() {
  const name = useLocal('');
  const sent = useLocal('');
  const agree = useLocal(false);
  const plan = useLocal('monthly');
  const volume = useLocal(20);
  const tab = useLocal('a');
  const open = useLocal(false);
  return <page>
    <text role="heading" aria-level={2}>Sign up</text>
    <input aria-label="Name" placeholder="Ada" bind={name} onSubmit={event => sent.set(event.value)} />
    <text data-testid="sent">Sent: {sent.value}</text>
    <checkbox aria-label="Agree" value={agree.value} onChange={agree.set} />
    <switch aria-label="Alerts" value={false} onChange={() => {}} disabled />
    <select aria-label="Plan" value={plan.value} onChange={plan.set} options={[{ value: 'monthly', label: 'Monthly' }, { value: 'yearly', label: 'Yearly' }]} />
    <slider aria-label="Volume" value={volume.value} min={0} max={100} step={10} onChange={volume.set} />
    <view role="tablist" aria-label="Sections">
      <button role="tab" aria-selected={tab.value === 'a'} onClick={() => tab.set('a')}>First</button>
      <button role="tab" aria-selected={tab.value === 'b'} onClick={() => tab.set('b')}>Second</button>
    </view>
    <button aria-expanded={open.value} onClick={() => open.set(!open.value)}><text>More</text><text>options</text></button>
    <button aria-label="Close" onClick={() => {}}><image src="x.png" alt="" /></button>
    <view aria-hidden><button onClick={() => {}}>Ghost</button></view>
    <image src="cat.png" alt="A cat" data-test-id="cat" />
    <button data-testid="send" onClick={() => sent.set(name.value)}>Send</button>
  </page>;
}
`;

test('elements are found by role and accessible name, as the engine names them', () => withPage(form, screen => {
  const heading = screen.getByRole('heading');
  assert.deepEqual({ role: heading.role, name: heading.name, text: heading.text }, { role: 'heading', name: 'Sign up', text: 'Sign up' });
  assert.equal(screen.getByRole('textbox', { name: 'Name' }).value, '');
  assert.equal(screen.getByRole('checkbox', { name: 'Agree' }).checked, false);
  assert.equal(screen.getByRole('switch', { name: 'Alerts' }).disabled, true);
  assert.equal(screen.getByRole('combobox', { name: 'Plan' }).value, 'monthly');
  assert.equal(screen.getByRole('slider', { name: 'Volume' }).value, 20);
  assert.equal(screen.getByRole('tablist').name, 'Sections');
  assert.equal(screen.getByRole('tab', { selected: true }).name, 'First');
  assert.equal(screen.getByRole('tab', { selected: false }).name, 'Second');
  // A button is named by the text inside it, in order; an icon button by its label.
  assert.equal(screen.getByRole('button', { name: 'More options' }).expanded, false);
  assert.ok(screen.getByRole('button', { name: /^Clo/ }));
  assert.equal(screen.getByRole('img').name, 'A cat', 'a decorative image and the button it sits in are not an img');
  assert.equal(screen.queryByRole('button', { name: 'Ghost' }), null, 'an aria-hidden subtree is left out');
  assert.deepEqual(screen.getAllByRole('button').map(button => button.name), ['More options', 'Close', 'Send'], 'a tab is not a button');
  assert.equal(screen.getByTestId('send').role, 'button');
  assert.equal(screen.getByText('Send').testId, 'send', 'the innermost element holding the text');
  assert.equal(screen.queryByText('Nowhere'), null);
  assert.equal(screen.queryAllByRole('dialog').length, 0);
}));

test('grid roles find named rows, headers and selected cells without matching hidden cells', () => withPage(`
export function render() {
  return <view role="grid" aria-label="Scores">
    <view role="row" aria-label="Final">
      <text role="columnheader">Points</text>
      <text role="rowheader">Red</text>
      <text role="gridcell">12</text>
      <button role="gridcell" aria-label="Red total" aria-selected onClick={() => {}}>18</button>
      <text role="gridcell" aria-hidden>19</text>
    </view>
  </view>;
}`, screen => {
  assert.equal(screen.getByRole('grid').name, 'Scores');
  assert.equal(screen.getByRole('row').name, 'Final');
  assert.equal(screen.getByRole('columnheader').name, 'Points');
  assert.equal(screen.getByRole('rowheader').name, 'Red');
  assert.equal(screen.getByRole('gridcell', { name: 'Red total', selected: true }).text, '18');
  assert.deepEqual(screen.getAllByRole('gridcell').map(cell => cell.name), ['12', 'Red total']);
  assert.equal(screen.queryByRole('button'), null);
}));

test('a failed query lists what is on screen; several matches name each', () => withPage(form, screen => {
  assert.throws(() => screen.getByRole('button', { name: 'Save' }), /no element with role button named "Save"; on screen: heading "Sign up", textbox "Name", .*button "Send" \[data-testid="send"\]/);
  assert.throws(() => screen.getByRole('tab'), /2 elements with role tab:\n {2}tab "First"\n {2}tab "Second"/);
  assert.throws(() => screen.getByRole('textbox', { label: 'Name' }), /getByRole takes name and selected, not label/);
  assert.throws(() => screen.getByTestId('missing'), /no element with data-testid="missing"; on screen: sent, send$/);
  assert.throws(() => screen.getByTestId('cat'), /on screen: sent, send; an element has data-test-id="cat": write data-testid$/);
}));

test('elements read the current render: each verb acts as the person would and the fields follow', () => withPage(form, screen => {
  const name = screen.getByRole('textbox', { name: 'Name' });
  screen.type(name, 'Ad');
  screen.type(name, 'a');
  assert.equal(name.value, 'Ada', 'type appends, one change per character');
  screen.fill(name, 'Grace');
  assert.equal(name.value, 'Grace', 'fill replaces');
  screen.press(name, 'Enter');
  assert.equal(screen.getByTestId('sent').text, 'Sent: Grace', 'Enter submits an input with no keys');

  const agree = screen.getByRole('checkbox', { name: 'Agree' });
  screen.click(agree);
  assert.equal(agree.checked, true, 'a click flips a checkbox');
  screen.press(agree, ' ');
  assert.equal(agree.checked, false, 'Space flips it back');
  screen.toggle(agree, true);
  assert.equal(agree.checked, true);
  assert.throws(() => screen.click(screen.getByRole('switch')), /click: switch "Alerts" is disabled/);

  const plan = screen.getByRole('combobox', { name: 'Plan' });
  screen.selectOption(plan, 'Yearly');
  assert.equal(plan.value, 'yearly', 'by label when no value matches');
  assert.throws(() => screen.selectOption(plan, 'weekly'), /has no option "weekly"; options: "monthly", "yearly"/);

  screen.slide(screen.getByRole('slider'), 47);
  assert.equal(screen.getByRole('slider').value, 50);

  screen.click(screen.getByRole('tab', { name: 'Second' }));
  assert.equal(screen.getByRole('tab', { selected: true }).name, 'Second');
  const more = screen.getByRole('button', { name: 'More options' });
  screen.click(screen.getByText('options'));
  assert.equal(more.expanded, true, 'a click on the text inside a button presses the button');
  screen.press(more, 'Enter');
  assert.equal(more.expanded, false, 'Enter presses a button');
  assert.throws(() => screen.press(more, 'x'), /press: button "More options" takes no "x"/);
  assert.throws(() => screen.fill(more, 'x'), /fill: button "More options" is not a text field/);
}));

test('an element whose place changed throws instead of acting on another one', () => withPage(`import { useLocal } from '@lingxia/view';
export function render() {
  const shown = useLocal(true);
  return <view>
    {shown.value ? <text data-testid="note">Note</text> : null}
    <button onClick={() => shown.set(false)}>Hide</button>
  </view>;
}
`, screen => {
  const note = screen.getByTestId('note');
  screen.click(screen.getByRole('button', { name: 'Hide' }));
  assert.throws(() => note.text, /the <text> data-testid="note" found earlier is no longer on screen; query it again/);
}));

test('the screen exposes no wire node or field name', () => withPage(form, screen => {
  const element = screen.getByTestId('send');
  assert.deepEqual(Object.keys(element), ['role', 'name', 'text', 'value', 'checked', 'disabled', 'expanded', 'selected', 'testId']);
  for (const key of ['root', 'nodes', 'host', 'wire', 'fire', 'queryAll', 'key', 'select', 'lastRender'])
    assert.equal(key in screen, false, key);
}));

test('getByRole and testing/index.d.ts take exactly the roles of @lingxia/test\'s LocatorRole', () => withPage('export function render() { return <view />; }', screen => {
  const files = ['../../lingxia-test/src/types.ts', '../src/testing/index.d.ts'].map(path => fileURLToPath(new URL(path, import.meta.url)));
  const program = ts.createProgram(files, { strict: true, types: [], module: ts.ModuleKind.NodeNext, target: ts.ScriptTarget.ES2022 });
  const checker = program.getTypeChecker();
  const [locatorRoles, declaredRoles] = files.map(file => {
    const role = program.getSourceFile(file).statements.find(node => ts.isTypeAliasDeclaration(node) && node.name.text === 'LocatorRole');
    return checker.getTypeAtLocation(role).types.map(type => type.value).sort();
  });
  const known = (() => { try { screen.getByRole('nope'); } catch (error) { return error.message; } })()
    .match(/known: (.*)$/)[1].split(', ').sort();
  assert.deepEqual(known, locatorRoles);
  assert.deepEqual(declaredRoles, locatorRoles);
}));

test('screen drives <video>, <webview>, and waitFor without wire internals', () => withPage(`import { useLocal, useVideo, useWebView, useTimer } from '@lingxia/view';
export function render() {
  const clip = useVideo();
  const web = useWebView();
  const msg = useLocal('');
  const ready = useLocal(false);
  const timer = useTimer();
  return <page>
    <video data-testid="vid" player={clip} src="a.mp4" />
    <text data-testid="dur">{clip.live ? 'live' : clip.duration === null ? '-' : String(clip.duration)}</text>
    <text data-testid="seek">{String(clip.canSeek)}/{String(clip.duration)}</text>
    <webview data-testid="web" webView={web} src="https://example.com" aria-label="Docs" onMessage={e => msg.set(String((e.data as { text?: string })?.text ?? ''))} />
    <text data-testid="web-state">{web.title || '-'}:{msg.value}</text>
    <text data-testid="web-status">{web.status}:{web.host}:{web.error?.code}</text>
    <button onClick={() => timer.after(120, () => ready.set(true))}>Later</button>
    <text data-testid="ready">{ready.value ? 'yes' : 'no'}</text>
  </page>;
}
`, async screen => {
  const vid = screen.getByTestId('vid');
  assert.equal(screen.getByTestId('dur').text, '-');
  assert.equal(screen.getByTestId('seek').text, 'true/null');
  screen.video(vid, { status: { live: true } });
  assert.equal(screen.getByTestId('dur').text, 'live');
  screen.video(vid, { status: { live: false, duration: 42 } });
  assert.equal(screen.getByTestId('dur').text, '42');
  assert.equal(screen.getByTestId('seek').text, 'true/42');
  screen.video(vid, { status: { live: true, canSeek: false } });
  assert.equal(screen.getByTestId('seek').text, 'false/null');
  screen.video(vid, { status: { canSeek: true } });
  assert.equal(screen.getByTestId('seek').text, 'true/null');

  const web = screen.getByTestId('web');
  screen.webview(web, [
    { type: 'load', url: 'https://example.com', title: 'Guide' },
    { type: 'message', data: { text: 'hello' } },
  ]);
  assert.equal(screen.getByTestId('web-state').text, 'Guide:hello');
  assert.equal(screen.getByTestId('web-status').text, 'done:example.com:');
  screen.webview(web, { type: 'error', code: 'E_QUOTA', reason: 'messageBacklogFull', recoverable: false });
  assert.equal(screen.getByTestId('web-status').text, 'done:example.com:');
  assert.throws(() => screen.webview(web, { type: 'error', code: 'E_NETWORK' }), /recoverable/);
  screen.webview(web, { type: 'error', code: 'E_NETWORK', recoverable: true });
  assert.equal(screen.getByTestId('web-status').text, 'failed::E_NETWORK');

  screen.click(screen.getByRole('button', { name: 'Later' }));
  await screen.waitFor(() => assert.equal(screen.getByTestId('ready').text, 'yes'), { timeoutMs: 300, stepMs: 40 });
}));

test('screen shows a page every state of its web document and hears what it asks of it', () => withPage(`import { useBackHandler, useWebView } from '@lingxia/view';
export function render() {
  const web = useWebView();
  useBackHandler(() => web.goBack(), { enabled: web.canGoBack });
  return <page>
    <webview data-testid="web" webView={web} src="lx-web-flow:one" aria-label="Sign in" />
    <text data-testid="says">{[web.status, web.loading && 'loading', web.host, web.error?.reason].filter(Boolean).join(' ')}</text>
    {web.status === 'failed' && web.error.recoverable && <button onClick={() => web.reload()}>Again</button>}
  </page>;
}
`, async screen => {
  const web = () => screen.getByTestId('web');
  const says = () => screen.getByTestId('says').text;
  assert.equal(says(), 'pending loading');
  screen.webview(web(), { type: 'state', status: 'done', host: 'id.example', loading: true, canGoBack: true });
  assert.equal(says(), 'done loading id.example');
  screen.requestLeave('back');
  assert.deepEqual(screen.takeWebViewCommands(web()), ['goBack']);
  screen.webview(web(), { type: 'state', status: 'failed', error: { code: 'E_NOT_SUPPORTED', reason: 'sourceIsDownload', recoverable: false } });
  assert.equal(says(), 'failed sourceIsDownload');
  assert.equal(screen.queryByRole('button', { name: 'Again' }), null);
  screen.webview(web(), { type: 'state', status: 'failed', error: { code: 'E_INVALID_STATE', reason: 'webviewCrashed', recoverable: true } });
  assert.equal(says(), 'failed webviewCrashed');
  screen.click(screen.getByRole('button', { name: 'Again' }));
  assert.deepEqual(screen.takeWebViewCommands(web()), ['reload']);
  screen.webview(web(), { type: 'state', status: 'pending' });
  assert.equal(says(), 'pending loading');
  screen.webview(web(), { type: 'state', status: 'closed' });
  assert.equal(says(), 'closed');
  assert.deepEqual(screen.takeWebViewCommands(web()), []);
  assert.throws(() => screen.webview(web(), { type: 'state', status: 'failed' }), /error/);
}));

test('requestLeave dispatches Back handlers in reverse order, skips them on Home, drives useConfirmLeave, and stops after unmount', () => withPage(`import { useLocal, useBackHandler, useConfirmLeave } from '@lingxia/view';
function BackLayer({ name, onHit }: { name: string; onHit: (name: string) => void }) {
  useBackHandler(() => { onHit(name); return true; });
  return <text>{name}</text>;
}
export function render() {
  const mounted = useLocal(true);
  const log = useLocal<string[]>([]);
  const guard = useConfirmLeave({ enabled: mounted.value });
  const push = (name: string) => log.set(prev => [...prev, name]);
  return <page>
    <text data-testid="log">{log.value.join(',')}</text>
    <text data-testid="leaving">{guard.leaving ?? 'none'}</text>
    {mounted.value ? <view>
      <BackLayer name="first" onHit={push} />
      <BackLayer name="second" onHit={push} />
    </view> : null}
    <button onClick={guard.stay}>Stay</button>
    <button onClick={guard.leave}>Leave</button>
    <button onClick={() => mounted.set(false)}>Unmount</button>
  </page>;
}
`, async screen => {
  await screen.settle();
  screen.takeRequests();

  // Back hits the latest mounted BackHandler first (LIFO) and does not ask useConfirmLeave.
  screen.requestLeave('back');
  await screen.settle();
  assert.equal(screen.getByTestId('log').text, 'second');
  assert.equal(screen.getByTestId('leaving').text, 'none');
  assert.equal(screen.takeRequests().filter(r => r.method === 'host.navigation.leave').length, 0);

  // Home skips BackHandlers and asks useConfirmLeave.
  screen.requestLeave('home');
  await screen.settle();
  assert.equal(screen.getByTestId('log').text, 'second');
  assert.equal(screen.getByTestId('leaving').text, 'home');

  // Stay cancels leaving without requesting navigation.leave.
  screen.click(screen.getByRole('button', { name: 'Stay' }));
  await screen.settle();
  assert.equal(screen.getByTestId('leaving').text, 'none');
  assert.equal(screen.takeRequests().filter(r => r.method === 'host.navigation.leave').length, 0);

  // Confirming leave emits navigation.leave with the reason.
  screen.requestLeave('home');
  await screen.settle();
  assert.equal(screen.getByTestId('leaving').text, 'home');
  screen.click(screen.getByRole('button', { name: 'Leave' }));
  await screen.settle();
  assert.equal(screen.getByTestId('leaving').text, 'none');
  assert.deepEqual(
    screen.takeRequests().filter(r => r.method === 'host.navigation.leave').map(r => r.params),
    [{ reason: 'home' }],
  );

  // escape('back') keeps overlay-only semantics and does not trigger leave guards.
  assert.equal(screen.escape('back'), false);
  assert.equal(screen.getByTestId('leaving').text, 'none');

  // Unmounting removes both BackHandlers and the leave guard so Back leaves directly.
  screen.click(screen.getByRole('button', { name: 'Unmount' }));
  await screen.settle();
  screen.takeRequests();
  screen.requestLeave('back');
  await screen.settle();
  assert.equal(screen.getByTestId('log').text, 'second');
  assert.deepEqual(
    screen.takeRequests().filter(r => r.method === 'host.navigation.leave').map(r => r.params),
    [{ reason: 'back' }],
  );
}));

test('typing reports ordinary text and fill can supply an unfinished value', () => withPage(`
import { useLocal } from '@lingxia/view';
export function render() {
  const text = useLocal(''), log = useLocal('');
  const record = (value, event) => log.set(log.value + value + '/' + event.composing + ' ');
  return <page>
    <textarea aria-label="Note" bind={text} enterKeyHint="send" onChange={record} onSubmit={e => log.set(log.value + e.value + '/sent ')} />
    <input aria-label="Count" type="number" data-testid="count" onChange={record} />
    <text data-testid="log">{log.value}</text>
  </page>;
}`, screen => {
  const note = screen.getByRole('textbox', { name: 'Note' });
  screen.type(note, 'a');
  screen.fill(note, 'ani', { composing: true });
  screen.press(note, 'Enter');
  screen.fill(screen.getByTestId('count'), '1', { composing: true });
  assert.equal(screen.getByTestId('log').text, 'a/false ani/true ani/false ani/sent 1/false');
}));
