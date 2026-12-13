// A page's declared error codes reach its View typed, through `View<typeof page>` and the hooks.
import { definePage, LxError, type } from '@lingxia/logic';
import type { PageChannel } from '@lingxia/logic/page';
import { isLxError, useAction, useChannel, useRead, type ActionErrorOf, type View } from '../../src/index.js';

const page = definePage({
  errors: type<{ OUT_OF_STOCK: { sku: string } }>(),
  actions: {
    async buy({ sku }: { sku: string }) {
      throw new LxError('out of stock', { code: 'OUT_OF_STOCK', data: { sku } });
    },
    async *restock() {
      yield 1;
    },
    async room(_params: { room: string }, channel: PageChannel<{ text: string }, never>) {
      channel.close({ code: 'OUT_OF_STOCK', message: 'closed' });
    },
  },
});

export function Shop({ actions }: View<typeof page>) {
  const buy = useAction(actions.buy);
  if (buy.status === 'failed') {
    if (isLxError(buy.error, 'OUT_OF_STOCK')) {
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
    // @ts-expect-error OUT_OF_STOKC is not a code this page fails with
    if (isLxError(buy.error, 'OUT_OF_STOKC')) void 0;
    if (buy.error.code === 'OUT_OF_STOCK') {
      const sku: string = buy.error.data.sku;
      void sku;
    }
  }
  const run = async () => {
    const outcome = await buy.run({ sku: 'tea' });
    if (!outcome.ok && isLxError(outcome.error, 'OUT_OF_STOCK')) void (outcome.error.data.sku satisfies string);
  };
  const restock = useRead(actions.restock);
  if (restock.status === 'failed' && isLxError(restock.error, 'OUT_OF_STOCK')) void (restock.error.data.sku satisfies string);
  const room = useChannel(actions.room, { params: { room: 'a' } });
  if (room.status === 'failed' && isLxError(room.error, 'OUT_OF_STOCK')) void (room.error.data.sku satisfies string);
  return <button onClick={() => void run()}>Buy</button>;
}

// A caught value is untyped: any code narrows, `data` stays unknown.
declare const caught: unknown;
if (isLxError(caught, 'ANY_APP_CODE')) {
  const code: 'ANY_APP_CODE' = caught.code;
  const data: unknown = caught.data;
  void [code, data];
}

// What `./$types` exports as `ActionError`: the page's codes, the framework's and the transport's.
type ActionError = ActionErrorOf<typeof page>;
declare const failed: ActionError;
if (isLxError(failed, 'OUT_OF_STOCK')) void (failed.data.sku satisfies string);
if (isLxError(failed, 'BRIDGE_STREAM_CLOSED')) void failed.message;
// @ts-expect-error OUT_OF_STOKC is not a code this page fails with
if (isLxError(failed, 'OUT_OF_STOKC')) void 0;
