import { test } from 'node:test';
import assert from 'node:assert/strict';
import { h, prepare, commit, reset, configureActions, createView, useAction, useRead, useChannel, useConfirmLeave, useVideo, useWebView, useView, useLocal, useEditor } from '../src/internal.js';

test('a hook returns the same object from its call site on every render, its fields live', () => {
  reset();
  configureActions({ __names: ['save', 'feed', 'talk'], __modes: { save: 'call', feed: 'stream', talk: 'call' } });
  const view = createView({}, {});
  const seen = [];
  let bump;
  const page = () => {
    const n = useLocal(0), note = useLocal('');
    bump = () => n.set(n.value + 1);
    const { actions } = useView();
    seen.push({
      view: useView(),
      read: useRead(actions.save),
      action: useAction(actions.save),
      stream: useAction(actions.feed, { onData() {} }),
      channel: useChannel(actions.talk),
      leave: useConfirmLeave({ enabled: false }),
      video: useVideo(),
      web: useWebView(),
      editor: useEditor(),
    });
    return h('page', {}, h('text', {}, String(n.value)), h('input', { ref: seen.at(-1).editor, bind: note, 'aria-label': 'Note' }));
  };
  prepare(page, view); commit();
  bump();
  prepare(page, view); commit();
  const [first, second] = seen;
  for (const name of Object.keys(first)) assert.equal(second[name], first[name], name);
  assert.equal(second.action.run, first.action.run, 'methods keep their identity');
  assert.equal(second.read.reload, first.read.reload);
  assert.equal(first.action.status, 'idle', 'fields read the current state');
});
