import { performance } from '@lingxia/view';

/** Epoch ms, for a handler: what a change is stamped with. */
export const epochNow = () => Math.round(performance.timeOrigin + performance.now());
