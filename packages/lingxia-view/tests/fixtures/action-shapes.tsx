// How a Logic action's signature reaches the View: what it settles with across the bridge.
import { definePage } from '@lingxia/logic';
import { useAction, useRead, type View } from '../../src/index.js';

type User = { name: string };
const page = definePage({
  actions: {
    async find(_id: string): Promise<User | undefined> {
      return undefined;
    },
    async touch() {},
    async refresh(_options?: { force?: boolean }) {},
    async track(_event: { source?: string; detail?: number }) {},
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
  };
  const read = useRead(actions.find, { params: 'a' });
  if (read.status === 'done') void (read.value satisfies { readonly name: string } | null);
  const run = useAction(actions.find);
  if (run.status === 'done') void (run.value satisfies { readonly name: string } | null);
  const refresh = useAction(actions.refresh);
  return (
    <view>
      <button onClick={() => void check()}>Check</button>
      {/* An optional payload is a press handler: the press is dropped. */}
      <button onClick={actions.refresh}>Refresh</button>
      <button onClick={refresh.run}>Refresh</button>
      <button onClick={() => void actions.track({ source: 'list' })}>Track</button>
    </view>
  );
}
