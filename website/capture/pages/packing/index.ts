import { definePage, lx } from '@lingxia/logic';

interface Item { id: number; text: string; done: boolean }

export default definePage({
  data: {
    items: [
      { id: 1, text: lx.app.t('packing.tent'), done: true },
      { id: 2, text: lx.app.t('packing.bags'), done: true },
      { id: 3, text: lx.app.t('packing.stove'), done: false },
      { id: 4, text: lx.app.t('packing.rain'), done: false },
      { id: 5, text: lx.app.t('packing.aid'), done: false },
      { id: 6, text: lx.app.t('packing.lamp'), done: false },
      { id: 7, text: lx.app.t('packing.map'), done: false },
      { id: 8, text: lx.app.t('packing.coffee'), done: false },
    ] as Item[],
  },
  actions: page => ({
    add({ text }: { text: string }) {
      page.update(d => { d.items.push({ id: Date.now(), text, done: false }); });
    },
    toggle({ id }: { id: number }) {
      page.update(d => {
        const item = d.items.find(i => i.id === id);
        if (item) item.done = !item.done;
      });
    },
  }),
});
