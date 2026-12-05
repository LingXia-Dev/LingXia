// The action model in one page: each action is a Logic function the View calls
// through `useView().actions`; state flows back only through `page.update`.
import { definePage, LxError, type } from '@lingxia/logic';

export type Drink = 'tea' | 'coffee';

const PRICES: Record<Drink, number> = { tea: 4.5, coffee: 3.25 };

const sleep = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));

export default definePage({
  // The app's own error codes, each with its data: the View narrows them by code.
  errors: type<{ E_ORDER_NOT_FOUND: { id: number } }>(),
  data: {
    count: 0,
    name: 'LingXia',
    streamEnd: 'none' as 'none' | 'finished' | 'canceled',
  },
  setup: page => ({
    actions: {
      // 1. Typed args in, a value out: the View awaits it.
      quote({ drink, qty }: { drink: Drink; qty: number }) {
        return { drink, qty, total: Math.round(PRICES[drink] * qty * 100) / 100 };
      },

      // 2. Only Logic changes page state.
      increment(by: number) {
        page.update(d => { d.count += by; });
      },
      rename({ name }: { name: string }) {
        page.update(d => { d.name = name.trim() || 'LingXia'; });
      },

      // 3. Async: the View's call stays pending until this resolves.
      async greet({ name }: { name: string }) {
        const started = Date.now();
        await sleep(1000);
        return { greeting: `Hello, ${name}`, tookMs: Date.now() - started };
      },

      // 4. A coded throw reaches the View with its code and data; any other throw is E_INTERNAL.
      async findOrder({ id }: { id: number }) {
        if (id === 1) return { id, item: 'tea', qty: 2 };
        if (id === 404) throw new LxError(`no order ${id}`, { code: 'E_ORDER_NOT_FOUND', data: { id } });
        throw new Error('order store is not open');
      },

      // 5. A stream: each yield is an item, the return value ends it, `finally` runs on cancel too.
      async *progress({ steps }: { steps: number }) {
        let finished = false;
        try {
          for (let step = 1; step <= steps; step++) {
            await sleep(300);
            yield { step, steps };
          }
          finished = true;
          return { steps };
        } finally {
          page.update(d => { d.streamEnd = finished ? 'finished' : 'canceled'; });
        }
      },
    },
  }),
});
