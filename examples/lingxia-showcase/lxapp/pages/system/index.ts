import {
  definePage,
  type,
  lx,
  type CacheClearResult,
  type HostInfo,
  type HostTarget,
  type SystemSettingInfo,
} from '@lingxia/logic';

type Section = 'appBaseInfo' | 'systemSetting' | 'autostart' | 'notification' | 'banner' | 'cache';
type NotificationTarget = 'activate' | 'native' | 'page';
const SECTIONS: readonly string[] = ['appBaseInfo', 'systemSetting', 'autostart', 'notification', 'banner', 'cache'];
const BANNERS = ['showcase-banner-toast', 'showcase-banner-prompt'];

/** `route` is a host-registered native location, not a page. */
const TARGETS: Record<NotificationTarget, HostTarget> = {
  native: { route: 'showcase.native.note', params: { text: 'from a notification' } },
  page: { page: 'system', params: { type: 'notification' } },
  activate: { activate: true },
};

export default definePage({
  params: type<{ type?: string }>(),
  data: {
    currentType: 'appBaseInfo' as Section,
    desktop: lx.host.info.formFactor === 'desktop',
    appBaseInfo: null as HostInfo | null,
    displayLanguage: '',
    systemSetting: null as SystemSettingInfo | null,
    autostartSupported: false,
    autostartEnabled: null as boolean | null,
    // The product cache is the whole product's, so only the Control app reaches it.
    cacheControlOnly: lx.app.info.role !== 'control',
    cacheBytes: null as number | null,
    cacheCleared: null as Omit<CacheClearResult, 'failures'> & { failures: string[] } | null,
    notificationSupported: false,
    notificationPermission: '',
    notificationLastId: '',
    bannerSupported: false,
    bannerControlOnly: false,
    bannerLast: '',
    bannerBusy: false,
    bannerActiveId: '',
  },
  setup(page) {
    const actions = {
      getBaseInfo() {
        page.set({ appBaseInfo: lx.host.info, displayLanguage: lx.app.language.get() });
      },
      getSystemSetting() {
        page.set({ systemSetting: lx.device.systemSettings() });
      },
      // lx.control.autostart is always present; off macOS/Windows or without the capability its calls fail.
      async refreshAutostart() {
        const supported = lx.supports('control.autostart');
        // Drop the old value first: after a failed re-read, a toggle would invert against a stale state.
        page.set({ autostartSupported: supported, autostartEnabled: null });
        if (supported) page.set({ autostartEnabled: await lx.control.autostart.isEnabled() });
      },
      async toggleAutostart() {
        const next = !page.data.autostartEnabled;
        await (next ? lx.control.autostart.enable() : lx.control.autostart.disable());
        page.set({ autostartEnabled: await lx.control.autostart.isEnabled() });
      },
      async refreshCacheSize() {
        if (page.data.cacheControlOnly) return;
        page.set({ cacheBytes: await lx.control.cache.size() });
      },
      async clearCache() {
        const result = await lx.control.cache.clear();
        page.set({ cacheCleared: { ...result, failures: [...result.failures] }, cacheBytes: await lx.control.cache.size() });
      },
      // Reading must not prompt; `show` asks when it needs to.
      async refreshNotification() {
        const supported = lx.supports('host.notification');
        page.set({ notificationSupported: supported, notificationPermission: '' });
        if (supported) page.set({ notificationPermission: await lx.device.permission.get('notifications') });
      },
      async showNotification(target: NotificationTarget) {
        const message = target === 'native' ? 'system.notifyNative' : target === 'page' ? 'system.notifyPage' : 'system.notifyActivate';
        // Scheduled, so it reaches the OS even while this page is frontmost.
        const { id } = await lx.host.notification.show({
          id: 'showcase-local',
          title: lx.app.t('system.showcaseTitle'),
          message: lx.app.t(message),
          target: TARGETS[target],
          schedule: { delayMs: 5000 },
        });
        page.set({ notificationLastId: id });
      },
      async cancelNotification() {
        if (page.data.notificationLastId) await lx.host.notification.cancel(page.data.notificationLastId);
        else await lx.host.notification.cancelAll();
        page.set({ notificationLastId: '' });
      },
      refreshBanner() {
        page.set({ bannerSupported: lx.supports('host.banner'), bannerControlOnly: !lx.host.banner });
      },
      async showBanner({ kind, background }: { kind: 'toast' | 'prompt'; background: string }) {
        const id = kind === 'toast' ? BANNERS[0] : BANNERS[1];
        page.set({ bannerBusy: true, bannerLast: '', bannerActiveId: id });
        try {
          const result = await lx.host.banner.show(kind === 'toast'
            ? { id, title: lx.app.t('system.showcaseTitle'), message: lx.app.t('system.bannerToastBody'), durationMs: 5000, background }
            : {
                id,
                title: lx.app.t('system.bannerPromptTitle'),
                message: lx.app.t('system.bannerPromptBody'),
                actions: [{ id: 'deny', label: lx.app.t('system.deny') }, { id: 'allow', label: lx.app.t('system.allow'), tone: 'primary' }],
                durationMs: 60_000,
                background,
              });
          page.set({ bannerLast: result.status === 'canceled' ? result.reason : `action:${result.action}` });
        } finally {
          page.set({ bannerBusy: false });
        }
      },
      async dismissBanner() {
        for (const id of new Set([page.data.bannerActiveId, ...BANNERS].filter(Boolean))) await lx.host.banner.dismiss(id);
      },
    };
    // The person can change these OS states while the page is hidden: read them on every show.
    const refresh: Partial<Record<Section, () => unknown>> = {
      autostart: actions.refreshAutostart,
      cache: actions.refreshCacheSize,
      notification: actions.refreshNotification,
      banner: actions.refreshBanner,
    };
    return {
      onLoad({ type }) {
        if (typeof type === 'string' && SECTIONS.includes(type)) page.set({ currentType: type as Section });
      },
      async onShow() {
        await refresh[page.data.currentType]?.();
      },
      actions,
    };
  },
});
