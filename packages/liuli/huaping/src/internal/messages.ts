import { notJson } from '../schema/json';
import type { ClientMessage } from '../source/types';

/** A page's message holds at most 65,536 bytes; some are kept for what goes around the ops. */
export const MOST_BYTES = 60_000;

export function bytesOf(value: unknown): number {
  const text = JSON.stringify(value);
  let bytes = text.length;
  for (let i = 0; i < text.length; i++) {
    const code = text.charCodeAt(i);
    // Half of a surrogate pair is two of its four bytes.
    if (code > 0x7f) bytes += code > 0x7ff && (code < 0xd800 || code > 0xdfff) ? 2 : 1;
  }
  return bytes;
}

/** Whether View would take it at all, now or later. */
export const isSendable = (message: ClientMessage) => !notJson(message, '', 64) && bytesOf(message) <= 65_536;

/** As many of the ids as one message holds. */
export function idsThatFit(ids: readonly string[]): readonly string[] {
  let size = 1_000;
  const end = ids.findIndex(id => (size += bytesOf(id) + 1) > MOST_BYTES);
  return end < 0 ? ids : ids.slice(0, end);
}

function* piecesOf(text: string): Generator<string> {
  for (let at = 0; at < text.length; ) {
    let piece = text.slice(at, at + MOST_BYTES - 1_000);
    while (bytesOf(piece) > MOST_BYTES) piece = piece.slice(0, piece.length >> 1);
    // Half of a surrogate pair would not outlive the way.
    if (/[\ud800-\udbff]$/.test(piece) && at + piece.length < text.length) piece = piece.slice(0, -1);
    yield piece;
    at += piece.length;
  }
}

/** The messages one batch goes in. A large one goes ahead as pieces of its JSON, so that it still lands as one. */
export function* messagesOf(batch: Extract<ClientMessage, { t: 'ops' }>): Generator<ClientMessage> {
  if (bytesOf(batch.ops) <= MOST_BYTES) return yield batch;
  for (const data of piecesOf(JSON.stringify(batch.ops))) yield { t: 'piece', batch: batch.id, data };
  yield { ...batch, ops: [] };
}
