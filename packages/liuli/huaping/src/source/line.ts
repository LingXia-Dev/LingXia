import type { HuapingChannel, ServerMessage } from './types.ts';

/** Characters of JSON one piece carries. What waits for a page that does not listen yet may take 1 MiB in all, two bytes a character. */
const MOST_CHARS = 80_000;
/** Pieces under way at a time. */
const MOST_AHEAD = 3;

function* piecesOf(text: string): Generator<ServerMessage> {
  for (let at = 0; at < text.length; ) {
    let data = text.slice(at, at + MOST_CHARS);
    // Half of a surrogate pair would not outlive the way.
    if (/[\ud800-\udbff]$/.test(data) && at + data.length < text.length) data = data.slice(0, -1);
    at += data.length;
    yield { t: 'piece', data, isLast: at >= text.length };
  }
}

/** The way to one page. A large message goes as pieces of its JSON, each sent as the page takes them in, and what is said meanwhile waits behind it. */
export interface Line {
  send(message: ServerMessage): void;
  /** The page took a piece in. */
  taken(): void;
}

export function lineTo(channel: HuapingChannel): Line {
  const waiting: Iterator<ServerMessage>[] = [];
  let next: ServerMessage | null = null;
  let ahead = 0;
  function* inPieces(message: ServerMessage): Generator<ServerMessage> {
    const text = JSON.stringify(message);
    if (text.length > MOST_CHARS) yield* piecesOf(text);
    else yield message;
  }
  const pump = () => {
    for (;;) {
      while (!next && waiting.length) {
        const { done, value } = waiting[0].next();
        if (done) waiting.shift();
        else next = value;
      }
      if (!next || (next.t === 'piece' && ahead >= MOST_AHEAD)) return;
      if (next.t === 'piece') ahead += 1;
      const message = next;
      next = null;
      try {
        channel.send(message);
      } catch {
        // Closed a moment ago; `closed` is about to say so.
        waiting.length = 0;
        return;
      }
    }
  };
  return {
    send(message) {
      waiting.push(inPieces(message));
      pump();
    },
    taken() {
      ahead = Math.max(0, ahead - 1);
      pump();
    },
  };
}
