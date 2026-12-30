import { performance } from '@lingxia/view';

/** Epoch ms, for a handler: what an event's `timeStamp` is compared with. */
export const epochNow = (): number => Math.round(performance.timeOrigin + performance.now());
