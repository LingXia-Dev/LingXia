import { definePage } from '@lingxia/logic';
export default definePage({
  data: { only: '' },
  setup(page) {
    if (typeof page.params.only === 'string' && page.params.only) {
      const only = page.params.only;
      page.update(d => {
        d.only = only;
      });
    }
    return {};
  },
});
