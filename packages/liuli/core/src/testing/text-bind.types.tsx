// Type test, checked by `tsc`: a text field takes a text cell, and a `useEditor()` handle as `ref`
// focuses it and edits its text from code, as the docs show (`if (!ok) password.focus();`).
import { useEditor, useElement, useLocal, type Local } from '@lingxia/view';
import { Composer } from '../Composer/Composer';
import { SearchField } from '../SearchField/SearchField';
import { TextArea } from '../TextArea/TextArea';
import { TextInput } from '../TextInput/TextInput';

export function FocusAfterAFailedSubmit({ text }: { text: Local<string> }) {
  const password = useEditor(), notes = useElement(), draft = useEditor(), query = useEditor();
  const refocus = () => { password.focus(); notes.focus(); draft.replaceRange(0, 0, '> '); query.setSelection(0, 0); };
  return (
    <view>
      <TextInput label="Password" bind={text} ref={password} onSubmit={refocus} />
      <TextArea label="Notes" bind={text} ref={notes} onChange={(_, event) => void event.composing} onCopy={() => {}} canCopy />
      <TextInput label="Name" value={text.value} onChange={text.set} onUndo={() => {}} onRedo={() => {}} canUndo canRedo onCut={() => {}} canCopy />
      <Composer label="Message" value={text.value} onChange={value => text.set(value)} ref={draft} triggers={[{ char: '@', label: 'People', items: [] }]} onSubmit={() => {}} />
      <SearchField label="Search" bind={text} ref={query} />
    </view>
  );
}

declare const chosen: Local<number>;
export const refused = [
  // @ts-expect-error a cell that is not a text cell
  <TextInput label="Password" bind={chosen} />,
  // @ts-expect-error undo and redo go together
  <TextInput label="Name" value="" onChange={() => {}} onUndo={() => {}} />,
  // @ts-expect-error redo needs undo too
  <TextArea label="Note" value="" onChange={() => {}} onRedo={() => {}} />,
  // @ts-expect-error the field knows its own history
  <TextArea label="Note" value="" onChange={() => {}} canUndo />,
  // @ts-expect-error the field knows its own history
  <TextInput label="Name" value="" onChange={() => {}} canRedo />,
  // @ts-expect-error only a copy or cut handler can set canCopy
  <TextArea label="Note" value="" onChange={() => {}} canCopy />,
  // @ts-expect-error
  <TextArea label="Notes" bind={chosen} />,
  // @ts-expect-error
  <Composer label="Message" bind={chosen} onSubmit={() => {}} />,
  // @ts-expect-error
  <SearchField label="Search" bind={chosen} />,
];

// A Composer's suggestions go in through the editor, so it takes its own handle, not an element's.
export function ComposerTakesAnEditor() {
  const field = useElement();
  const draft = useLocal('');
  // @ts-expect-error a `useElement()` handle has no replaceRange
  return <Composer label="Message" bind={draft} ref={field} onSubmit={() => {}} />;
}
