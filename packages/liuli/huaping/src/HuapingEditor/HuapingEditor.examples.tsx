import { useLocal } from '@lingxia/view';
import { HuapingView } from '../HuapingView/HuapingView';
import { FILLS, STROKES, sketch } from '../schema/index';
import { HuapingEditor } from './HuapingEditor';

const plan = sketch()
  .shape('idea', 'ellipse', [0, 40, 150, 90], { text: 'Idea', backgroundColor: FILLS.cream })
  .shape('try', 'rectangle', [260, 40, 170, 90], { text: 'Try it', backgroundColor: FILLS.sky, fillStyle: 'hachure', strokeColor: STROKES.blue })
  .shape('works', 'diamond', [540, 15, 180, 140], { text: 'Works?', backgroundColor: FILLS.mint, strokeColor: STROKES.green })
  .shape('note', 'stickynote', [270, 240, 170, 150], { text: 'Ask two people who have not seen it' })
  .arrow('a1', 'idea', 'try')
  .arrow('a2', 'try', 'works')
  .arrow('a3', 'note', 'try', { strokeStyle: 'dashed', strokeColor: STROKES.red })
  .drawing();

const mark = sketch()
  .shape('one', 'diamond', [0, 0, 100, 80], { backgroundColor: FILLS.mint, strokeColor: STROKES.green })
  .pen('two', [[150, 60], [160, 30], [175, 15], [185, 40], [195, 62], [210, 30], [225, 12], [240, 45], [262, 58]], { strokeColor: STROKES.red })
  .drawing();

/** The home tile: the drawing alone, as the bars have no room there. */
export function Specimen() {
  return <HuapingView drawing={mark} hasZoomBar={false} dragMode="scroll" label="Sketch" className="h-24" />;
}

/** On a drawing the page holds; an app that saves keeps it in Logic and passes `channel` and `drawingKey`. */
export function Whiteboard() {
  const count = useLocal(plan.elements.length);
  return (
    <view className="gap-2">
      <HuapingEditor
        defaultDrawing={plan}
        onChange={({ elements }) => count.set(elements.filter(({ isDeleted }) => !isDeleted).length)}
        label="Plan"
        className="h-[36rem] rounded-container border border-line"
        data-testid="board"
      />
      <text className="text-footnote text-muted">{`${count.value} elements`}</text>
    </view>
  );
}

export function Blank() {
  return <HuapingEditor label="New drawing" className="h-[36rem] rounded-container border border-line" data-testid="blank-board" />;
}
