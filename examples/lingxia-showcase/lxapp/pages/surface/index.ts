import { definePage, type, type JsonValue, type PageParams } from '@lingxia/logic';

export default definePage({
  // Shows whatever query it was opened with.
  params: type<PageParams>(),
  // The opener may send anything; this page answers with what was typed before it closes.
  messages: type<{ in: JsonValue; out: { message: string; timestamp: number } }>(),
  data: {
    queryString: '',
    // `surface.show()` / `hide()` fire onShow / onHide as navigation does.
    showCount: 0,
    hideCount: 0,
    lastLifecycle: 'onLoad',
    // Messages the opener sent down its handle.
    inboundCount: 0,
    lastInbound: '',
    /** How this page is shown: as a window or float opened with `lx.nav.open`. */
    placement: 'page' as 'page' | 'window' | 'float',
    hasOpener: false,
  },
  setup(page) {
    return {
      onLoad(options) {
        const queryString = Object.entries(options)
          .map(([key, value]) => `${key}=${Array.isArray(value) ? value.join(',') : String(value ?? '')}`)
          .join('&');
        page.set({ queryString, placement: page.surface?.placement ?? 'page', hasOpener: page.opener !== undefined });
        // Floated or pushed, the opener is the one message line.
        page.opener?.onMessage(message => {
          page.update(d => {
            d.inboundCount += 1;
            d.lastInbound = JSON.stringify(message ?? null);
          });
        }, { signal: page.signal });
      },
      onShow() {
        page.update(d => {
          d.showCount += 1;
          d.lastLifecycle = `onShow (#${d.showCount})`;
        });
      },
      onHide() {
        page.update(d => {
          d.hideCount += 1;
          d.lastLifecycle = `onHide (#${d.hideCount})`;
        });
      },
      actions: {
        async logSurfaceMessage({ message }: { message: string }) {
          // Floated or pushed, the opener is the same line; `close` leaves either way.
          if (!page.opener) return;
          page.opener.send({ message, timestamp: Date.now() });
          await page.close();
        },
        // `surface` is absent unless this page was opened as one.
        hideSelf() {
          return page.surface?.hide();
        },
        closeSelf() {
          return page.surface?.close();
        },
      },
    };
  },
});
