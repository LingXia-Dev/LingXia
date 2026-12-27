import { test } from 'node:test';
import assert from 'node:assert/strict';
import { renderPage } from '../testing/harness.mjs';

for (const component of ['TextInput', 'TextArea']) for (const binding of ['bind={text}', 'value={text.value} onChange={next => text.set(next)}']) {
  test(`${component} ${binding.split('=')[0]}: the app hears each editing command and can take it`, async () => {
    const screen = await renderPage(`
      import { useLocal } from '@lingxia/view';
      import { ${component} } from '@liulidesign/core/${component}';
      export function render() {
        const text = useLocal('ab'), heard = useLocal('');
        const take = name => event => { event.preventDefault(); heard.set(heard.value + name + ' '); };
        return <page>
          <${component} label="Note" data-testid="note" ${binding} onPaste={take('paste')} onCopy={take('copy')} onCut={take('cut')}
            onUndo={take('undo')} onRedo={take('redo')} onSelectAll={take('all')} canUndo canRedo={false} canCopy />
          <text data-testid="heard">{heard.value}</text>
        </page>;
      }`);
    const note = () => screen.getByTestId('note');
    const selection = { start: 0, end: 2 };
    assert.deepEqual(screen.paste(note(), { text: 'x', selection }), { prevented: true });
    for (const command of ['copy', 'cut', 'undo', 'redo', 'selectAll']) assert.deepEqual(screen[command](note(), { selection }), { prevented: true }, command);
    assert.equal(screen.getByTestId('heard').text, 'paste copy cut undo redo all ');
    assert.equal(note().props.inputValue, 'ab');
    assert.deepEqual([note().props.canUndo, note().props.canRedo, note().props.canCopy], [1, 0, 1]);
  });
}
