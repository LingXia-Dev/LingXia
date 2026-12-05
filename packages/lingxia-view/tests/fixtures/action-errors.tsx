// A page's declared error codes reach its View typed, through `View<typeof page>` and the hooks.
import { definePage, LxError, type } from '@lingxia/logic';
import type { PageChannel } from '@lingxia/logic/page';
import { isLxError, useAction, useChannel, useRequest, type View } from '../../src/index.js';

const page = definePage({
  errors: type<{ E_OUT_OF_STOCK: { sku: string } }>(),
  actions: {
    async buy({ sku }: { sku: string }) {
      throw new LxError('out of stock', { code: 'E_OUT_OF_STOCK', data: { sku } });
    },
    async *restock() {
      yield 1;
    },
    async room(_params: { room: string }, channel: PageChannel<{ text: string }, never>) {
      channel.close({ code: 'E_OUT_OF_STOCK', message: 'closed' });
    },
  },
});

export function Shop({ actions }: View<typeof page>) {
  const buy = useAction(actions.buy);
  if (buy.status === 'failed') {
    if (isLxError(buy.error, 'E_OUT_OF_STOCK')) {
      const sku: string = buy.error.data.sku;
      void sku;
    }
    // Framework codes stay in the union.
    if (isLxError(buy.error, 'E_NETWORK')) void buy.error.data;
    // Transport codes reach every action too.
    if (isLxError(buy.error, 'BRIDGE_STREAM_CLOSED')) void buy.error.message;
    if (buy.error.code === 'BRIDGE_METHOD_NOT_FOUND') void buy.error.message;
    // @ts-expect-error BRIDGE_STREAM_CLOSD is not a transport code
    if (isLxError(buy.error, 'BRIDGE_STREAM_CLOSD')) void 0;
    // @ts-expect-error E_OUT_OF_STOKC is not a code this page fails with
    if (isLxError(buy.error, 'E_OUT_OF_STOKC')) void 0;
    if (buy.error.code === 'E_OUT_OF_STOCK') {
      const sku: string = buy.error.data.sku;
      void sku;
    }
  }
  const run = async () => {
    const outcome = await buy.run({ sku: 'tea' });
    if (!outcome.ok && isLxError(outcome.error, 'E_OUT_OF_STOCK')) void (outcome.error.data.sku satisfies string);
  };
  const restock = useRequest(actions.restock);
  if (restock.status === 'failed' && isLxError(restock.error, 'E_OUT_OF_STOCK')) void (restock.error.data.sku satisfies string);
  const room = useChannel(actions.room, { params: { room: 'a' } });
  if (room.status === 'failed' && isLxError(room.error, 'E_OUT_OF_STOCK')) void (room.error.data.sku satisfies string);
  return <button onClick={() => void run()}>Buy</button>;
}

// A caught value is untyped: any code narrows, `data` stays unknown.
declare const caught: unknown;
if (isLxError(caught, 'E_ANY_APP_CODE')) {
  const code: 'E_ANY_APP_CODE' = caught.code;
  const data: unknown = caught.data;
  void [code, data];
}
