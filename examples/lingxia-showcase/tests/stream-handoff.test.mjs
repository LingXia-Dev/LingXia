import { test } from 'node:test';
import assert from 'node:assert/strict';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { decode, render } from '../lxapp/node_modules/@lingxia/view/src/testing/wire.js';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '../lxapp');
const pageFile = resolve(root, 'pages/stream/index.tsx');

function deferred() {
  let resolvePromise;
  const promise = new Promise(res => { resolvePromise = res; });
  return { promise, resolve: resolvePromise };
}

/** Decodes all rows of the stream List (Node has no native layout to expand virtual windows). */
function renderedNodes(screen) {
  const list = screen.nodes.find(n => n.testId === 'page-scroll');
  if (!list?.props.listId) return screen.nodes;
  const buffer = screen.host.__lingxiaPrepareWindows({ [list.props.listId]: { start: 0, end: list.props.listCount, leading: 0, trailing: 0 } });
  screen.host.__lingxiaDiscard();
  return decode(buffer);
}

const byTestId = (nodes, id) => nodes.find(n => n.testId === id);

test('stream page hands off live bubble to committed history on completion', async () => {
  const gate = deferred();
  const messages = [];
  let screen;

  screen = await render(pageFile, {
    data: { messages, isStreaming: false },
    actions: {
      onConversation: () => ({ messages: messages.length }),
      onClear: () => {
        messages.length = 0;
        queueMicrotask(() => screen.rerender({ data: { messages: [...messages], isStreaming: false } }));
      },
      async *onSend({ text }) {
        messages.push({ id: 'u1', role: 'user', content: text });
        queueMicrotask(() => screen.rerender({ data: { messages: [...messages], isStreaming: true } }));
        yield { type: 'token', token: 'Hello ' };
        await gate.promise;
        yield { type: 'token', token: 'world' };
        messages.push({ id: 'a1', role: 'assistant', content: 'Hello world' });
        queueMicrotask(() => screen.rerender({ data: { messages: [...messages], isStreaming: false } }));
      },
    },
  }, { root });

  await screen.settle();
  screen.fire(screen.getByTestId('stream-input'), 'onInput', 'Hi');
  screen.press(screen.getByTestId('stream-send'));
  await new Promise(r => setImmediate(r));
  screen.rerender({ data: { messages: [...messages], isStreaming: true } });

  let nodes = renderedNodes(screen);
  assert.deepEqual([...byTestId(nodes, 'page-scroll').props.listItemKeys], ['stream-message-u1', 'stream-live']);
  assert.equal(byTestId(nodes, 'stream-message-u1').text, 'Hi');
  assert.equal(byTestId(nodes, 'stream-live').text, 'Hello ');

  gate.resolve();
  await screen.settle();

  nodes = renderedNodes(screen);
  assert.deepEqual([...byTestId(nodes, 'page-scroll').props.listItemKeys], ['stream-message-u1', 'stream-message-a1']);
  assert.equal(byTestId(nodes, 'stream-live'), undefined, 'live bubble disappears once pending ends');
  assert.equal(byTestId(nodes, 'stream-message-a1').text, 'Hello world');
  assert.equal(byTestId(nodes, 'stream-error'), undefined);
});

test('stream page hands off partial output to history on cancel without showing an error', async () => {
  const gate = deferred();
  const messages = [];
  let screen;

  screen = await render(pageFile, {
    data: { messages, isStreaming: false },
    actions: {
      onConversation: () => ({ messages: messages.length }),
      onClear: () => {},
      async *onSend({ text }, { signal }) {
        messages.push({ id: 'u1', role: 'user', content: text });
        queueMicrotask(() => screen.rerender({ data: { messages: [...messages], isStreaming: true } }));
        let acc = '';
        try {
          acc += 'Part ';
          yield { type: 'token', token: 'Part ' };
          await gate.promise;
          if (signal.aborted) return;
          acc += 'never';
          yield { type: 'token', token: 'never' };
        } finally {
          messages.push({ id: 'a1', role: 'assistant', content: acc });
          queueMicrotask(() => screen.rerender({ data: { messages: [...messages], isStreaming: false } }));
        }
      },
    },
  }, { root });

  await screen.settle();
  screen.fire(screen.getByTestId('stream-input'), 'onInput', 'Stop me');
  screen.press(screen.getByTestId('stream-send'));
  await new Promise(r => setImmediate(r));
  screen.rerender({ data: { messages: [...messages], isStreaming: true } });

  let nodes = renderedNodes(screen);
  assert.equal(byTestId(nodes, 'stream-live').text, 'Part ');

  screen.press(screen.getByTestId('stream-stop'));
  gate.resolve();
  await screen.settle();

  nodes = renderedNodes(screen);
  assert.deepEqual([...byTestId(nodes, 'page-scroll').props.listItemKeys], ['stream-message-u1', 'stream-message-a1']);
  assert.equal(byTestId(nodes, 'stream-live'), undefined, 'live bubble disappears after cancel');
  assert.equal(byTestId(nodes, 'stream-message-a1').text, 'Part ');
  assert.equal(byTestId(nodes, 'stream-error'), undefined, 'cancel does not surface an error banner');
});

test('stream page clears live bubble, commits partial output, and shows banner on error', async () => {
  const gate = deferred();
  const messages = [];
  let screen;

  screen = await render(pageFile, {
    data: { messages, isStreaming: false },
    actions: {
      onConversation: () => ({ messages: messages.length }),
      onClear: () => {},
      async *onSend({ text }) {
        messages.push({ id: 'u1', role: 'user', content: text });
        queueMicrotask(() => screen.rerender({ data: { messages: [...messages], isStreaming: true } }));
        let acc = '';
        try {
          acc += 'Partial';
          yield { type: 'token', token: 'Partial' };
          await gate.promise;
          throw Object.assign(new Error('network lost'), { code: 'E_NETWORK' });
        } finally {
          messages.push({ id: 'a1', role: 'assistant', content: acc });
          queueMicrotask(() => screen.rerender({ data: { messages: [...messages], isStreaming: false } }));
        }
      },
    },
  }, { root });

  await screen.settle();
  screen.fire(screen.getByTestId('stream-input'), 'onInput', 'Fail me');
  screen.press(screen.getByTestId('stream-send'));
  await new Promise(r => setImmediate(r));
  screen.rerender({ data: { messages: [...messages], isStreaming: true } });

  let nodes = renderedNodes(screen);
  assert.equal(byTestId(nodes, 'stream-live').text, 'Partial');

  gate.resolve();
  await screen.settle();

  nodes = renderedNodes(screen);
  assert.deepEqual([...byTestId(nodes, 'page-scroll').props.listItemKeys], ['stream-message-u1', 'stream-message-a1']);
  assert.equal(byTestId(nodes, 'stream-live'), undefined, 'live bubble disappears after failure');
  assert.equal(byTestId(nodes, 'stream-message-a1').text, 'Partial');
  assert.ok(byTestId(nodes, 'stream-error'), 'error banner renders on stream failure');
});
