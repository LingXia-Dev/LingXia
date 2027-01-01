import { useEditor, useLocal, useTimer } from '@lingxia/view';
import { unused } from '../example';
import { IconButton } from '../IconButton/IconButton';
import { MessageBubble } from '../MessageBubble/MessageBubble';
import { Token } from '../Token/Token';
import { Composer, type ComposerDictationStatus, type ComposerProps } from './Composer';

/** Write and send: the button wakes when there is something to send, and the draft empties once it is sent. */
export function Reply() {
  const draft = useLocal('');
  const sent = useLocal<readonly string[]>(['See you at eight.']);
  return (
    <view className="gap-3">
      <view className="gap-1">
        {sent.value.map((text, index) => <MessageBubble key={`sent-${index}`} side="end" text={text} />)}
      </view>
      <Composer
        bind={draft}
        label="Message"
        placeholder="Message Kai"
        onSubmit={({ text }) => { sent.set([...sent.value, text]); draft.set(''); }}
        data-testid="reply"
      />
    </view>
  );
}

/** With a way to attach, and a draft that fits on one line: attach, text and send in a row. */
export function RowWithAttach() {
  const draft = useLocal('On my way.');
  const said = useLocal('');
  return (
    <view className="gap-2">
      <Composer
        bind={draft}
        label="Message"
        placeholder="Message Kai"
        onSubmit={({ text }) => { said.set(`Sent “${text}”`); draft.set(''); }}
        startContent={<IconButton label="Attach a file" icon="attach" variant="ghost" onClick={() => said.set('Asked for a file')} />}
        data-testid="short"
      />
      {said.value !== '' && <text role="status" className="text-footnote text-muted">{said.value}</text>}
    </view>
  );
}

/** A draft past one line: the text takes the full width, to five lines and then scrolling, and the buttons go under it. */
export function WithAttach() {
  const draft = useLocal('Leaving at eight from the east gate.\nBring the tent and the stove.\nI have the maps and water for two days.\nKai has the first-aid kit.\nBack on Sunday before dark.\nCall if the road is closed.');
  const said = useLocal('');
  return (
    <view className="gap-2">
      <Composer
        bind={draft}
        label="Message"
        placeholder="Message Kai"
        onSubmit={({ text }) => { said.set(`Sent ${text.split('\n').length} lines`); draft.set(''); }}
        startContent={<IconButton label="Attach a file" icon="attach" variant="ghost" onClick={() => said.set('Asked for a file')} />}
        data-testid="long"
      />
      {said.value !== '' && <text role="status" className="text-footnote text-muted">{said.value}</text>}
    </view>
  );
}

/** What is attached sits inside the composer, over the text; a long paste becomes a block beside it. */
export function Attached() {
  const draft = useLocal('The route and the packing list.');
  const files = useLocal<readonly string[]>(['Route.gpx', 'Packing list.pdf']);
  const sent = useLocal('');
  return (
    <view className="gap-2">
    <Composer
      bind={draft}
      label="Message"
      placeholder="Message Kai"
      onSubmit={({ text, pasted }) => { sent.set(`Sent “${text}” with ${files.value.length} files and ${pasted.length} pasted`); draft.set(''); files.set([]); }}
      startContent={<IconButton label="Attach a file" icon="attach" variant="ghost" onClick={() => files.set([...files.value, `File ${files.value.length + 1}.pdf`])} />}
      onAttach={({ files: added }) => files.set([...files.value, ...added.map(file => file.name ?? 'Pasted image')])}
      attachments={files.value.length === 0 ? undefined : files.value.map(name => (
        <Token key={name} label={name} onRemove={() => files.set(files.value.filter(each => each !== name))} />
      ))}
      data-testid="attached"
    />
    {sent.value !== '' && <text role="status" className="text-footnote text-muted">{sent.value}</text>}
    </view>
  );
}

export function StateSending() {
  return <Composer value="On my way." onChange={unused} label="Message" onSubmit={unused} sending data-testid="sending" />;
}

/** While a reply is being written the send button stops it; the next draft can be written meanwhile. */
export function Stoppable() {
  const draft = useLocal('');
  const isWriting = useLocal(true);
  return (
    <view className="gap-2">
      <text className="text-footnote text-muted" data-testid="stoppable-status">{isWriting.value ? 'Writing a reply…' : 'Stopped'}</text>
      <Composer bind={draft} label="Message" placeholder="Message" onSubmit={() => isWriting.set(true)}
        sending={isWriting.value} onStop={() => isWriting.set(false)} data-testid="stoppable" />
    </view>
  );
}

export function StateDisabled() {
  return <Composer value="" onChange={unused} label="Message" placeholder="Message" onSubmit={unused} disabled disabledMessage="Only members can reply." />;
}

/** The home tile. */
export function Specimen() {
  return <Composer value="" onChange={unused} label="Message" placeholder="Message" onSubmit={unused} className="w-36" />;
}

/** The playground's props that are not plain values. */
export function playground() {
  return { onSubmit: unused } satisfies Partial<ComposerProps>;
}

/** The wait stands in for the last words arriving after the microphone stops. */
export function Dictation() {
  const draft = useLocal('');
  const field = useEditor();
  const status = useLocal<ComposerDictationStatus>('idle');
  const wait = useTimer();
  const finish = () => {
    field.replaceRange(draft.value.length, draft.value.length, 'See you at eight.');
    status.set('idle');
  };
  return (
    <Composer ref={field} bind={draft} label="Message" onSubmit={() => draft.set('')}
      dictation={{
        status: status.value,
        onStart: () => status.set('listening'),
        onStop: () => { status.set('recognizing'); wait.after(1200, finish); },
        onCancel: () => { wait.cancel(); status.set('idle'); },
      }}
      data-testid="dictation" />
  );
}

/** An assistant's composer: `/` lists commands and `@` people at the caret, and a voice button sits before send. */
export function Triggers() {
  const draft = useLocal('');
  const said = useLocal('');
  const status = useLocal<ComposerDictationStatus>('idle');
  return (
    <view className="gap-2">
      <Composer
        bind={draft}
        label="Message the assistant"
        placeholder="Ask anything, / for commands, @ for people"
        onSubmit={({ text }) => { said.set(`Sent “${text}”`); draft.set(''); }}
        dictation={{
          status: status.value,
          onStart: () => { status.set('listening'); said.set('Listening'); },
          onStop: () => { status.set('idle'); said.set('Stopped listening'); },
        }}
        triggers={[
          {
            char: '/',
            label: 'Commands',
            items: [
              { value: 'summarize', label: 'summarize', description: 'Sum up the conversation' },
              { value: 'translate', label: 'translate', description: 'Into another language' },
              { value: 'clear', label: 'clear', description: 'Start a new conversation', insert: '' },
            ],
            onSelect: suggestion => { if (suggestion.value === 'clear') said.set('Started a new conversation'); },
          },
          {
            char: '@',
            label: 'People',
            items: [
              { value: 'ana', label: 'Ana Lima', description: 'Design' },
              { value: 'kai', label: 'Kai Chen', description: 'Trips' },
              { value: 'noor', label: 'Noor Haddad', description: 'Finance' },
            ],
          },
        ]}
        data-testid="prompt"
      />
      {said.value !== '' && <text role="status" className="text-footnote text-muted">{said.value}</text>}
    </view>
  );
}
