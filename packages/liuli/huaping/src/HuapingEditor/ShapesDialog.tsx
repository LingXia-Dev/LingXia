import { useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Dialog } from '@liulidesign/core/Dialog';
import { ToggleButton } from '@liulidesign/core/ToggleButton';
import type { Look } from '../draw/marks';
import type { Pictures } from '../draw/paint';
import type { ShapeCache } from '../draw/shape';
import { huapingText } from '../i18n/text';
import { Preview } from '../internal/Picture';
import type { DrawingElement } from '../schema/types';
import type { KeptShape } from '../source/types';
import { huapingEditorRecipe as r } from './HuapingEditor.recipe';

export interface ShapesDialogProps {
  /** Null until they are read. */
  readonly all: readonly KeptShape[] | null;
  readonly look: Look;
  readonly shapes: ShapeCache;
  readonly pictures: Pictures;
  readonly onUse: (shape: KeptShape) => void;
  /** Keeps what is selected; absent when nothing is. */
  readonly onKeep?: () => void;
  readonly onRemove: (id: string) => void;
  readonly onRestore: () => void;
  readonly onOpenFile: () => void;
  readonly onSaveFile: () => void;
  readonly onOpenChange: (open: boolean) => void;
  readonly testId?: string;
}

const nameOf = ({ name, elements }: KeptShape, at: number) => name ?? (elements.find((each): each is DrawingElement & { readonly text: string } => each.type === 'text')?.text.split('\n')[0].slice(0, 40) || huapingText('@huaping.shapeNumber', { number: at + 1 }));

/** My shapes, to put on the board with one press. */
export function ShapesDialog({ all, look, shapes, pictures, onUse, onKeep, onRemove, onRestore, onOpenFile, onSaveFile, onOpenChange, testId }: ShapesDialogProps) {
  const isTidying = useLocal(false);
  const hasRemoved = useLocal(false);
  const id = (part: string) => testId && `${testId}-${part}`;
  const isEmpty = all?.length === 0;
  return (
    <Dialog
      open
      onOpenChange={onOpenChange}
      size="md"
      label={huapingText('@huaping.myShapes')}
      data-testid={testId}
      actions={
        <>
          <Button key="open" variant="secondary" label={huapingText('@huaping.openShapes')} onClick={onOpenFile} data-testid={id('open')} />
          {all && !isEmpty && <Button key="save" variant="secondary" label={huapingText('@huaping.saveAs')} onClick={onSaveFile} data-testid={id('save')} />}
          {onKeep && <Button key="keep" variant="primary" label={huapingText('@huaping.keepSelected')} onClick={onKeep} data-testid={id('keep')} />}
        </>
      }
    >
      <view className={r.shelf.base}>
        {isEmpty && <text className={r.exporting.note}>{huapingText('@huaping.noShapes')}</text>}
        {all && !isEmpty && (
          <view className={r.shelf.bar}>
            <text className={r.shelf.note}>{huapingText(isTidying.value ? '@huaping.pressToRemove' : '@huaping.pressToUse')}</text>
            {hasRemoved.value && <Button size="sm" variant="ghost" label={huapingText('@huaping.undo')} startIcon="undo" onClick={() => { hasRemoved.set(false); onRestore(); }} data-testid={id('restore')} />}
            <ToggleButton size="sm" variant="ghost" icon="delete" label={huapingText('@huaping.removeShapes')} labelHidden value={isTidying.value} onChange={next => isTidying.set(next)} data-testid={id('tidy')} />
          </view>
        )}
        {isEmpty && hasRemoved.value && <Button size="sm" variant="ghost" label={huapingText('@huaping.undo')} startIcon="undo" onClick={() => { hasRemoved.set(false); onRestore(); }} data-testid={id('restore')} />}
        <view role="list" aria-label={huapingText('@huaping.myShapes')} className={r.shelf.grid}>
          {all?.map((shape, at) => (
            <view key={shape.id} role="listitem">
              <button
                aria-label={isTidying.value ? huapingText('@huaping.removeShape', { name: nameOf(shape, at) }) : nameOf(shape, at)}
                className={isTidying.value ? r.shelf.cellRemoving : r.shelf.cell}
                onClick={() => {
                  if (!isTidying.value) return onUse(shape);
                  hasRemoved.set(true);
                  onRemove(shape.id);
                }}
                data-testid={id(`shape-${at + 1}`)}
              >
                <Preview elements={shape.elements} look={look} hasBackground={false} width={88} height={64} shapes={shapes} pictures={pictures} />
              </button>
            </view>
          ))}
        </view>
      </view>
    </Dialog>
  );
}
