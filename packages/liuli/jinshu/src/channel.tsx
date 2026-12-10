import { createContext, useContext, type PageChannel, type JSX } from '@lingxia/view';
import type { ChannelClientMessage, ChannelParams, ChannelServerMessage } from './source/types';

export type JinshuChannelAction = (
  params: ChannelParams,
  channel: PageChannel<ChannelServerMessage, ChannelClientMessage>,
) => unknown;

const JinshuChannelContext = createContext<JinshuChannelAction | null>(null);

export interface JinshuProviderProps {
  readonly channel: JinshuChannelAction;
  readonly children: JSX.Element | null | false;
}

/** Shares a `syncDoc` channel action with every `JinshuView` and `JinshuEditor` inside; a component's own `channel` wins. */
export function JinshuProvider({ channel, children }: JinshuProviderProps) {
  return <JinshuChannelContext.Provider value={channel}>{children}</JinshuChannelContext.Provider>;
}

export function useJinshuChannelContext(): JinshuChannelAction | null {
  return useContext(JinshuChannelContext);
}
