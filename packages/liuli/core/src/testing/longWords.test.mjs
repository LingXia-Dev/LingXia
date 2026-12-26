import assert from 'node:assert/strict';
import { test } from 'node:test';
import { renderPage } from './harness.mjs';
import { longWord, longWords } from './longWords.mjs';

const one = "[{ id: 'a', name: words, sum: 3, team: words }]";
// Every component that shows words the page's author did not write, each given one with no place to break.
const shown = {
  ActionSheet: '<ActionSheet open label={words} description={words} onOpenChange={none} items={[{ label: words, onClick: none }]} />',
  Banner: '<Banner title={words} description={words} onDismiss={none} />',
  Checkbox: '<Checkbox label={words} info={{ label: "More", content: "x" }} value={false} onChange={none} /><Checkbox label={words} optionalLabel="optional" value={false} onChange={none} />',
  CheckboxList: '<CheckboxList label="Pick" orientation="horizontal" value={[]} onChange={none} items={[{ value: "a", label: words }, { value: "b", label: "B" }]} /><CheckboxList label={words} value={[]} onChange={none} items={[{ value: "a", label: words, description: words }, { value: "b", label: words, endContent: <text>3</text> }]} />',
  Citation: '<CitationGroup sources={[{ id: "a", title: words, site: words, excerpt: words }]} onOpen={none} data-testid="claim"><text>Claim<Citation source="a" /></text></CitationGroup>',
  CodeBlock: '<CodeBlock code={words} language="ts" /><CodeBlock code={words} language="ts" wrapped />',
  Combobox: '<Combobox label={words} value="" onChange={none} items={[{ value: "a", label: words, description: words }]} data-testid="pick" />',
  CommentThread: '<CommentThread label="Comments" comments={[{ id: "1", author: { name: words }, at: "2026-06-17T09:00", text: words }]} />',
  Composer: '<Composer label="Reply" value="" onChange={none} onSubmit={none} data-testid="reply" />',
  Details: '<Details label={words} description={words}><text>Body</text></Details>',
  Dialog: '<Dialog open label={words} description={words} onOpenChange={none} hasCloseButton headerEnd={<Button label="Edit" />}><text>Body</text></Dialog>',
  EmptyState: '<EmptyState title={words} description={words} />',
  FileInput: '<FileInput label={words} files={[{ id: "1", name: words, detail: words, failed: true }]} onPick={none} onRemove={none} />',
  Item: '<ItemList label="Places"><Item label={words} description={words} /></ItemList>',
  Lightbox: '<Lightbox open items={[{ src: "a.png", alt: "A", caption: words }]} label="Pictures" onOpenChange={none} />',
  LogStream: '<LogStream label="Build" items={[{ id: "1", time: 0, level: "info", text: words, source: "web" }]} />',
  Markdown: '<Markdown source={`# ${words}\\n\\n${words} and [${words}](https://example.com)\\n\\n- ${words}\\n\\n1. ${words}\\n\\n> ${words}\\n\\n| ${words} | Page |\\n| --- | --- |\\n| Harbor | ${words} |\\n\\nText[^1]\\n\\n\\`\\`\\`\\n${words}\\n\\`\\`\\`\\n\\n[^1]: ${words}`} />',
  Menu: '<Menu open label="Actions" onOpenChange={none} items={[{ label: words, description: words, onClick: none, endContent: <text>3</text> }]}><Button label="Open" /></Menu>',
  MessageBubble: '<MessageBubble author={words} text={words} avatar={<Avatar name="Kai" />} /><MessageReasoning text={words} defaultOpen /><MessageBubble side="end"><Markdown source={words} /></MessageBubble><view className="self-stretch"><MessageNote text={words} /></view><MessageToolCall label={words} status="done" defaultOpen><text>{words}</text></MessageToolCall>',
  MetadataList: '<MetadataList label="Facts" items={[{ label: "Address", value: words }]} />',
  NavList: '<NavList label="Places" value="a" onChange={none} sections={[{ id: "s", title: words, items: [{ value: "a", label: "Harbor" }] }]} />',
  Popover: '<Popover open title={words} hasCloseButton onOpenChange={none} content={<text>Body</text>}><Button label="Open" /></Popover>',
  Progress: '<Progress label={words} value={3} max={8} valueLabel="3 of 8" /><view className="items-center"><Spinner label={words} /></view>',
  RadioGroup: '<RadioGroup label="Pick" orientation="horizontal" value="a" onChange={none} items={[{ value: "a", label: words }, { value: "b", label: "B" }]} /><RadioGroup label={words} value="a" onChange={none} items={[{ value: "a", label: words, description: words }, { value: "b", label: words, endContent: <text>3</text> }]} />',
  Schedule: '<Schedule label="Team" today="2026-06-17" defaultView="list" events={[{ id: "1", title: words, detail: words, start: "2026-06-17T09:00", end: "2026-06-17T10:00" }]} />',
  SearchField: '<SearchField label="Find" bind={find} filters={{ fields: [{ id: "team", label: "Team", kind: "choice", options: [{ value: "x", label: words }] }], value: [], onChange: none }} data-testid="find" />',
  Section: '<Section title={words} description={words} action={<Button label="Edit" />}><text>Body</text></Section>',
  Switch: '<Switch label={words} description={words} value={false} onChange={none} /><Switch label={words} info={{ label: "More", content: "x" }} value={false} onChange={none} />',
  Table: `<Table label="Teams" layout="stacked" keyField="id" columns={[{ field: 'name', header: 'Name' }, { field: 'sum', header: 'Sum', align: 'end' }, { field: 'team', header: 'Team' }]} rows={${one}} />
    <Table label="By team" layout="columns" groupBy={row => row.team} keyField="id" columns={[{ field: 'name', header: 'Name' }]} rows={${one}} />
    <Table label="None" keyField="id" columns={[{ field: 'name', header: 'Name' }]} rows={[]} emptyLabel={words} emptyHint={words} />
    <Table label="Failed" keyField="id" columns={[{ field: 'name', header: 'Name' }]} rows={[]} error={words} onRetry={none} />`,
  TextInput: '<TextInput label={words} description={words} value="" onChange={none} status={{ type: "error", message: words }} /><TextInput label={words} optionalLabel="optional" info={{ label: "More", content: "x" }} value="" onChange={none} />',
  Toast: '<ToastFace message={words} onDismiss={none} /><ToastFace message={words} action={{ label: "Undo it now", onClick: none }} onDismiss={none} />',
  Tokenizer: '<Tokenizer label={words} value={[]} onChange={none} suggestions={[words]} data-testid="tags" />',
  Tooltip: '<Tooltip open content={words}><Button label="Open" /></Tooltip>',
  VideoPlayer: '<VideoPlayer player={film} src="https://example.com/a.mp4" label="Film" subtitles={[{ id: "en", label: "English", cues: [{ start: 0, end: 60, text: words }] }]} activeSubtitleId="en" />',
};

test('a word longer than the line is cut at the edge in every component that shows words from data', async () => {
  const screen = await renderPage(linked => `import { ${Object.keys(shown).filter(name => name !== 'Toast').join(', ')}, Avatar, Button, CitationGroup, ItemList, MessageNote, MessageReasoning, MessageToolCall, Spinner } from '@liulidesign/core';
    import { useLocal, useVideo } from '@lingxia/view';
    import { ToastFace } from ${JSON.stringify(`${linked}/src/internal/ToastFace`)};
    const words = ${JSON.stringify(`See ${longWord} for it`)};
    const none = () => {};
    export function render() { const film = useVideo(), find = useLocal(''); return <page>${Object.entries(shown).map(([name, jsx]) => `<view data-testid="${name}">${jsx}</view>`).join('')}</page>; }`);
  screen.press(screen.getByTestId('claim-mark-a'));
  screen.paste(screen.getByTestId('reply'), { text: `${longWord}\n`.repeat(9) });
  screen.press(screen.queryAll(node => node.tag === 'button' && node.props.ariaLabel?.startsWith('Pasted text'))[0]);
  screen.press(screen.getByTestId('pick'));
  screen.type(screen.getByTestId('tags'), 'see');
  screen.type(screen.getByTestId('find'), 'see');
  const wrong = Object.keys(shown).flatMap(name => {
    const texts = longWords(screen.getByTestId(name));
    return texts.length === 0 ? [`${name}: shows the word nowhere`] : texts.filter(({ fault }) => fault).map(({ fault }) => `${name}: ${fault}`);
  });
  assert.deepEqual(wrong, []);
});
