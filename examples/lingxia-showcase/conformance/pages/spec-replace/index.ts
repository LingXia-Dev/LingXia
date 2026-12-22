import { definePage, lx, type } from '@lingxia/logic';

interface ReplaceEvent {
  event: 'load' | 'unload';
  inst: number;
  step?: string;
  initialCount?: number;
}

const events: ReplaceEvent[] = [];
let seq = 0;

export default definePage({
  params: type<{ step?: string }>(),
  data: {
    inst: 0,
    step: '',
    logicCount: 0,
    events: [] as ReplaceEvent[],
  },
  setup(page) {
    const inst = ++seq;
    return {
      onLoad(params?: { step?: string }) {
        const step = typeof params?.step === 'string' ? params.step : '';
        events.push({ event: 'load', inst, step, initialCount: page.data.logicCount });
        page.set({ inst, step, logicCount: 1, events: [...events] });
      },
      onUnload() {
        events.push({ event: 'unload', inst });
      },
      actions: {
        bumpLogic() {
          page.update((d) => {
            d.logicCount += 1;
          });
        },
        replaceSelf(input: { step: string }) {
          return lx.nav.go({ page: 'spec-replace', params: { step: input.step } }, { replace: true });
        },
      },
    };
  },
});
