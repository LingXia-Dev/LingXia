import type { Local } from '@lingxia/view';
import { ButtonGroup } from '@liulidesign/core/ButtonGroup';
import { IconButton } from '@liulidesign/core/IconButton';
import { ToggleButton } from '@liulidesign/core/ToggleButton';
import { toolIcons } from '../HuapingEditor/icons';
import { huapingText } from '../i18n/text';
import { type Camera, MAX_ZOOM, MIN_ZOOM } from './camera';
import { stageRecipe as r } from './stage.recipe';

export interface ZoomBarProps {
  readonly camera: Local<Camera | null>;
  readonly rest: Camera;
  readonly onStep: (direction: 1 | -1) => void;
  readonly onFit: () => void;
  /** Shows the drawing at 100%. */
  readonly onActual: () => void;
  /** Without the buttons two fingers do as well. @default false */
  readonly isCompact?: boolean;
  /** The laser, on a board that only shows. */
  readonly laser?: { readonly isOn: boolean; readonly toggle: () => void };
  readonly testId?: string;
}

export function ZoomBar({ camera, rest, onStep, onFit, onActual, isCompact = false, laser, testId }: ZoomBarProps) {
  const { zoom } = camera.value ?? rest;
  const label = huapingText('@huaping.zoomLevel', { percent: Math.round(zoom * 100) });
  return (
    <view className={r.bar} data-testid={testId}>
      <ButtonGroup label={label} size="sm">
        {laser && <ToggleButton key="laser" variant="ghost" label={huapingText('@huaping.tool', { tool: 'laser' })} icon={toolIcons.laser} labelHidden value={laser.isOn} onChange={laser.toggle} data-testid={testId && `${testId}-laser`} />}
        {!isCompact && <IconButton key="out" label={huapingText('@huaping.zoomOut')} icon="zoom-out" disabled={zoom <= MIN_ZOOM} onClick={() => onStep(-1)} />}
        <button aria-label={huapingText('@huaping.zoomActual', { percent: Math.round(zoom * 100) })} className={r.level} onClick={onActual} data-testid={testId && `${testId}-level`}>{label}</button>
        {!isCompact && <IconButton key="in" label={huapingText('@huaping.zoomIn')} icon="zoom-in" disabled={zoom >= MAX_ZOOM} onClick={() => onStep(1)} />}
        <IconButton label={huapingText('@huaping.zoomFit')} icon="expand" onClick={onFit} />
      </ButtonGroup>
    </view>
  );
}
