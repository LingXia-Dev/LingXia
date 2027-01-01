import { type ChannelAction, type Child, createContext, useContext } from '@lingxia/view';

/** A page's `syncDrawing` action: what `HuapingSources.serve` answers. */
export type HuapingChannelAction = ChannelAction<unknown, unknown, unknown, unknown>;

const HuapingChannelContext = createContext<HuapingChannelAction | null>(null);

/** Props of `HuapingProvider`. */
export interface HuapingProviderProps {
  /** The page's `syncDrawing` action, which `HuapingSources.serve` answers in Logic. */
  readonly channel: HuapingChannelAction;
  readonly children: Child;
}

/** Shares a `syncDrawing` action with every `HuapingView` and `HuapingEditor` inside; a component's own `channel` wins. */
export function HuapingProvider({ channel, children }: HuapingProviderProps) {
  return <HuapingChannelContext.Provider value={channel}><>{children}</></HuapingChannelContext.Provider>;
}

export function useHuapingChannel(own?: HuapingChannelAction): HuapingChannelAction {
  const shared = useContext(HuapingChannelContext);
  const channel = own ?? shared;
  if (!channel) throw Error('Huaping: pass `channel`, or wrap the page in <HuapingProvider channel={actions.syncDrawing}>');
  return channel;
}
