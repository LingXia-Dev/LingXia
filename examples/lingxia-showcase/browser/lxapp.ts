import { defineApp, lx } from '@lingxia/logic';

export default defineApp({
  // A reopen naming a page (the sidebar's Downloads, the host's Settings) lands on it;
  // an open instance is brought back rather than stacked again.
  onShow({ reason, page }) {
    if (reason !== 'switchBack' || !page) return;
    if (!lx.nav.isPage(page) || lx.nav.current.get()?.page === page) return;
    void lx.nav.go({ page }, { reuse: true })
      .catch((error) => console.warn(`reopen at ${page} failed`, error));
  },
});
