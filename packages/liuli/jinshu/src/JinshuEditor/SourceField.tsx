/** Markdown of any length as text to type in: one field while it fits, else a field per section, the caret passing between them. */
import { useAbortSignal, useEditor, useRef, type Editor, type Local, type PasteEvent } from '@lingxia/view';
import { Rows, type RowAim } from '../internal/Rows';
import type { SourceCaret } from '../source/wire';
import { isOverText } from '../internal/longText';
import { textSections, type TextSection } from '../internal/sections';
import { newBlockId } from '../schema/helpers';
import { pasteFieldWords } from './blockClipboard';
import { jinshuText } from '../i18n/text';
import type { FieldCommands } from './BlockKeys';
import { changedSpan } from './inlineMarkdown';
import { jinshuEditorRecipe as e } from './JinshuEditor.recipe';

/** Of a section cut here. The text is kept with these on the device, so none is ever given twice. */
const sectionId = () => newBlockId('s');

export interface SourceFieldProps {
  readonly fieldCommands: FieldCommands;
  readonly sections: Local<readonly TextSection[]>;
  /** Where the text opens: the section that takes the caret, none for the first; its editor, and the way to it. */
  readonly start: { readonly section: string | null; readonly editor: Editor; readonly aim: Local<RowAim | null>; readonly idOf: (section: string) => string };
  /** The editors of the sections built. */
  readonly editors: Map<string, Editor>;
  readonly onCaret: (caret: SourceCaret) => void;
  /** The caret goes to another section, which may not be built yet. */
  readonly onLand: (caret: SourceCaret) => void;
  readonly onTyped: (was: readonly TextSection[], composing?: boolean) => void;
  /** The next input is a paste. */
  readonly onPasted: (event?: PasteEvent) => false | (() => void);
  readonly onFocus: () => void;
  readonly onBlur: () => void;
  readonly onLeave: () => void;
}

export function SourceField({ fieldCommands, sections, start, editors, onCaret, onLand, onTyped, onPasted, onFocus, onBlur, onLeave }: SourceFieldProps) {
  const all = sections.value;
  const isOne = all.length === 1;

  /** `part` as it is, or as several once it is over what a field holds; the first goes on in its field. */
  const inFields = (part: TextSection): readonly TextSection[] => {
    if (!isOverText(part.text)) return [part];
    const [own, ...more] = textSections(part.text, sectionId, part.glue);
    return [{ ...own, id: part.id }, ...more];
  };
  /** Where place `offset` of the text of `parts` is. */
  const caretAt = (parts: readonly TextSection[], offset: number): SourceCaret => {
    let held = 0;
    while (held < parts.length - 1 && offset > parts[held].text.length) {
      offset -= parts[held].text.length + parts[held].glue.length;
      held += 1;
    }
    return { section: parts[held].id, offset };
  };
  const change = (id: string, text: string, composing?: boolean) => {
    const now = sections.value;
    const at = now.findIndex(part => part.id === id);
    if (at < 0) return;
    if (text === now[at].text) return onTyped(now, composing);
    const parts = inFields({ ...now[at], text });
    sections.set([...now.slice(0, at), ...parts, ...now.slice(at + 1)]);
    const span = changedSpan(now[at].text, text);
    const caret = caretAt(parts, span.start + span.text.length);
    if (caret.section !== id) onLand(caret);
    onTyped(now, composing);
  };
  /** Puts the caret in the section beside `id`; false when there is none. */
  const goBeside = (id: string, step: 1 | -1): boolean => {
    const now = sections.value;
    const next = now[now.findIndex(part => part.id === id) + step];
    const editor = next && editors.get(next.id);
    if (!editor) return false;
    const at = step < 0 ? next.text.length : 0;
    editor.focus();
    editor.setSelection(at, at);
    return true;
  };
  /** Backspace at the start of a section: its first line joins the one before. */
  const joinBefore = (id: string): boolean => {
    const now = sections.value;
    const at = now.findIndex(part => part.id === id);
    const [before, own] = [now[at - 1], now[at]];
    if (!before || !own) return false;
    // Cut inside a line, the character before the cut goes, as anywhere else in a line.
    const kept = before.glue === '' ? before.text.replace(/[\s\S]$/u, '') : before.text;
    const end = own.text.indexOf('\n');
    const line = end < 0 ? own.text : own.text.slice(0, end);
    const parts = inFields({ ...before, text: kept + line, glue: end < 0 ? own.glue : ('\n' as const) });
    sections.set([...now.slice(0, at - 1), ...parts, ...(end < 0 ? [] : [{ ...own, text: own.text.slice(end + 1) }]), ...now.slice(at + 1)]);
    // The caret stands where the two met.
    onLand(caretAt(parts, kept.length));
    onTyped(now);
    return true;
  };

  return (
    <Rows
      items={all}
      isLong={all.length >= 8}
      aim={start.aim}
      keyOf={part => part.id}
      renderRow={(part, index) => (
        <SectionField
          key={part.id}
          part={part}
          label={isOne ? jinshuText('@jinshu.editor.source.field') : jinshuText('@jinshu.editor.source.section', { index: index + 1, count: all.length })}
          isOne={isOne}
          isFocused={start.section === null ? index === 0 : start.section === part.id}
          id={start.idOf(part.id)}
          startEditor={start.section === part.id ? start.editor : null}
          onCaret={onCaret}
          fieldCommands={fieldCommands}
          editors={editors}
          change={change}
          onPasted={onPasted}
          goBeside={goBeside}
          joinBefore={joinBefore}
          onFocus={onFocus}
          onBlur={onBlur}
          onLeave={onLeave}
        />
      )}
    />
  );
}

function SectionField({ fieldCommands, part, label, isOne, isFocused, id, startEditor, onCaret, editors, change, onPasted, goBeside, joinBefore, onFocus, onBlur, onLeave }: {
  readonly fieldCommands: FieldCommands;
  readonly part: TextSection;
  readonly label: string;
  readonly isOne: boolean;
  readonly isFocused: boolean;
  readonly id: string;
  readonly startEditor: Editor | null;
  readonly onCaret: (caret: SourceCaret) => void;
  readonly editors: Map<string, Editor>;
  readonly change: (id: string, text: string, composing?: boolean) => void;
  readonly onPasted: SourceFieldProps['onPasted'];
  readonly goBeside: (id: string, step: 1 | -1) => boolean;
  readonly joinBefore: (id: string) => boolean;
  readonly onFocus: () => void;
  readonly onBlur: () => void;
  readonly onLeave: () => void;
}) {
  const own = useEditor();
  const editor = startEditor ?? own;
  const value = () => part.text;
  const input = (text: string, event?: { readonly composing: boolean }) => change(part.id, text, event?.composing);
  editors.set(part.id, editor);
  const shown = useRef<Editor | null>(null);
  const gone = useAbortSignal();
  if (shown.current === null) gone.addEventListener('abort', () => { if (editors.get(part.id) === shown.current) editors.delete(part.id); }, { once: true });
  shown.current = editor;
  return (
    <textarea
      ref={editor}
      id={id}
      aria-label={label}
      value={value()}
      {...fieldCommands(value, () => onPasted())}
      autoFocus={isFocused}
      rows={isOne ? 16 : 1}
      maxRows={isOne ? 80 : undefined}
      onChange={input}
      onPaste={event => { if (onPasted(event)) pasteFieldWords(event, value(), input, false, undefined, 'split'); }}
      onFocus={onFocus}
      onBlur={onBlur}
      onSelectionChange={({ start }) => onCaret({ section: part.id, offset: start })}
      keys={{
        ArrowUp: event => { if (event.edge === 'start' && goBeside(part.id, -1)) event.preventDefault(); },
        ArrowDown: event => { if (event.edge === 'end' && goBeside(part.id, 1)) event.preventDefault(); },
        Backspace: event => { if (event.edge === 'start' && joinBefore(part.id)) event.preventDefault(); },
        Escape: event => { event.preventDefault(); onLeave(); },
      }}
      className={isOne ? e.source.field : e.source.section}
    />
  );
}
