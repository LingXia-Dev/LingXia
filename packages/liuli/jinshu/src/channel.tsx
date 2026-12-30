import { createContext, useContext, type ChannelAction, type JSX } from '@lingxia/view';
import type { ChannelClientMessage, ChannelParams, ChannelServerMessage } from './source/wire';

/** A page's `syncDoc` action, as `documents.serve` gives one. What goes over it is Jinshu's own. */
export type JinshuChannelAction = ChannelAction<unknown, unknown, unknown, unknown>;

/** The same, as the components read it. */
export type WireAction = ChannelAction<ChannelParams, ChannelServerMessage, ChannelClientMessage, unknown>;

const JinshuChannelContext = createContext<JinshuChannelAction | null>(null);

/** Props of `JinshuProvider`. */
export interface JinshuProviderProps {
  readonly channel: JinshuChannelAction;
  readonly children: JSX.Element | null | false;
}

/** Shares a `syncDoc` channel action with every `JinshuView` and `JinshuEditor` inside that is given a `docKey`; a component's own `channel` wins. */
export function JinshuProvider({ channel, children }: JinshuProviderProps) {
  return <JinshuChannelContext.Provider value={channel}>{children}</JinshuChannelContext.Provider>;
}

/** The channel of a component given a `docKey`: its own, else the provider's. Null for one given a `doc`, whatever is around it. */
export function useJinshuChannel(subject: { readonly docKey?: string; readonly channel?: JinshuChannelAction }): WireAction | null {
  const shared = useContext(JinshuChannelContext);
  if (subject.docKey === undefined) return null;
  const channel = subject.channel ?? shared;
  if (!channel) throw Error('Jinshu: a `docKey` needs the page\'s channel: pass `channel={actions.syncDoc}`, or wrap the page in <JinshuProvider channel={actions.syncDoc}>');
  return channel as unknown as WireAction;
}
