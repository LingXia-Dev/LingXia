import { useLocal } from '@lingxia/view';
import { Said } from '../example';
import { IconButton } from '../IconButton/IconButton';
import { CommentLayer, CommentPin, CommentThread, type CommentAuthor, type CommentData } from './CommentThread';

// A fixed minute, so the times read the same each time.
const now = '2026-03-04T14:15';
const ana: CommentAuthor = { name: 'Ana Lima', hue: 2 };
const kai: CommentAuthor = { name: 'Kai Chen', hue: 5 };
const lee: CommentAuthor = { name: 'Lee Park', hue: 7 };
const opening: CommentData[] = [
  { id: 'c1', author: ana, at: '2026-03-04T09:40', text: 'The headline wraps to three lines on a phone. Can we shorten it to fit on two?' },
  { id: 'c2', author: kai, at: '2026-03-04T11:05', text: 'Trying "Plan the week together" in the next draft.', edited: true },
  { id: 'c3', author: lee, at: '2026-03-04T14:02', text: 'Works for me; keep the subtitle as it is.' },
];

/** A thread: reply in the field, resolve it once settled, and each comment's own menu at the end of its line. */
export function Thread() {
  const comments = useLocal<readonly CommentData[]>(opening);
  const resolved = useLocal(false);
  return (
    <Said>
      {say => (
        <CommentThread
          label="Comments on the headline"
          comments={comments.value}
          now={now}
          resolved={resolved.value}
          onResolvedChange={resolved.set}
          onReply={text => comments.set([...comments.value, { id: `c${comments.value.length + 1}`, author: ana, at: now, text }])}
          renderActions={comment => <IconButton icon="more" label={`More for ${comment.author.name}'s comment`} variant="ghost" size="sm" onClick={() => say(`Menu for ${comment.id}`)} />}
          data-testid="thread"
        />
      )}
    </Said>
  );
}

/** Resolved: folded to its opening comment and how many replies it has, with a way to reopen it. */
export function Resolved() {
  const resolved = useLocal(true);
  return <CommentThread label="Comments on the headline" comments={opening} now={now} resolved={resolved.value} onResolvedChange={resolved.set} data-testid="resolved" />;
}

const pins = [
  { id: 'p1', author: ana, x: 0.3, y: 0.32, replies: 2, comments: opening },
  { id: 'p2', author: lee, x: 0.72, y: 0.64, replies: 0, comments: [{ id: 'd1', author: lee, at: '2026-03-04T13:20', text: 'Is this the final crop? The horizon sits a little high.' }] },
  { id: 'p3', author: kai, x: 0.58, y: 0.2, replies: 1, resolved: true, comments: [
    { id: 'e1', author: kai, at: '2026-03-03T16:10', text: 'Brighten the sky a touch.' },
    { id: 'e2', author: ana, at: '2026-03-03T17:30', text: 'Done in the new export.' },
  ] },
];

/** Pins on a picture: a tap on one opens its thread below, a tap on the picture says where a new one would go. */
export function Pins() {
  const chosen = useLocal<string | null>('p1');
  const open = pins.find(pin => pin.id === chosen.value);
  return (
    <Said>
      {say => (
        <view className="self-stretch gap-3">
          <CommentLayer
            pins={pins.map(pin => (
              <CommentPin key={pin.id} author={pin.author} x={pin.x} y={pin.y} replies={pin.replies} resolved={pin.resolved} selected={pin.id === chosen.value}
                onClick={() => chosen.set(pin.id === chosen.value ? null : pin.id)} data-testid={`pin-${pin.id}`} />
            ))}
            onPlace={({ x, y }) => say(`New comment at ${Math.round(x * 100)}%, ${Math.round(y * 100)}%`)}
            data-testid="photo"
          >
            <image src="public/photos/photo-1.png" alt="Draft of the hero picture" className="w-full h-60 rounded-container object-cover" />
          </CommentLayer>
          {open && <CommentThread label={`Comments by ${open.author.name}`} comments={open.comments} now={now} resolved={open.resolved} onReply={text => say(`Replied: ${text}`)} data-testid="pinned" />}
        </view>
      )}
    </Said>
  );
}

export function Specimen() {
  return <CommentThread label="Comments" comments={[{ id: 'tile', author: ana, at: '2026-03-04T09:40', text: 'Shorten it?' }]} now={now} className="w-40 max-w-full" />;
}
