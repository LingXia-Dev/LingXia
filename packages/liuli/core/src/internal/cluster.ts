import { createContext, useContext } from '@lingxia/view';

/** The glass a control sits in: a `bar`'s region or a `dialog`'s actions. */
export const ClusterContext = createContext<'bar' | 'dialog' | null>(null);
/** Controls in a glass capsule follow its rounded corners. */
export const useInCluster = () => useContext(ClusterContext) !== null;
/** In a glass bar the bar is the surface, so a button that names no variant is `ghost`. */
export const useInGlassBar = () => useContext(ClusterContext) === 'bar';
