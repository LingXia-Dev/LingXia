import { definePage, type } from '@lingxia/logic';
export default definePage({
  params: type<{ only?: string }>(),
  data: { only: '' },
  setup(page) {
    if (page.params.only) {
      const only = page.params.only;
      page.update(d => {
        d.only = only;
      });
    }
    return {};
  },
});
