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

test('both text fields pass composition changes through to the page', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { TextInput } from '@liulidesign/core/TextInput';
    import { TextArea } from '@liulidesign/core/TextArea';
    export function render() {
      const text = useLocal(''), log = useLocal('');
      const change = (value, event) => { text.set(value); log.set(log.value + value + '/' + event.composing + ' '); };
      return <page>
        <TextInput label="Name" data-testid="name" value={text.value} onChange={change} />
        <TextArea label="Note" data-testid="note" bind={text} onChange={change} />
        <text data-testid="log">{log.value}</text>
      </page>;
    }`);
  for (const id of ['name', 'note']) {
    screen.type(screen.getByTestId(id), 'ni', { composing: true });
    screen.type(screen.getByTestId(id), '你');
  }
  assert.equal(screen.getByTestId('log').text, 'ni/true 你/false ni/true 你/false ');
});

test('finishing a word as typed asks once for each query, and the draft may still be refused', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { Combobox } from '@liulidesign/core/Combobox';
    import { Tokenizer } from '@liulidesign/core/Tokenizer';
    import { Composer } from '@liulidesign/core/Composer';
    export function render() {
      const text = useLocal(''), log = useLocal('');
      const note = value => log.set(log.value + '[' + value + ']');
      return <page>
        <Combobox label="Item" data-testid="item" value={null} onChange={() => {}} items={[]} onQueryChange={note} />
        <Tokenizer label="Tags" data-testid="tags" value={[]} onChange={() => {}} onQueryChange={note} />
        <Composer label="Draft" data-testid="draft" bind={text} onChange={note} onSubmit={() => {}} />
        <text data-testid="log">{log.value}</text>
      </page>;
    }`, { env: { pointer: 'fine' } });
  for (const id of ['item', 'tags', 'draft']) {
    screen.type(screen.getByTestId(id), id, { composing: true });
    screen.type(screen.getByTestId(id), id);
  }
  assert.equal(screen.getByTestId('log').text, '[item][tags][draft][draft]');
});

test('a bound page can refuse the finished word in every field', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { TextInput } from '@liulidesign/core/TextInput';
    import { SearchField } from '@liulidesign/core/SearchField';
    import { Composer } from '@liulidesign/core/Composer';
    export function render() {
      const a = useLocal('abc'), b = useLocal('abc'), c = useLocal('abc');
      const short = cell => value => cell.set(value.slice(0, 3));
      return <page>
        <TextInput label="Name" data-testid="name" bind={a} onChange={short(a)} />
        <SearchField label="Find" data-testid="find" bind={b} onChange={short(b)} />
        <Composer label="Draft" data-testid="draft" bind={c} onChange={short(c)} onSubmit={() => {}} />
        <text data-testid="log">{a.value + ' ' + b.value + ' ' + c.value}</text>
      </page>;
    }`);
  for (const id of ['name', 'find', 'draft']) {
    screen.type(screen.getByTestId(id), 'abcn', { composing: true });
    screen.type(screen.getByTestId(id), 'abcn');
  }
  assert.equal(screen.getByTestId('log').text, 'abc abc abc');
});

test('text a cleared search field hears again is searched again', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { SearchField } from '@liulidesign/core/SearchField';
    export function render() {
      const text = useLocal(''), log = useLocal('');
      return <page>
        <SearchField label="Find" data-testid="find" value={text.value} onChange={text.set} searchDelayMs={0} onSearch={value => log.set(log.value + '[' + value + ']')} />
        <button data-testid="reset" aria-label="Reset" onClick={() => text.set('')} />
        <text data-testid="log">{log.value}</text>
      </page>;
    }`);
  screen.type(screen.getByTestId('find'), 'ok', { composing: true });
  screen.advance(1);
  screen.press(screen.getByTestId('reset'));
  screen.type(screen.getByTestId('find'), 'ok');
  screen.advance(1);
  assert.equal(screen.getByTestId('log').text, '[ok][ok]');
});

test('picking the word being composed keeps the list closed when it finishes', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { Combobox } from '@liulidesign/core/Combobox';
    export function render() {
      const city = useLocal(null), log = useLocal('');
      return <page>
        <Combobox label="City" data-testid="city" value={city.value} onChange={city.set} onQueryChange={text => log.set(log.value + '[' + text + ']')} items={[{ value: 'b', label: 'Berlin' }]} />
        <text data-testid="log">{log.value}</text>
      </page>;
    }`, { env: { pointer: 'fine' } });
  screen.type(screen.getByTestId('city'), 'Berlin', { composing: true });
  screen.press(screen.queryAll(node => node.props.role === 'option' || node.props.accessibilityRole === 'option' || /option|-b$/.test(node.testId ?? ''))[0]);
  screen.type(screen.getByTestId('city'), 'Berlin');
  assert.equal(screen.getByTestId('log').text, '[Berlin][]', 'the pick resets the query, and nothing asks again');
});
