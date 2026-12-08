import { createContext } from '@lingxia/view';

/**
 * Whether an ancestor container (such as an inactive `Carousel` page) has parked this subtree
 * off-screen. Media players pause while parked and resume when unparked only if parking was
 * what paused them.
 */
export const ParkedContext = createContext(false);
