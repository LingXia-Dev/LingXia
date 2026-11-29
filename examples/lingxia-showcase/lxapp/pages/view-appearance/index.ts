import { definePage } from '@lingxia/logic';
export default definePage({
  data: { only: '' },
  setup({ params, state }) {
    if (typeof params.only === 'string' && params.only) {
      state.only = params.only;
    }
    return {};
  },
});
