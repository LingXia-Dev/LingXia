import type { ChannelClientMessage } from '../source/wire';

/** A page's message holds at most 65,536 bytes; a piece leaves some for what goes around its text. */
const PIECE_BYTES = 60_000;

/** The text of a message cut to what one message holds, never between the halves of a surrogate pair. */
export function piecesOf(text: string): string[] {
  const pieces: string[] = [];
  let from = 0;
  let bytes = 0;
  for (let at = 0; at < text.length; at++) {
    const code = text.charCodeAt(at);
    const isHigh = code >= 0xd800 && code < 0xdc00;
    // A quote or backslash is escaped once more on the way; a pair's four bytes are counted at its first half.
    const size = code === 0x22 || code === 0x5c ? 2 : code < 0x80 ? 1 : code < 0x800 ? 2 : isHigh ? 4 : code >= 0xdc00 && code < 0xe000 ? 0 : 3;
    if (bytes + size > PIECE_BYTES) {
      pieces.push(text.slice(from, at));
      from = at;
      bytes = 0;
    }
    bytes += size;
  }
  pieces.push(text.slice(from));
  return pieces;
}

/**
 * The one way out of a page: a message too large for the channel goes as pieces of its JSON, which the source
 * joins and takes as one. False when it could not be sent, with nothing of it taken.
 */
export function sendTo(channel: { send(message: ChannelClientMessage): void }, message: ChannelClientMessage): boolean {
  try {
    channel.send(message);
    return true;
  } catch {
    const pieces = piecesOf(JSON.stringify(message));
    if (pieces.length < 2) return false;
    try {
      pieces.forEach((data, index) => channel.send({ t: 'piece', index, data, last: index === pieces.length - 1 }));
      return true;
    } catch {
      return false;
    }
  }
}
