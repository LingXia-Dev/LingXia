import { test } from 'node:test';
import assert from 'node:assert/strict';
import { isSpinner, renderExample, renderPage } from '../testing/harness.mjs';
import { textOf } from '@lingxia/view/testing/wire';
// A wire prop as text, to match against: a structured one is its JSON.
const text = value => typeof value === 'string' ? value : JSON.stringify(value);

test('Reply: nothing to send, nothing to press; a draft wakes the button, and sending trims it and empties the field', async () => {
  const screen = await renderExample('Composer/Composer', 'Reply');
  const field = () => screen.getByTestId('reply');
  const send = () => screen.getByTestId('reply-send');
  assert.deepEqual([field().props.ariaLabel, field().props.rows, field().props.maxRows, send().props.ariaLabel, send().props.enabled], ['Message', 1, 5, 'Send', 0]);
  screen.type(field(), '   ');
  assert.equal(send().props.enabled, 0, 'spaces are not a message');
  screen.type(field(), '  Bring the tent  ');
  assert.notEqual(send().props.enabled, 0);
  screen.press(send());
  screen.getByText('Bring the tent');
  assert.equal(field().props.inputValue, '');
});

test('Reply: the keyboard\'s send key sends as the button does', async () => {
  const screen = await renderExample('Composer/Composer', 'Reply');
  screen.type(screen.getByTestId('reply'), 'Leaving now');
  screen.submit(screen.getByTestId('reply'));
  screen.getByText('Leaving now');
});

test('StateSending: the button is busy and takes no second send', async () => {
  const send = (await renderExample('Composer/Composer', 'StateSending')).getByTestId('sending-send');
  assert.equal(send.props.ariaBusy, 1);
});

test('Stoppable: while sending the button is Stop and stops; then it sends again', async () => {
  const screen = await renderExample('Composer/Composer', 'Stoppable');
  const button = () => screen.getByTestId('stoppable-send');
  assert.deepEqual([button().props.ariaLabel, button().props.ariaBusy, button().props.enabled], ['Stop', undefined, undefined]);
  screen.press(button());
  screen.getByText('Stopped');
  assert.equal(button().props.ariaLabel, 'Send');
  screen.type(screen.getByTestId('stoppable'), 'And the rest?');
  screen.press(button());
  screen.getByText('Writing a reply…');
});

// The composer's surface, the editor's place, and the measured line, found from the editor.
const partsOf = (screen, id) => {
  const editor = screen.getByTestId(id);
  const field = editor.parent;
  const surface = field.parent;
  const line = surface.children[surface.children.length - 1].children[0];
  return { editor, field, surface, line, send: screen.getByTestId(`${id}-send`) };
};
const isStacked = (screen, id) => partsOf(screen, id).field.props.gridColumnSpan === 3 || /span 3/.test(text(JSON.stringify(partsOf(screen, id).field.props)));

test('Reply: one surface holds the text and the button; the editor has no box of its own', async () => {
  const screen = await renderExample('Composer/Composer', 'Reply');
  const { editor, surface, send } = partsOf(screen, 'reply');
  assert.equal(surface.props.borderWidth ?? surface.props.borderTopWidth, 1, 'the surface draws the edge');
  assert.equal(editor.props.borderWidth ?? 0, 0, 'the editor draws none');
  assert.equal(editor.props.paddingTop ?? 0, 0, 'no inset on the editor: its height is a whole number of lines');
  assert.equal(send.parent, surface, 'the send button is inside the same surface');
});

test('Reply: a draft that fits beside the button stays one row; one that does not is stacked, and a new line always is', async () => {
  const screen = await renderExample('Composer/Composer', 'Reply');
  const sizes = line => {
    const { surface, line: measured } = partsOf(screen, 'reply');
    screen.layout(surface, { width: 320, height: 40 });
    screen.layout(partsOf(screen, 'reply').line, { width: line, height: 22 });
    return measured;
  };
  assert.equal(isStacked(screen, 'reply'), false, 'empty: one row');
  screen.type(partsOf(screen, 'reply').editor, 'Leaving at eight');
  sizes(120);
  assert.equal(isStacked(screen, 'reply'), false, '120 pt of text beside a 40 pt button in 320 pt');
  sizes(260);
  assert.equal(isStacked(screen, 'reply'), true, '260 pt of text does not fit beside the button');
  sizes(120);
  assert.equal(isStacked(screen, 'reply'), false, 'and back when it fits again');
  screen.type(partsOf(screen, 'reply').editor, 'One\nTwo');
  assert.equal(isStacked(screen, 'reply'), true, 'a second line is stacked whatever its width');
});

test('the editor is the same element in both forms, so the caret is kept', async () => {
  const screen = await renderExample('Composer/Composer', 'Reply');
  const before = partsOf(screen, 'reply').surface.children.map(child => child.tag);
  screen.type(partsOf(screen, 'reply').editor, 'One\nTwo');
  assert.deepEqual(partsOf(screen, 'reply').surface.children.map(child => child.tag), before, 'the same children in the same order');
});

test('Attached: what is attached sits inside the surface over the text, and can be removed', async () => {
  const screen = await renderExample('Composer/Composer', 'Attached');
  const { surface } = partsOf(screen, 'attached');
  assert.equal(isStacked(screen, 'attached'), true);
  assert.ok(JSON.stringify(surface.children[0]).includes('Route.gpx'), 'the first row of the surface');
  screen.press(screen.queryAll(node => node.props.ariaLabel === 'Remove Route.gpx')[0]);
  assert.equal(screen.queryAll(node => node.text === 'Route.gpx').length, 0);
  screen.getByText('Packing list.pdf');
});

test('the send button is concentric with the box: its corner is the box\'s less the padding', async () => {
  const screen = await renderExample('Composer/Composer', 'Reply');
  const send = screen.getByTestId('reply-send');
  const box = screen.queryAll(node => node.children.includes(send))[0];
  assert.deepEqual([box.props.radius, box.props.paddingTop], [14, 6]);
  assert.equal(send.props.radius, box.props.radius - box.props.paddingTop, 'derived from the box, so a pack with other corners stays concentric');
});

test('Triggers: a word starting with @ lists people at the caret, narrowed by what follows; Return puts the active one in', async () => {
  const screen = await renderExample('Composer/Composer', 'Triggers');
  const field = () => screen.getByTestId('prompt');
  screen.type(field(), 'Ask @k');
  screen.selectText(field(), 6);
  screen.getByTestId('prompt-suggestion-kai');
  assert.throws(() => screen.getByTestId('prompt-suggestion-noor'), 'only the matches');
  screen.key(field(), 'Enter');
  assert.equal(field().props.inputValue, 'Ask @Kai Chen ');
});

test('Triggers: a suggestion chosen mid-draft leaves the caret right after it, not at the end', async () => {
  const screen = await renderExample('Composer/Composer', 'Triggers');
  const field = () => screen.getByTestId('prompt');
  screen.type(field(), 'Ask @k today');
  screen.selectText(field(), 6);
  screen.key(field(), 'Enter');
  assert.equal(field().props.inputValue, 'Ask @Kai Chen  today');
  assert.deepEqual([...field().props.selectionRequest.slice(1, 3)], ['Ask @Kai Chen '.length, 'Ask @Kai Chen '.length]);
});

test('Triggers: the arrow keys move through the list; Escape closes it until the caret leaves the word', async () => {
  const screen = await renderExample('Composer/Composer', 'Triggers');
  const field = () => screen.getByTestId('prompt');
  screen.type(field(), '/');
  screen.selectText(field(), 1);
  screen.getByTestId('prompt-suggestion-summarize');
  screen.key(field(), 'ArrowDown');
  // The editor keeps focus and points a screen reader at the suggestion the arrows reached.
  const reached = screen.getByTestId('prompt-suggestion-translate').props.elementId;
  assert.equal(field().props.ariaActiveDescendant, reached);
  assert.equal(field().props.ariaControls, reached.replace(/-1$/, ''));
  screen.key(field(), 'Enter');
  assert.equal(field().props.inputValue, '/translate ');
  assert.equal(field().props.ariaActiveDescendant, undefined, 'nothing to point at once the list closes');
  screen.type(field(), 'x /');
  screen.selectText(field(), 3);
  screen.key(field(), 'Escape');
  assert.throws(() => screen.getByTestId('prompt-suggestion-summarize'), 'closed');
});

test('Triggers: a command can act instead of inserting; a / inside a word opens nothing', async () => {
  const screen = await renderExample('Composer/Composer', 'Triggers');
  const field = () => screen.getByTestId('prompt');
  screen.type(field(), '/cl');
  screen.selectText(field(), 3);
  screen.press(screen.getByTestId('prompt-suggestion-clear'));
  assert.equal(field().props.inputValue, '');
  screen.getByText('Started a new conversation');
  screen.type(field(), 'and/or');
  screen.selectText(field(), 4);
  assert.throws(() => screen.getByTestId('prompt-suggestion-summarize'));
});

test('Triggers: the end actions sit before the send button, in its place', async () => {
  const screen = await renderExample('Composer/Composer', 'Triggers');
  const send = screen.getByTestId('prompt-send');
  const dictate = () => screen.getByTestId('prompt-dictate');
  const row = screen.queryAll(node => (node.children ?? []).includes(dictate()))[0];
  assert.ok(row.children.indexOf(dictate()) < row.children.indexOf(send), 'before send, in one row');
  assert.equal(dictate().props.ariaLabel, 'Dictate');
  screen.press(dictate());
  screen.getByText('Listening');
  assert.equal(dictate().props.ariaLabel, 'Stop dictation', 'named for what a press does now');
  assert.equal(dictate().props.background, 'accent-soft', 'lit while it listens');
  screen.press(dictate());
  screen.getByText('Stopped listening');
  assert.equal(dictate().props.ariaLabel, 'Dictate');
});

// The app can report a change long after the press that asked for it.
const renderDictation = (data = {}, env = {}) => renderPage(`
  import { Composer } from '@liulidesign/core/Composer';
  import { useLocal } from '@lingxia/view';
  export function render({ data }) {
    const draft = useLocal('Meet me');
    const log = useLocal('');
    const note = word => log.set(log.value + word + ' ');
    return <page>
      {!data.hidden && <Composer bind={draft} label="Message" data-testid="message"
        onSubmit={({ text, pasted }) => { note(text + '/' + pasted.join()); draft.set(''); }}
        longPasteLength={5} disabled={data.disabled} sending={data.sending} onStop={() => note('stop reply')}
        startContent={data.actions ? <button data-testid="start" onClick={() => note('attach')}>Attach</button> : undefined}
        endContent={data.actions ? <button data-testid="end" onClick={() => note('mode')}>Mode</button> : undefined}
        attachments={data.actions ? <button data-testid="file" onClick={() => note('open')}>File</button> : undefined}
        dictation={data.absent ? undefined : {
          status: data.status ?? 'idle',
          onStart: () => note('start'),
          onStop: () => note('stop'),
          onCancel: data.noCancel ? undefined : () => note('cancel'),
        }} />}
      <text data-testid="log">{log.value}</text>
    </page>;
  }`, { data, env });

const mic = screen => screen.getByTestId('message-dictate');
const logOf = screen => textOf(screen.getByTestId('log')).trim();

test('dictation: the microphone lights only while listening and each press asks for one action', async () => {
  const screen = await renderDictation();
  const look = () => {
    const { props, children } = mic(screen);
    return [props.ariaLabel, props.ariaBusy, props.background, props.color, children.some(isSpinner)];
  };
  assert.deepEqual(look(), ['Dictate', undefined, '#00000000', 'text', false]);
  screen.press(mic(screen));
  screen.press(mic(screen));
  screen.rerender({ data: { status: 'listening' } });
  assert.deepEqual(look(), ['Stop dictation', undefined, 'accent-soft', 'accent', false]);
  screen.press(mic(screen));
  screen.rerender({ data: { status: 'recognizing' } });
  assert.deepEqual(look(), ['Cancel dictation', 1, '#00000000', 'accent', true]);
  screen.advance(500);
  screen.press(mic(screen), { source: 'keyboard' });
  assert.equal(logOf(screen), 'start start stop cancel');
});

test('dictation: without cancel the busy button keeps focus and ignores presses', async () => {
  const screen = await renderDictation({ status: 'listening', noCancel: true });
  const hint = mic(screen).props.interestFor;
  screen.rerender({ data: { status: 'recognizing' } });
  screen.advance(600);
  screen.press(mic(screen), { source: 'keyboard' });
  const { ariaLabel, ariaBusy, enabled, keepFocus, interestFor } = mic(screen).props;
  assert.deepEqual([ariaLabel, ariaBusy, enabled, keepFocus, interestFor], ['Recognizing speech', 1, undefined, 1, hint]);
  assert.equal(logOf(screen), '');
});

test('dictation: the names follow the language and the spinner stands still with reduced motion', async () => {
  const screen = await renderDictation({}, { language: 'zh-CN', reducedMotion: true });
  assert.equal(mic(screen).props.ariaLabel, '语音输入');
  screen.rerender({ data: { status: 'listening' } });
  assert.equal(mic(screen).props.ariaLabel, '停止语音输入');
  screen.rerender({ data: { status: 'recognizing', noCancel: true } });
  assert.equal(mic(screen).props.ariaLabel, '正在识别语音');
  const [mark] = mic(screen).children;
  assert.equal(mark.tag, 'view');
  assert.equal(mark.props.animation, undefined);
  screen.advance(500);
  screen.rerender({ data: { noCancel: false } });
  assert.equal(mic(screen).props.ariaLabel, '取消语音输入');
  screen.press(mic(screen));
  assert.equal(logOf(screen), 'cancel', 'the wait started before cancel became available');
});

test('dictation: cancel ignores a second tap at 200 ms and works at 600 ms from recognition', async () => {
  const screen = await renderDictation({ status: 'listening' });
  screen.press(mic(screen));
  screen.advance(900);
  for (const before of ['stop', 'stop cancel']) {
    screen.rerender({ data: { status: 'recognizing' } });
    screen.advance(200);
    assert.notEqual(mic(screen).props.enabled, 0);
    screen.press(mic(screen));
    assert.equal(logOf(screen), before);
    screen.type(screen.getByTestId('message'), 'Still typing');
    screen.advance(400);
    screen.press(mic(screen));
    assert.equal(logOf(screen), before + ' cancel');
    screen.rerender({ data: { status: 'idle' } });
  }
});

test('dictation: the guard ends on unmount, on leaving recognition or after 500 ms', async () => {
  const screen = await renderDictation({ status: 'recognizing' });
  screen.advance(100);
  screen.rerender({ data: { hidden: true } });
  assert.equal(screen.host.__lingxiaTimerDue(), -1);
  screen.rerender({ data: { hidden: false } });
  screen.advance(400);
  screen.press(mic(screen));
  assert.equal(logOf(screen), '');
  screen.rerender({ data: { status: 'idle' } });
  assert.equal(screen.host.__lingxiaTimerDue(), -1);
  screen.rerender({ data: { status: 'recognizing' } });
  screen.advance(500);
  assert.equal(screen.host.__lingxiaTimerDue(), -1);
});

test('dictation: Send and Return keep the draft and held paste until idle, then either sends', async () => {
  const screen = await renderDictation();
  const field = () => screen.getByTestId('message');
  const send = () => screen.getByTestId('message-send');
  screen.paste(field(), { text: 'notes' });
  for (const status of ['listening', 'recognizing']) {
    screen.rerender({ data: { status } });
    assert.equal(send().props.enabled, 0);
    assert.throws(() => screen.press(send()), /has no onClick/);
    screen.key(field(), 'Enter');
    assert.equal(logOf(screen), '');
    assert.equal(field().props.inputValue, 'Meet me');
    screen.getByTestId('message-pasted-0');
  }
  screen.rerender({ data: { status: 'idle' } });
  assert.equal(logOf(screen), '');
  screen.press(send());
  assert.equal(logOf(screen), 'Meet me/notes');
  screen.type(field(), 'Now');
  screen.key(field(), 'Enter');
  assert.equal(logOf(screen), 'Meet me/notes Now/');
});

test('dictation: stopping a reply and dictating the next message are independent', async () => {
  const screen = await renderDictation({ sending: true });
  screen.press(mic(screen));
  screen.rerender({ data: { status: 'listening' } });
  screen.press(mic(screen));
  screen.rerender({ data: { status: 'recognizing' } });
  screen.press(screen.getByTestId('message-send'));
  assert.equal(logOf(screen), 'start stop stop reply');
});

test('Dictation: typing while recognizing stays when the last words arrive', async () => {
  const screen = await renderExample('Composer/Composer', 'Dictation');
  const field = () => screen.getByTestId('dictation');
  screen.press(screen.getByTestId('dictation-dictate'));
  screen.press(screen.getByTestId('dictation-dictate'));
  screen.type(field(), 'Perfect. ');
  screen.advance(1200);
  assert.equal(field().props.inputValue, 'Perfect. See you at eight.');
  assert.equal(field().props.selectionRequest[1], field().props.inputValue.length);
  assert.notEqual(screen.getByTestId('dictation-send').props.enabled, 0);
});

test('dictation: a disabled composer can still stop a live microphone and cancel recognition', async () => {
  const screen = await renderDictation({ status: 'listening', actions: true });
  screen.paste(screen.getByTestId('message'), { text: 'notes' });
  screen.rerender({ data: { disabled: true } });
  const { editor, surface, send } = partsOf(screen, 'message');
  assert.deepEqual([surface.props.background, surface.props.borderColor], ['text/5', 'text/8']);
  assert.equal(surface.props.stateStyles?.focusWithin, undefined, 'focusing Stop leaves the surface dim');
  assert.ok(mic(screen).props.stateStyles.focusVisible.ring);
  assert.deepEqual([editor.props.enabled, send.props.enabled], [0, 0]);
  for (const id of ['start', 'end', 'file']) {
    const { inert, opacity } = screen.getByTestId(id).parent.props;
    assert.deepEqual([inert, opacity], [1, 0.4], `${id} is off and looks it`);
  }
  assert.equal(screen.getByTestId('message-pasted-0-remove').props.enabled, 0);
  assert.equal(mic(screen).props.background, 'accent-soft');
  screen.press(mic(screen));
  screen.rerender({ data: { status: 'recognizing' } });
  screen.advance(500);
  screen.press(mic(screen));
  assert.equal(logOf(screen), 'stop cancel');
  screen.rerender({ data: { status: 'idle' } });
  assert.equal(mic(screen).props.enabled, 0);
});

test('dictation: one hidden status line announces each recognition once and clears', async () => {
  const screen = await renderDictation({ absent: true });
  const read = () => {
    const lines = screen.queryAll(node => node.props.role === 'status');
    assert.equal(lines.length, 1);
    const [line] = lines;
    assert.equal(line.parent.children[1], line);
    assert.equal(line.parent, partsOf(screen, 'message').surface.parent);
    const { position, width, height, opacity, pointerEvents, ariaHidden } = line.props;
    assert.deepEqual([position, width, height, opacity, pointerEvents, ariaHidden], ['absolute', 1, 1, 0, 'none', undefined]);
    return textOf(line);
  };
  assert.equal(read(), '');
  screen.rerender({ data: { absent: false, status: 'listening' } });
  assert.equal(read(), '');
  for (const noCancel of [false, true]) {
    screen.rerender({ data: { status: 'recognizing', noCancel } });
    assert.equal(read(), 'Recognizing speech');
    screen.type(screen.getByTestId('message'), 'A second line\nhere');
    screen.advance(600);
    assert.equal(read(), 'Recognizing speech');
    screen.rerender({ data: { status: 'idle' } });
    assert.equal(read(), '');
  }
});

test('dictation: the square and row hold at either side of the one-line limit', async () => {
  const screen = await renderDictation();
  const parts = () => partsOf(screen, 'message');
  screen.layout(parts().surface, { width: 320, height: 54 });
  screen.layout(mic(screen).parent, { width: 84, height: 40 });
  for (const width of [208, 209]) {
    screen.layout(parts().line, { width, height: 22 });
    for (const status of ['idle', 'listening', 'recognizing']) {
      screen.rerender({ data: { status } });
      assert.deepEqual([mic(screen).props.width, mic(screen).props.height], [40, 40]);
      assert.equal(mic(screen).parent, parts().send.parent);
      assert.equal(isStacked(screen, 'message'), width > 208);
    }
  }
});

test('Attached: a long paste becomes a block beside the draft that previews, removes, and is sent with it', async () => {
  const screen = await renderExample('Composer/Composer', 'Attached');
  const field = () => screen.getByTestId('attached');
  const log = Array.from({ length: 40 }, (_, line) => `line ${line + 1}: ${'x'.repeat(30)}`).join('\n');
  assert.equal(screen.paste(field(), { text: 'short' }).prevented, false, 'a short paste goes into the text');
  assert.equal(screen.paste(field(), { text: log }).prevented, true);
  assert.equal(screen.paste(field(), { text: log }).prevented, true);
  const block = () => screen.getByTestId('attached-pasted-0');
  assert.equal(screen.queryAll(node => node.testId?.startsWith('attached-pasted-') && !node.testId.endsWith('-remove')).length, 2, 'one block for each paste');
  assert.ok(textOf(block()).includes('Pasted text, 40 lines'));
  screen.press(screen.queryAll(node => node.tag === 'button' && node.props.ariaLabel === 'Pasted text, 40 lines')[0]);
  assert.equal(screen.getByTestId('attached-preview').props.ariaLabel, 'Pasted text');
  assert.ok(screen.getByText(log), 'the preview shows it as pasted');
  screen.press(screen.getByTestId('attached-preview-close'));
  screen.press(screen.getByTestId('attached-pasted-1-remove'));
  assert.equal(screen.queryAll(node => node.testId === 'attached-pasted-1').length, 0);
  screen.press(screen.getByTestId('attached-send'));
  assert.ok(screen.getByText('Sent “The route and the packing list.short” with 2 files and 1 pasted'));
  assert.equal(screen.queryAll(node => node.testId === 'attached-pasted-0').length, 0, 'sent blocks clear themselves');
});

test('Attached: a pasted picture or dropped files are attached, not typed, and the surface lights under a drag', async () => {
  const screen = await renderExample('Composer/Composer', 'Attached');
  const field = () => screen.getByTestId('attached');
  const surface = () => partsOf(screen, 'attached').surface;
  assert.equal(screen.paste(field(), { text: 'Screenshot.png', files: ['Screenshot.png'] }).prevented, true);
  assert.equal(field().props.inputValue, 'The route and the packing list.', 'the file name is not typed');
  screen.getByText('Screenshot.png');
  const plain = surface().props.background;
  screen.dragOver(surface());
  assert.notDeepEqual(surface().props.background, plain, 'the drag lights the surface');
  screen.drop(surface(), ['Itinerary.pdf', 'Map.png']);
  assert.deepEqual(surface().props.background, plain);
  screen.getByText('Itinerary.pdf');
  screen.getByText('Map.png');
  assert.equal(screen.paste(field(), { text: 'just words' }).prevented, false, 'text alone still goes in');
});

test('onAttach says how the files came and whether some were left out, on Composer and FileInput alike', async () => {
  const screen = await renderPage(`
    import { Composer } from '@liulidesign/core/Composer';
    import { FileInput } from '@liulidesign/core/FileInput';
    import { useLocal } from '@lingxia/view';
    export function render() {
      const seen = useLocal(''), draft = useLocal('');
      const note = event => seen.set(seen.value + event.reason + ':' + event.files.length + ':' + event.omitted.join('') + ';');
      return <page>
        <Composer bind={draft} label="Message" onSubmit={() => {}} onAttach={note} data-testid="c" />
        <FileInput label="Files" files={[]} onPick={() => {}} onRemove={() => {}} onAttach={note} data-testid="f" />
        <text data-testid="seen">{seen.value}</text>
      </page>;
    }`);
  screen.paste(screen.getByTestId('c'), { text: 'a.png', files: ['a.png'] });
  screen.drop(screen.queryAll(n => n.props.onDrop)[1], ['b.pdf', 'c.pdf'], { omitted: true });
  await screen.settle();
  assert.equal(textOf(screen.getByTestId('seen')), 'paste:1:;drop:2:files;');
});
