import { definePage, type } from '@lingxia/logic';

export default definePage({
  params: type<{ id?: string }>(),
  data: {
    selectedId: null as string | null,
    items: [
      { id: 'ord-101', title: 'Order #101', status: 'Paid', detail: 'Express delivery to Shenzhen · 3 items' },
      { id: 'ord-102', title: 'Order #102', status: 'Processing', detail: 'Warehouse pickup · 1 item' },
      { id: 'ord-103', title: 'Order #103', status: 'Shipped', detail: 'Standard shipping · 5 items' },
    ],
  },
  setup(page) {
    return {
      onLoad({ id }) {
        // A deep link `?id=7` opens straight onto that detail; ListDetail handles the back path.
        if (id) page.update(d => { d.selectedId = id; });
      },
      actions: {
        selectItem(payload?: { id: string | null }) {
          page.update(d => { d.selectedId = payload?.id ?? null; });
        },
      },
    };
  },
});
