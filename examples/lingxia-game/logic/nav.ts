import { lx } from '@lingxia/logic';

/**
 * Back to the game list: the open list, closing the pages above it, or the list in place of this
 * page when it is not open (a game opened directly).
 */
export const toGames = () => lx.nav.go({ page: 'home' }, { reuse: true, replace: true });
