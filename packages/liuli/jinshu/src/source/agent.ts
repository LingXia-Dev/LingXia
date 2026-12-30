import type { ProblemCode } from '../schema/types.ts';
import type { AbortSignalLike } from './signal.ts';

/**
 * Whether a call changes the person's data.
 * - `read`: it changes nothing by itself: a suggestion counts too, as the person answers it.
 * - `write`: it changes the person's data, so the host asks them first.
 */
export type JinshuToolEffect = 'read' | 'write';

/** A tool for an agent. */
export interface JinshuTool {
  readonly name: string;
  /** One line for a tool list. */
  readonly summary: string;
  readonly description: string;
  /** JSON Schema of the arguments. */
  readonly inputSchema: Readonly<Record<string, unknown>>;
  /** What a call of `run` with the same arguments would do. Nothing is done yet: ask the person first where `effect` is `write`. */
  assess(args: Record<string, unknown>, call: JinshuToolCall): Promise<JinshuToolAssessment>;
  run(args: Record<string, unknown>, call: JinshuToolCall): Promise<JinshuToolResult>;
}

/** What a call would do, worked out before the person is asked. */
export interface JinshuToolAssessment {
  readonly effect: JinshuToolEffect;
  /** What it would do, in the caller's language, for the host to show the person. */
  readonly summary: string;
}

/** Filled in by the host from the calling session; nothing here comes from the arguments. */
export interface JinshuToolCall {
  readonly caller: { readonly appId: string; readonly name: string };
  /** The caller's conversation: undo reaches only what was written in it, and an edit only what was read in it. */
  readonly conversation: string;
  /** The agent's name as the person knows it. */
  readonly agent: string;
  /** BCP 47; the words for the person are in it. */
  readonly language: string;
  /** Aborted by a timeout, the end of the conversation or the caller's Stop: the call is then answered at once and does nothing. */
  readonly signal: AbortSignalLike;
}

/**
 * Why a call did nothing: what the document said of an edit, or
 * - `FAILED`: the save did not work.
 * - `UNAVAILABLE`: the document could not be reached.
 * - `ABORTED`: the call was ended.
 */
export type JinshuToolErrorCode = ProblemCode | 'FAILED' | 'UNAVAILABLE' | 'ABORTED';

/**
 * What a call gives the model.
 * - `ok`: it is done; `data` is what the model reads.
 * - `pending-review`: it waits for the person in the document; `page` is where they answer.
 * - `error`: nothing was done, for `message`.
 */
export type JinshuToolResult =
  | { readonly status: 'ok'; readonly data: unknown }
  | { readonly status: 'pending-review'; readonly summary: string; readonly page?: string; readonly data?: unknown }
  | { readonly status: 'error'; readonly code: JinshuToolErrorCode; readonly message: string };
