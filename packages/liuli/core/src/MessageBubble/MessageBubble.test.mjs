import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample, renderPage } from '../testing/harness.mjs';

const lineOf = row => row.children[0];
const bubbleOf = row => lineOf(row).children.at(-1).children.find(node => node.props.background !== undefined);

test('Exchange: theirs at the start on a quiet tint with a name; mine at the end in the accent\'s soft step', async () => {
  const screen = await renderExample('MessageBubble/MessageBubble', 'Exchange');
  const [theirs, mine] = [screen.getByTestId('theirs'), screen.getByTestId('mine')];
  assert.deepEqual([lineOf(theirs).props.justify, bubbleOf(theirs).props.background, textOf(lineOf(theirs).children[1].children[0])], ['start', 'text/6', 'Kai Chen']);
  assert.deepEqual([lineOf(mine).props.justify, bubbleOf(mine).props.background, bubbleOf(mine).props.color], ['end', 'accent-soft', 'on-accent-soft']);
});

test('Exchange: a bubble takes at most four fifths of the row and 520 px, and a long address breaks', async () => {
  const row = (await renderExample('MessageBubble/MessageBubble', 'Exchange')).getByTestId('long');
  const bubble = bubbleOf(row);
  assert.deepEqual([lineOf(row).children.at(-1).props.maxWidthPercent, bubble.props.maxWidth], [80, 520]);
  assert.equal(bubble.children[0].props.overflowWrap, 'anywhere');
  assert.equal(bubble.children[0].props.userSelect, 'text', 'its words can be selected and copied');
});

test('States: a failed message says so in words with an error mark, and offers another try', async () => {
  const screen = await renderExample('MessageBubble/MessageBubble', 'States');
  const failed = screen.getByTestId('failed');
  const meta = failed.children.at(-1);
  assert.deepEqual([meta.children[0].tag, textOf(meta.children[1]), bubbleOf(failed).props.borderColor], ['vector', 'Not sent', undefined], 'no red edge on the bubble: the mark and the words say it');
  screen.press(screen.getByTestId('retry'));
  screen.getByText('Not sent, tried 2 times');
});

test('streaming: plain lines while it is written, then no word left alone', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { MessageBubble } from '@liulidesign/core/MessageBubble';
    export function render() {
      const streaming = useLocal(true);
      return <page>
        <button data-testid="done" onClick={() => streaming.set(false)}><text>Done</text></button>
        <MessageBubble text="On its way" streaming={streaming.value} />
      </page>;
    }`);
  const wrap = () => screen.getByText('On its way').props.textWrap;
  assert.equal(wrap(), 'wrap');
  await screen.press(screen.getByTestId('done'));
  assert.equal(wrap(), 'pretty');
});

test('Reasoning: one line that opens and closes its text; while streaming it reports busy', async () => {
  const screen = await renderExample('MessageBubble/MessageBubble', 'Reasoning');
  const toggle = screen.getByTestId('reasoning');
  assert.equal(toggle.props.ariaLabel, 'Thought for 8 seconds');
  assert.equal(toggle.props.ariaExpanded, 1);
  screen.press(toggle);
  assert.equal(screen.getByTestId('reasoning').props.ariaExpanded, 0);
  const thinking = screen.getByTestId('thinking');
  assert.equal(thinking.props.ariaExpanded, 0);
  assert.ok(thinking.props.ariaBusy ?? thinking.props.busy ?? thinking.props.ariaBusy, 'busy while streaming');
});

test('ToolCalls: each step is named by its label and where it stands; one with details opens, one waiting asks to be allowed', async () => {
  const screen = await renderExample('MessageBubble/MessageBubble', 'ToolCalls');
  const searched = screen.getByTestId('searched');
  assert.deepEqual([searched.props.ariaLabel, searched.props.ariaExpanded], ["Searched the notes for 'packing list', done, 3 results", 0]);
  screen.press(searched);
  assert.equal(screen.getByTestId('searched').props.ariaExpanded, 1);
  const tests = screen.getByTestId('tests');
  assert.equal(tests.props.ariaLabel, 'npm test, failed, 4.2 s');
  screen.getByText('Failed');
  const forecast = screen.getByTestId('forecast');
  assert.equal(forecast.props.ariaExpanded, undefined, 'no details, so nothing to open');
  assert.ok(forecast.props.ariaBusy ?? forecast.props.busy ?? forecast.props.ariaBusy, 'busy while running');
  assert.equal(screen.getByTestId('delete').props.ariaLabel, 'Delete 3 old drafts in Notes, waiting for your answer');
  screen.getByTestId('delete-details');
  assert.equal(textOf(screen.getByTestId('delete-allow')), 'Delete 3 drafts');
  screen.press(screen.getByTestId('delete-deny'));
  assert.equal(screen.getByTestId('delete').props.ariaLabel, 'Delete 3 old drafts in Notes, denied');
  screen.getByText('Denied');
  assert.throws(() => screen.getByTestId('delete-allow'), 'answered, the buttons go');
});

test('ToolCalls: in Chinese, the state is read in the page\'s language', async () => {
  const screen = await renderExample('MessageBubble/MessageBubble', 'ToolCalls', { env: { language: 'zh-CN' } });
  assert.equal(screen.getByTestId('tests').props.ariaLabel, 'npm test，失败，4.2 s');
  assert.equal(textOf(screen.getByTestId('delete-deny')), '拒绝');
});

test('Tokens: a word after its character is a token, trailing punctuation and addresses aside; one with onClick is a link', async () => {
  const screen = await renderExample('MessageBubble/MessageBubble', 'Tokens');
  const tokensIn = id => {
    const root = screen.getByTestId(id);
    const out = [];
    const walk = node => { if (node.tag === 'link' || (node.tag === 'span' && node.props.fontWeight !== undefined)) out.push([node.tag, textOf(node)]); (node.children ?? []).forEach(walk); };
    walk(root);
    return out;
  };
  assert.deepEqual(tokensIn('mention'), [['link', '@Ana.Lima'], ['span', '#weekend-trip'], ['span', '/summarize'], ['link', '@sam_ortiz']]);
  assert.deepEqual(tokensIn('reply'), [['link', '@Kai']], 'an email address is not a mention');
  assert.equal(textOf(screen.getByTestId('mention')).includes('#weekend-trip? Then'), true, 'the text reads on unchanged');
  screen.press(screen.getByTestId('mention-token-3'));
  assert.ok(screen.getByText('Opened @sam_ortiz'));
  screen.press(screen.getByTestId('mention-token-0'));
  assert.ok(screen.getByText('Opened @Ana.Lima'));
});

test('Links: with onLinkClick, bare web and e-mail addresses are links, trailing punctuation aside; a mention stays a token', async () => {
  const screen = await renderExample('MessageBubble/MessageBubble', 'Links');
  const linksIn = id => screen.getByTestId(id).children.flatMap(function walk(node) { return [...(node.tag === 'link' ? [textOf(node)] : []), ...(node.children ?? []).flatMap(walk)]; });
  assert.deepEqual(linksIn('links'), ['www.ferries.example/summer', 'desk@ferries.example']);
  assert.deepEqual(linksIn('links-reply'), ['https://ferries.example/summer?day=sat']);
  assert.ok(textOf(screen.getByTestId('links')).endsWith('@Ana the ferry times are at www.ferries.example/summer, or mail desk@ferries.example.'), 'the text reads on unchanged');
  assert.equal(screen.queryAll(node => node.tag === 'span' && textOf(node) === '@Ana').length, 1, 'the mention is a token');
  const mail = screen.queryAll(node => node.tag === 'link' && textOf(node).includes('ferries.example') && textOf(node).includes('@'));
  assert.deepEqual(mail.map(node => [textOf(node), node.children.length]), [['desk@ferries.example', 0]], 'an e-mail address is one run, drawn as one link');
  assert.equal(screen.queryAll(node => node.tag === 'span' && textOf(node).includes('ferries')).length, 0, 'and never a mention, with an @ token present');
  screen.press(screen.getByTestId('links-link-1'));
  screen.getByText('Opened mailto:desk@ferries.example');
  screen.press(screen.getByTestId('links-link-0'));
  screen.getByText('Opened http://www.ferries.example/summer');
});

test('without onLinkClick an address is text', async () => {
  const screen = await renderExample('MessageBubble/MessageBubble', 'Tokens');
  assert.equal(screen.getByTestId('reply').children.flatMap(function walk(node) { return [...(node.tag === 'link' && textOf(node).includes('@example') ? [node] : []), ...(node.children ?? []).flatMap(walk)]; }).length, 0);
});

test('Conversation: a centered day, an unread line read by its words, an answer rated by toggles, and typing read as a status', async () => {
  const screen = await renderExample('MessageBubble/MessageBubble', 'Conversation');
  assert.equal(textOf(screen.getByTestId('day')), 'Today');
  assert.ok(screen.getByText('New messages'));
  const typing = screen.getByTestId('typing');
  assert.deepEqual([typing.props.role, typing.props.ariaLabel], ['status', 'Kai is typing']);
  const dots = screen.queryAll(node => node.props.animation !== undefined).map(node => JSON.parse(JSON.stringify(node.props.animation)).name);
  assert.deepEqual(dots, ['typing-1', 'typing-2', 'typing-3'], 'the dots rise in turn');
  const good = () => screen.getByTestId('answer-good');
  const bad = () => screen.getByTestId('answer-bad');
  assert.deepEqual([good().props.ariaLabel, bad().props.ariaLabel], ['Good response', 'Bad response']);
  screen.press(good());
  assert.deepEqual([good().props.ariaSelected ?? good().props.ariaPressed, bad().props.ariaSelected ?? bad().props.ariaPressed].map(Boolean), [true, false]);
  screen.press(bad());
  assert.deepEqual([good().props.ariaSelected ?? good().props.ariaPressed, bad().props.ariaSelected ?? bad().props.ariaPressed].map(Boolean), [false, true], 'one or the other');
  screen.press(bad());
  assert.deepEqual([good().props.ariaSelected ?? good().props.ariaPressed, bad().props.ariaSelected ?? bad().props.ariaPressed].map(Boolean), [false, false], 'pressed again, taken back');
  screen.press(screen.getByTestId('answer-retry'));
  assert.ok(screen.getByText('Low tide on Saturday is at 11:40, so the causeway is open from about 10 until 13. (written again)'));
  assert.equal(screen.getByTestId('answer-copy').props.ariaLabel, 'Copy');
});

test('Reactions: a reaction toggles the person\'s own; the add button offers a row of emoji, and one already theirs stays as it is', async () => {
  const screen = await renderExample('MessageBubble/MessageBubble', 'Reactions');
  const chip = emoji => screen.getByTestId(`trip-reaction-${emoji}`);
  assert.equal(textOf(chip('👍')), '👍 2');
  screen.press(chip('👍'));
  assert.equal(textOf(chip('👍')), '👍 3');
  screen.press(chip('🎉'));
  assert.throws(() => chip('🎉'), 'the last one taken back goes');
  screen.press(screen.getByTestId('trip-react'));
  screen.press(screen.getByTestId('trip-choose-❤️'));
  assert.equal(textOf(chip('❤️')), '❤️ 1');
  assert.throws(() => screen.getByTestId('trip-choose-❤️'), 'choosing closes the row');
  screen.press(screen.getByTestId('trip-react'));
  screen.press(screen.getByTestId('trip-choose-👍'));
  assert.equal(textOf(chip('👍')), '👍 3', 'already the person\'s: unchanged');

  const still = await renderPage(`
    import { MessageActions } from '@liulidesign/core/MessageBubble';
    export function render() { return <page><MessageActions reactions={[{ emoji: '👍', count: 2 }, { emoji: '🙏', count: 1 }]} data-testid="m" /></page>; }`);
  assert.equal(still.getByTestId('m-reaction-👍').props.ariaLabel, '👍 2 reactions');
  assert.equal(still.getByTestId('m-reaction-🙏').props.ariaLabel, '🙏 1 reaction');
  assert.throws(() => still.getByTestId('m-react'), 'without onReact, no add button');
});
