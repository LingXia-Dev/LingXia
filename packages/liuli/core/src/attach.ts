import type { DropEvent, PasteEvent, PastedFile, TimeStamped } from '@lingxia/view';

export type AttachReason = 'drop' | 'paste';

/** Files arriving in a part: dropped from the desktop or pasted, as copies in the app's temp storage (`lx://temp/…`). */
export interface AttachEvent extends TimeStamped {
  readonly files: readonly PastedFile[];
  /** `"files"` when some could not be copied (too many, too large for temp storage, a folder): say so. */
  readonly omitted: readonly 'files'[];
  readonly reason: AttachReason;
}

export const attachOf = (event: DropEvent | PasteEvent, reason: AttachEvent['reason']): AttachEvent => ({
  files: event.files,
  omitted: event.omitted.includes('files') ? ['files'] : [],
  reason,
  timeStamp: event.timeStamp,
});
