// How a Logic action's signature reaches the View: what it settles with across the bridge.
import { definePage } from '@lingxia/logic';
import type { PageChannel } from '@lingxia/logic/page';
import { useAction, useChannel, useRead, type View } from '../../src/index.js';

type User = { name: string };
const page = definePage({
  actions: {
    async find(_id: string): Promise<User | undefined> {
      return undefined;
    },
    async touch() {},
    async refresh(_options?: { force?: boolean }) {},
    async track(_event: { source?: string; detail?: number }) {},
    async anything(_payload: any) {},
    async ticker(_params: unknown, _channel: PageChannel<number, string>) {},
    async lone(_channel: PageChannel<number, string>) {},
    async rename(_id: string, _title: string) {},
    async *ticks(): AsyncGenerator<number, string | undefined> { yield 1; return undefined; },
    async *count(): AsyncGenerator<number, void> { yield 1; },
    async ping() {},
    save(d: Date) { return d.getTime(); },
    items(): AsyncIterable<number> { return (async function* () { yield 1; })(); },
  },
});

export function Users({ actions }: View<typeof page>) {
  const check = async () => {
    // `undefined` crosses JSON as `null`, so the View sees `null`, never `undefined`.
    const user = await actions.find('a');
    if (user === null) return;
    void (user.name satisfies string);
    // @ts-expect-error the View never receives undefined
    const missing: undefined = await actions.find('b');
    void missing;
    const nothing: null = await actions.touch();
    void nothing;
    // A stream's return crosses as a call's does: no value is null.
    const last = await actions.ticks().result;
    void (last satisfies string | null);
    // @ts-expect-error the View never receives undefined
    const lastMissing: string | undefined = await actions.ticks().result;
    void lastMissing;
    const none: null = await actions.count().result;
    void none;
  };
  const read = useRead(actions.find, { params: 'a' });
  if (read.status === 'done') void (read.value satisfies { readonly name: string } | null);
  const signal = new AbortController().signal;
  void actions.ping(undefined, { signal });
  void useAction(actions.ping).run(undefined, { signal });
  // @ts-expect-error cancellation options always follow the payload
  void actions.ping({ signal });
  const run = useAction(actions.find);
  if (run.status === 'done') void (run.value satisfies { readonly name: string } | null);
  const refresh = useAction(actions.refresh);
  const ticking = useAction(actions.ticks);
  if (ticking.status === 'done') void (ticking.result satisfies string | null);
  const reading = useRead(actions.ticks);
  if (reading.status === 'done') void (reading.result satisfies string | null);
  const track = useAction(actions.track);
  void track.run({ detail: 2 });
  void useRead(actions.track, { params: { source: 'x' } });
  void actions.anything({ any: 1 });
  // Params come first, and a channel without any takes no options.
  const ticker = useChannel(actions.ticker);
  void ticker;
  // @ts-expect-error a Date payload cannot cross the bridge
  void actions.save(new Date());
  void (actions.save satisfies { "LingXia type error": string });
  // @ts-expect-error only a (params, channel) action opens a channel
  useChannel(actions.ping);
  // An action returning any async iterable is a stream; one not written async * declares no return.
  const items = useAction(actions.items);
  if (items.status === 'streaming') void (items.value satisfies number);
  void (items.result satisfies unknown);
  const firstItems = useRead(actions.items);
  void firstItems;
  // @ts-expect-error a lone channel parameter names the (params, channel) shape
  useChannel(actions.lone);
  // @ts-expect-error a second payload is reported, not a silent never
  void actions.rename('a', 'b');
  void (actions.lone satisfies { "LingXia type error": string });
  void (actions.rename satisfies { "LingXia type error": string });
  return (
    <view>
      <button onClick={() => void check()}>Check</button>
      {/* An optional payload is a press handler: the press is dropped. */}
      <button onClick={actions.refresh}>Refresh</button>
      <button onClick={refresh.run}>Refresh</button>
      <button onClick={() => void actions.track({ source: 'list' })}>Track</button>
      {/* A required payload is never filled by the press, even one a ClickEvent would satisfy. */}
      {/* @ts-expect-error the press is dropped, so track would run without its payload */}
      <button onClick={actions.track}>Track</button>
      {/* @ts-expect-error as above, through the hook */}
      <button onClick={track.run}>Track</button>
    </view>
  );
}
