import { useEnv, useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Dialog } from '@liulidesign/core/Dialog';
import { SegmentedControl } from '@liulidesign/core/SegmentedControl';
import { Switch } from '@liulidesign/core/Switch';
import type { Look } from '../draw/marks';
import type { Pictures } from '../draw/paint';
import type { ShapeCache } from '../draw/shape';
import { huapingText } from '../i18n/text';
import { Preview } from '../internal/Picture';
import type { DrawingElement } from '../schema/types';
import type { PictureChoice } from '../source/types';
import { huapingEditorRecipe as r } from './HuapingEditor.recipe';

export interface ExportDialogProps {
  /** What the picture is of: what is picked, or all. */
  readonly elements: readonly DrawingElement[];
  readonly isPart: boolean;
  readonly look: Look;
  readonly shapes: ShapeCache;
  readonly pictures: Pictures;
  /** How the last one was made. */
  readonly was: PictureChoice | undefined;
  readonly onSave: (choice: PictureChoice) => void;
  readonly onCopy: (choice: PictureChoice) => void;
  readonly onOpenChange: (open: boolean) => void;
  readonly testId?: string;
}

const USUAL: PictureChoice = { type: 'png', scale: 2, hasBackground: true, dark: false };
const TYPES = ['png', 'svg', 'file'] as const;
const SCALES = ['1', '2', '3'] as const;

/** Shows the picture as it will be, and asks how it is wanted. */
export function ExportDialog({ elements, isPart, look, shapes, pictures, was, onSave, onCopy, onOpenChange, testId }: ExportDialogProps) {
  const choice = useLocal<PictureChoice>({ ...USUAL, ...was });
  const { viewport } = useEnv();
  const { type, scale, hasBackground, dark } = choice.value;
  const set = (change: Partial<PictureChoice>) => choice.set({ ...choice.value, ...change });
  const id = (part: string) => testId && `${testId}-${part}`;
  return (
    <Dialog
      open
      onOpenChange={onOpenChange}
      size="md"
      label={huapingText(isPart ? '@huaping.exportPart' : '@huaping.export')}
      data-testid={testId}
      actions={
        <>
          {type !== 'file' && <Button key="copy" variant="secondary" startIcon="copy" label={huapingText('@huaping.copy')} onClick={() => onCopy(choice.value)} data-testid={id('copy')} />}
          <Button key="save" variant="primary" label={huapingText('@huaping.saveAs')} onClick={() => onSave(choice.value)} data-testid={id('save')} />
        </>
      }
    >
      <view className={r.exporting.base}>
        <view className={r.exporting.stage[hasBackground || type === 'file' ? 'paper' : 'clear']}>
          <Preview elements={elements} look={{ ...look, isDark: type !== 'file' && dark }} hasBackground={hasBackground || type === 'file'} width={Math.min(480, viewport.width - 96)} height={Math.min(260, viewport.height * 0.32)} shapes={shapes} pictures={pictures} testId={id('preview')} />
        </view>
        <SegmentedControl label={huapingText('@huaping.exportType')} value={type} onChange={next => set({ type: next })} items={TYPES.map(value => ({ value, label: value === 'file' ? huapingText('@huaping.exportFile') : value.toUpperCase() }))} data-testid={id('type')} />
        {type === 'png' && <SegmentedControl label={huapingText('@huaping.exportSize')} value={String(scale) as (typeof SCALES)[number]} onChange={next => set({ scale: Number(next) as PictureChoice['scale'] })} items={SCALES.map(value => ({ value, label: `${value}×` }))} data-testid={id('scale')} />}
        {type === 'file' ? (
          <text className={r.exporting.note}>{huapingText('@huaping.exportFileNote')}</text>
        ) : (
          <view className={r.exporting.switches}>
            <Switch label={huapingText('@huaping.exportPaper')} value={hasBackground} onChange={next => set({ hasBackground: next })} data-testid={id('paper')} />
            <Switch label={huapingText('@huaping.exportDark')} value={dark} onChange={next => set({ dark: next })} data-testid={id('dark')} />
          </view>
        )}
      </view>
    </Dialog>
  );
}
