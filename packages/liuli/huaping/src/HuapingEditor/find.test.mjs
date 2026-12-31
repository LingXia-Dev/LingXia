// The search bar on a page of its own.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { renderPage } from '../testing/harness.mjs';
import { flow } from '../testing/make.mjs';

const open = () =>
  renderPage(
    linked => `import { useLocal } from '@lingxia/view';
import { FindBar } from ${JSON.stringify(`${linked}/src/HuapingEditor/FindBar`)};
const elements = ${JSON.stringify(flow().elements)} as any;
export function render() {
  const log = useLocal<string[]>([]);
  const add = (line: string) => log.set([...log.value, line]);
  return <page>
    <text data-testid="log">{log.value.join(' ')}</text>
    <FindBar elements={elements} onShow={id => add('show:' + id)} onMatches={ids => add('found:' + ids.join(','))} onDismiss={() => add('closed')} testId="f" />
  </page>;
}
`,
  );
const wordsOf = node => (node.text ?? '') + (node.children ?? []).map(wordsOf).join('');
const log = screen => wordsOf(screen.getByTestId('log')).split(' ').filter(Boolean);
const field = screen => screen.getByTestId('f-words');

test('the first match shows once the typing pauses, not at every letter', async () => {
  const screen = await open();
  assert.ok(field(screen).props.placeholder, 'it says what can be found');
  screen.type(field(screen), 'l');
  screen.advance(100);
  screen.type(field(screen), 'o');
  screen.advance(100);
  assert.deepEqual(log(screen), []);
  screen.advance(60);
  assert.deepEqual(log(screen), ['found:login,session', 'show:login']);
  assert.ok(screen.getByText('1 of 2'));
});

test('Enter goes on, Shift+Enter goes back, both around the end; Enter does not wait for the pause', async () => {
  const screen = await open();
  screen.type(field(screen), 'o');
  screen.submit(field(screen));
  assert.deepEqual(log(screen), ['found:login,session', 'show:login']);
  screen.submit(field(screen));
  assert.ok(screen.getByText('2 of 2'));
  screen.submit(field(screen));
  assert.ok(screen.getByText('1 of 2'));
  screen.key(field(screen), 'Shift+Enter');
  assert.equal(log(screen).at(-1), 'show:session');
  screen.advance(500);
  assert.equal(log(screen).at(-1), 'show:session', 'the pause has nothing left to do');
});

test('the button for the next one goes on from the first, which the count shows, also before the pause is over', async () => {
  const screen = await open();
  screen.type(field(screen), 'o');
  assert.ok(screen.getByText('1 of 2'));
  screen.press(screen.getByTestId('f-next'));
  assert.ok(screen.getByText('2 of 2'));
  assert.equal(log(screen).at(-1), 'show:session');
});

test('Escape closes it and takes the marks off the board', async () => {
  const screen = await open();
  screen.type(field(screen), 'log');
  screen.key(field(screen), 'Escape');
  assert.deepEqual(log(screen), ['found:', 'closed']);
  screen.advance(500);
  assert.deepEqual(log(screen), ['found:', 'closed'], 'a search still waiting is dropped');
});

test('words found nowhere say so and leave nothing to step through', async () => {
  const screen = await open();
  screen.type(field(screen), 'nowhere');
  screen.advance(200);
  assert.deepEqual(log(screen), ['found:']);
  assert.equal(screen.getByTestId('f-next').props.onClick, undefined);
});
