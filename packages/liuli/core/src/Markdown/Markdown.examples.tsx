import { useLocal } from '@lingxia/view';
import { Markdown } from './Markdown';

const note = `# Trip to the coast

We leave on **Friday at 7:30** and are back *Sunday evening*. The house is
[ten minutes from the beach](https://example.com/house), and the key is in the lockbox.
Ferry times are at www.ferries.example/summer, or ask desk@ferries.example.

## To pack

- [x] Tent and pegs
- [x] Stove, with a spare canister
- [ ] Rain jackets
- [ ] Charger for the camera

## On the way

1. Fuel before the motorway
2. Lunch in Setúbal
3. Call ahead if we are later than six
`;

/** A note: headings, emphasis, links (a bare address and an e-mail too), a task list and a numbered list. */
export function Note() {
  const opened = useLocal('');
  return (
    <view className="gap-3">
      <Markdown source={note} onLinkClick={opened.set} data-testid="note" />
      {opened.value !== '' && <text role="status" className="text-footnote text-muted">{`Opened ${opened.value}`}</text>}
    </view>
  );
}

const reference = `Set the token before the first call, then check the reply's \`status\`.

\`\`\`ts
const reply = await fetch('/api/notes', { headers: { authorization: token } });
if (reply.status === 401) await signIn();
\`\`\`

| Status | Meaning | Retry |
|:--|:--|--:|
| 200 | The notes | no |
| 401 | Signed out | once |
| 429 | Too many calls | after 30 s |

> A reply over 512 KiB is streamed. Read it once.
`;

/** Reference text: inline code, a code block that scrolls sideways, a table and a quote. */
export function Reference() {
  return <Markdown source={reference} data-testid="reference" />;
}

/** Small, for a comment or a card. */
export function Comment() {
  return <Markdown size="sm" source={'Looks right to me. Two things:\n\n- the total should use ~~gross~~ **net**\n- see `summary.ts`, line 40'} data-testid="comment" />;
}

const article = `## The ridge walk at dawn

Start from the car park before six[^light], and the sun clears the far hills as you reach the first top.

The path back is easy going; allow two hours in all[^time].

[^light]: Earlier in June, when it is light enough by half past four.
[^time]: Three with a stop for breakfast on the top.`;

/** An article with footnotes, listed at the end and numbered as they are cited. */
export function Article() {
  return <Markdown source={article} data-testid="article" />;
}

/** The home tile. */
const trip = 'The harbour at seven, before the boats went out.\n\n![The harbour at dawn, boats at their moorings](public/photos/photo-3.png)\n\nThe route map did not upload; its description stands in.\n\n![Route map: the coast path from the harbour to the lighthouse](public/photos/route-map.png)';

/** Pictures alone in their paragraphs, at most the text's width; one that cannot load reads as its description. */
export function Picture() {
  return <Markdown source={trip} data-testid="picture" />;
}

export function Specimen() {
  return <Markdown size="sm" source={'**Notes**\n\n- [x] Draft\n- [ ] Review'} />;
}
