import { useLocal } from '@lingxia/view';
import { Held, unused } from '../example';
import { TextArea } from './TextArea';

/** Bound to a View-local cell; it grows with the text up to six lines, then scrolls. */
export function Bound() {
  const note = useLocal('');
  return (
    <TextArea
      bind={note}
      label="Delivery note"
      placeholder="Gate code, where to leave it"
      description="The courier sees this when they arrive."
      rows={3}
      maxRows={6}
      maxLength={280}
      data-testid="note"
    />
  );
}

/** A reply box: Send on the keyboard submits, Shift+Return adds a line. */
export function Reply() {
  const draft = useLocal('');
  const sent = useLocal('');
  return (
    <view className="gap-2">
      <TextArea
        value={draft.value}
        onChange={next => draft.set(next)}
        label="Reply"
        isLabelHidden
        placeholder="Write a reply"
        rows={1}
        maxRows={5}
        enterKeyHint="send"
        onSubmit={text => { sent.set(text); draft.set(''); }}
        data-testid="reply"
      />
      {sent.value !== '' && <text data-testid="sent" className="text-footnote text-muted">{sent.value}</text>}
    </view>
  );
}

/** A required field with an error that names the fix. */
export function Invalid() {
  const reason = useLocal('');
  const short = reason.value.trim().length < 10;
  return (
    <TextArea
      bind={reason}
      label="Why are you leaving?"
      isRequired
      status={short ? { type: 'error', message: 'Write at least 10 characters.' } : undefined}
      data-testid="reason"
    />
  );
}

/** The home tile. */
export function Specimen() {
  return <TextArea value="Leave it by the blue door." onChange={unused} label="Note" isLabelHidden size="sm" rows={2} className="w-32" />;
}

export function Sizes() {
  const text = useLocal('');
  return (
    <view className="gap-3">
      <TextArea bind={text} label="Small" size="sm" rows={2} placeholder="A short note" />
      <TextArea bind={text} label="Medium" rows={2} placeholder="A short note" />
      <TextArea bind={text} label="Large" size="lg" rows={2} placeholder="A short note" />
    </view>
  );
}

export function StateEmpty() {
  return <Held value="">{(text, set) => <TextArea value={text} onChange={set} label="Comment" placeholder="Add a comment" rows={2} />}</Held>;
}

export function StateFilled() {
  return <Held value={'Lovely place.\nWould stay again.'}>{(text, set) => <TextArea value={text} onChange={set} label="Comment" rows={2} />}</Held>;
}

export function StateInvalid() {
  return <Held value="Meh">{(text, set) => <TextArea value={text} onChange={set} label="Feedback" rows={2} status={text.length < 10 ? { type: 'error', message: 'Write at least 10 characters.' } : undefined} />}</Held>;
}

export function StateDisabled() {
  return <TextArea value="Sent on 3 May." onChange={unused} label="Message" rows={2} isDisabled />;
}

/** A limit the writer can see coming. */
export function Counted() {
  const bio = useLocal('Designer in Lisbon. I write about type, maps and small tools.');
  return <TextArea bind={bio} label="About you" description="Shown on your profile." maxLength={160} hasCount data-testid="bio" />;
}

/** Terms the reader can select and copy but not change. */
export function ReadOnly() {
  return <TextArea value={'Returns are free within 30 days.\nItems must be unused.'} onChange={unused} label="Return policy" rows={2} isReadOnly data-testid="policy" />;
}

/** The note is checked once the writer leaves it, not at every key. */
export function CheckedOnLeave() {
  const note = useLocal('');
  const left = useLocal(false);
  const isShort = left.value && note.value.trim().length < 10;
  return (
    <TextArea
      bind={note}
      label="What went wrong"
      onBlur={() => left.set(true)}
      onFocus={() => left.set(false)}
      status={isShort ? { type: 'error', message: 'Write at least 10 characters.' } : undefined}
      data-testid="wrong"
    />
  );
}
