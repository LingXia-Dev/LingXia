import { List, useLocal } from '@lingxia/view';
import { FILLS, STROKES, emptyDrawing, sketch } from '../schema/index';
import { HuapingView } from './HuapingView';

const signIn = sketch()
  .text('title', 'Signing in', [0, -110], { fontSize: 36 })
  .shape('person', 'ellipse', [0, 20, 150, 90], { text: 'Person', backgroundColor: FILLS.cream })
  .shape('form', 'rectangle', [260, 20, 180, 90], { text: 'Sign-in form', backgroundColor: FILLS.sky, fillStyle: 'hachure', strokeColor: STROKES.blue })
  .shape('check', 'diamond', [560, -5, 190, 140], { text: 'Known?', backgroundColor: FILLS.mint, strokeColor: STROKES.green })
  .shape('session', 'rectangle', [570, 240, 170, 84], { text: 'Session', backgroundColor: FILLS.mint, fillStyle: 'cross-hatch', strokeColor: STROKES.green, link: 'https://example.com/session' })
  .shape('note', 'stickynote', [40, 200, 180, 150], { text: 'Lock after five wrong tries' })
  .arrow('a1', 'person', 'form')
  .arrow('a2', 'form', 'check', { text: 'e-mail' })
  .arrow('a3', 'check', 'session', { text: 'yes', strokeColor: STROKES.green })
  .arrow('a4', 'note', 'form', { strokeStyle: 'dashed', strokeColor: STROKES.red })
  .drawing();

const screens = sketch()
  .frame('home', 'Home', [0, 0, 260, 420])
  .frame('list', 'Results', [320, 0, 260, 420])
  .shape('bar', 'rectangle', [20, 20, 220, 44], { text: 'Search', strokeWidth: 1, fontSize: 16 })
  .shape('hero', 'rectangle', [20, 84, 220, 150], { text: 'Picture', backgroundColor: FILLS.sky, fillStyle: 'hachure' })
  .shape('go', 'rectangle', [20, 340, 220, 52], { text: 'Start', backgroundColor: FILLS.mint })
  .shape('first', 'rectangle', [340, 20, 220, 60], { text: 'First', strokeWidth: 1 })
  .shape('second', 'rectangle', [340, 96, 220, 60], { text: 'Second', strokeWidth: 1 })
  .shape('third', 'rectangle', [340, 172, 220, 60], { text: 'Third', strokeWidth: 1 })
  .arrow('next', 'go', 'second', { strokeColor: STROKES.red })
  .drawing();

const mark = sketch()
  .shape('one', 'rectangle', [0, 0, 90, 60], { backgroundColor: FILLS.sky, fillStyle: 'hachure', strokeColor: STROKES.blue })
  .shape('two', 'ellipse', [170, 50, 90, 70], { backgroundColor: FILLS.cream, strokeColor: STROKES.yellow })
  .arrow('go', 'one', 'two')
  .drawing();

/** The home tile. */
export function Specimen() {
  return <HuapingView drawing={mark} hasZoomBar={false} dragMode="scroll" label="Sketch" className="h-24" />;
}

export function Whiteboard() {
  const opened = useLocal('');
  return (
    <view className="gap-2">
      <HuapingView drawing={signIn} label="Signing in" onLinkClick={(href, { elementId }) => opened.set(href + ' from ' + elementId)} className="h-96 rounded-container border border-line" data-testid="board" />
      <text className="text-footnote text-muted">{opened.value ? `Would open ${opened.value}` : 'Session is linked: press it.'}</text>
    </view>
  );
}

/** One finger scrolls the page past it; two fingers zoom. */
export function InText() {
  return (
    <view className="gap-3">
      <text className="text-body text-text">The list opens from the start button. Its second row is the one people come back for.</text>
      <HuapingView drawing={screens} dragMode="scroll" label="Home and list" className="h-80 rounded-container border border-line" data-testid="board-in-text" />
      <text className="text-body text-text">Both screens keep the search at the top.</text>
    </view>
  );
}

const boards = ['Draft', 'Prototype', 'Trial', 'Release', 'Review'].map(title => ({
  title,
  drawing: sketch()
    .shape('plan', 'rectangle', [0, 0, 180, 90], { text: title, backgroundColor: FILLS.sky })
    .shape('note', 'stickynote', [280, -20, 150, 130], { text: 'Two people' })
    .arrow('who', 'note', 'plan')
    .drawing(),
}));

/** Only the drawings near the screen are drawn, however many there are. */
export function Previews() {
  const opened = useLocal('');
  return (
    <view className="gap-2">
      <List
        items={boards}
        getKey={({ title }) => title}
        renderItem={({ title, drawing }) => (
          <view className="gap-1 pb-3">
            <HuapingView drawing={drawing} label={title} onClick={() => opened.set(title)} className="h-36 rounded-container border border-line overflow-hidden" data-testid={`preview-${title}`} />
            <text className="text-footnote text-text">{title}</text>
          </view>
        )}
        className="h-96"
      />
      <text className="text-footnote text-muted">{opened.value ? `Would open ${opened.value}` : 'Press one to open it.'}</text>
    </view>
  );
}

export function Empty() {
  return <HuapingView drawing={emptyDrawing()} label="New drawing" className="h-56 rounded-container border border-line" data-testid="empty-board" />;
}
