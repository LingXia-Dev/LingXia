import type { JinshuMediaKind } from './types.ts';

/** A file that was on its way when the source ended, or failed to get there: only the person can bring it again. */
export interface UnfinishedUpload {
  readonly blockId: string;
  readonly kind: JinshuMediaKind;
  /** Its path of the session that chose it. */
  readonly src: string;
  /** For a new file of a block that has one: that one, which the document keeps. */
  readonly over?: string;
  /** The source that has it, where that is another than the one whose draft this is in. */
  readonly by?: string;
}
