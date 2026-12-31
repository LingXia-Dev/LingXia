import { type Color, type Local, type PastedFile, type TextareaStyle, useEditor, useRef } from '@lingxia/view';
import { shownColor } from '../draw/color';
import type { Look } from '../draw/marks';
import { boxOf, isLinear, middleOf } from '../geometry/box';
import { type TextMeter, labelPlace, labelRoom, wrapText } from '../geometry/text';
import { huapingText } from '../i18n/text';
import { type Camera, onScreen } from '../internal/camera';
import { pasteInto } from '../internal/paste';
import { type HearField, type TypedField, useTyped } from '../internal/typed';
import { fontOf } from '../schema/defaults';
import type { DrawingElement, TextElement } from '../schema/types';
import { huapingEditorRecipe as r } from './HuapingEditor.recipe';

export interface TextBoxProps {
  /** The text as it stands, or a new empty one. */
  readonly text: TextElement;
  /** The shape or arrow it labels. */
  readonly container: DrawingElement | null;
  readonly camera: Local<Camera | null>;
  readonly rest: Camera;
  readonly look: Look;
  readonly meter: TextMeter;
  /** The words as they are typed. */
  readonly value: Local<string>;
  /** The words there are begin selected, so that typing replaces them. */
  readonly isReplacing: boolean;
  readonly typed: TypedField;
  readonly hear: HearField;
  readonly onDone: () => void;
  readonly onEscape: () => void;
  /** Tab ends the words and goes on to the next shape, or back with Shift. */
  readonly onTab?: (isBack: boolean) => void;
  /** Files pasted without words; `isAll`: whether every one could be read. */
  readonly onFiles: (files: readonly PastedFile[], isAll: boolean) => void;
  /** Where the words are on screen, whenever they take more or less room. */
  readonly onGrow: (left: number, top: number, right: number, bottom: number) => void;
  readonly testId?: string;
}

/** Room for the caret after the last letter. */
const CARET = 4;

/** Typing right where the words stand, in their font, size and color. */
export function TextBox({ text, container, camera, rest, look, meter, value, isReplacing, typed, hear, onDone, onEscape, onTab, onFiles, onGrow, testId }: TextBoxProps) {
  const field = useEditor();
  const hasBegun = useRef(false);
  const grown = useRef<readonly [number, number]>([0, 0]);
  const at = camera.value ?? rest;
  const { zoom } = at;
  const { role } = fontOf(text.fontFamily);
  const { fontSize, lineHeight } = text;
  const measure = (line: string) => meter(line, fontSize, role);
  const room = container ? labelRoom(container, text).width : text.autoResize ? Infinity : text.width;
  const lines = (room === Infinity ? value.value : wrapText(value.value, room, measure)).split('\n');
  const width = room === Infinity || (container && isLinear(container)) ? Math.max(fontSize, ...lines.map(measure)) : room;
  const height = lines.length * fontSize * lineHeight;
  const place = container ? labelPlace(container, { ...text, width, height, text: lines.join('\n') }) : text;
  const own = container ?? text;
  const isTurned = own.angle !== 0 && !isLinear(own);
  const [left, top] = onScreen(at, [place.x, place.y]);
  // The words turn about the middle of what they stand on, wherever they are on it.
  const [cx, cy] = onScreen(at, middleOf(container ? boxOf(container) : { x: place.x, y: place.y, width, height }));
  const [wide, high] = [width * zoom + CARET, height * zoom];
  const lettering: TextareaStyle = {
    // The canvas draws and measures the words without gaps.
    textAutospace: 'no-autospace',
    fontFamily: look.fonts[role], fontSize: fontSize * zoom, lineHeight, maxTextScale: 1, textAlign: text.textAlign, color: shownColor(text.strokeColor, look.isDark) as Color,
    left: left - (text.textAlign === 'center' ? CARET / 2 : text.textAlign === 'right' ? CARET : 0), top, width: wide, height: high,
    ...(isTurned ? { rotate: (own.angle * 180) / Math.PI, transformOrigin: [(cx - left) / wide, (cy - top) / Math.max(1, high)] } : {}),
  };
  return (
    <textarea
      ref={field}
      dir="auto"
      bind={value}
      {...useTyped(hear, 'words', typed)}
      onPaste={pasteInto(field, { onFiles: ({ files, omitted }) => onFiles(files, !omitted.includes('files')) })}
      autoFocus
      aria-label={huapingText('@huaping.textField')}
      data-testid={testId}
      rows={1}
      maxRows={Math.min(100, lines.length)}
      className={r.textField.base}
      style={lettering}
      keys={{ Escape: () => onEscape(), 'Mod+Enter': () => onDone(), ...(onTab ? { Tab: event => { event.preventDefault(); onTab(false); }, 'Shift+Tab': event => { event.preventDefault(); onTab(true); } } : {}) }}
      onFocus={() => {
        if (isReplacing && !hasBegun.current && value.value) field.setSelection(0, value.value.length);
        hasBegun.current = true;
      }}
      onBlur={() => onDone()}
      onLayout={() => {
        // A board that is moved while one types stays where it was put.
        if (grown.current[0] === wide && grown.current[1] === high) return;
        grown.current = [wide, high];
        onGrow(left, top, left + wide, top + high);
      }}
    />
  );
}
