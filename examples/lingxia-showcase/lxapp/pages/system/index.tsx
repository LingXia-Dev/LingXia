import { errorText, format, t, useAction, useLocal } from '@lingxia/view';
import '../../theme/index.css';
import { Banner } from '@liulidesign/core/Banner';
import { Button } from '@liulidesign/core/Button';
import { MetadataList } from '@liulidesign/core/MetadataList';
import { Section } from '@liulidesign/core/Section';
import { SegmentedControl } from '@liulidesign/core/SegmentedControl';
import type { View } from './$types';

const titles: Record<string, string> = {
  appBaseInfo: 'app.getBaseInfo',
  systemSetting: 'getSystemSetting',
  autostart: 'host.autostart',
  notification: 'host.notification',
  banner: 'host.banner',
  cache: 'app.cache',
};
const shown = (value: unknown) => (value === undefined || value === null || value === '' ? '--' : String(value));
const yesNo = (value: unknown) => (value == null ? '--' : value ? t('common.yes') : t('common.no'));
const bytes = (value: unknown) => (typeof value === 'number' ? format.bytes(value) : '--');
const targets = () => [
  { value: 'activate', label: 'activate' },
  { value: 'native', label: 'route → native' },
  { value: 'page', label: `page → ${t('system.thisPage')}` },
] as const;
const backgrounds = ['auto', 'light', 'dark', '#f4f5f7', '#1c1c1e'].map(value => ({ value, label: value }));

export function render({ data, actions }: View) {
  const type = data.currentType;
  const base = data.appBaseInfo;
  const setting = data.systemSetting;
  const target = useLocal<'activate' | 'native' | 'page'>('activate');
  const background = useLocal('auto');
  const autostartRead = useAction(actions.refreshAutostart);
  const autostartToggle = useAction(actions.toggleAutostart);
  const cacheRead = useAction(actions.refreshCacheSize);
  const cacheClear = useAction(actions.clearCache);
  const notificationRead = useAction(actions.refreshNotification);
  const notificationShow = useAction(actions.showNotification);
  const notificationCancel = useAction(actions.cancelNotification);
  const bannerShow = useAction(actions.showBanner);
  const bannerDismiss = useAction(actions.dismissBanner);
  const cleared = data.cacheCleared;
  const webview = cleared && {
    cleared: t('system.cacheWebviewCleared'),
    unsupported: t('system.cacheWebviewUnsupported'),
    failed: t('system.cacheWebviewFailed'),
  }[cleared.webview];
  const cacheResult = cleared ? (cleared.skippedActivePaths > 0 ? `${t('system.cacheRetained')} ${webview}` : webview ?? '') : '';
  const cacheFailure = data.cacheControlOnly ? t('system.cacheControlOnly')
    : cleared?.failures.length ? cleared.failures.join('\n')
      : errorText(cacheRead.error ?? cacheClear.error);
  const bannerFailure = data.bannerControlOnly ? t('system.bannerControlOnly') : errorText(bannerShow.error ?? bannerDismiss.error);
  return (
    <page title={t('title.system')} data-testid="system-page" data-mode={type} className="bg-canvas text-text">
      <scroll data-testid="page-scroll" className="grow basis-0">
        <view className="w-full max-w-3xl self-center px-4 pt-5 pb-10 gap-4">
          <text data-testid="system-mode-title" className="text-2xl font-light text-center">
            {titles[type]}
          </text>
          {type === 'appBaseInfo' && (
            <Section
              data-testid="system-base-result"
              title={t('system.fetchAppBaseInfo')}
              description={t('system.appIdentityOsProduct')}
              action={
                <Button variant="primary" data-testid="system-base-info" clickAction={actions.getBaseInfo} label={t('system.getInfo')} />
              }
            >
              {base && (
                <MetadataList label={t('system.fetchAppBaseInfo')} data-testid="system-base" items={[
                  { key: 'language', label: t('system.displayLanguage'), value: shown(data.displayLanguage) },
                  { key: 'os', label: "OS", value: shown(base.os) },
                  { key: 'productName', label: t('system.productName'), value: shown(base.productName) },
                  { key: 'version', label: t('system.productVersion'), value: shown(base.version) },
                  { key: 'sdkVersion', label: t('system.sdkVersion'), value: shown(base.sdkVersion) },
                ]} />
              )}
            </Section>
          )}
          {type === 'systemSetting' && (
            <Section
              data-testid="system-setting-result"
              title={t('system.fetchSystemSetting')}
              description={t('system.wifiLocationAndBluetooth')}
              action={
                <Button variant="primary" data-testid="system-setting-info" clickAction={actions.getSystemSetting} label={t('system.getInfo')} />
              }
            >
              {setting && (
                <MetadataList label={t('system.fetchSystemSetting')} data-testid="system-settings" items={[
                  { key: 'wifiEnabled', label: t('system.wifiEnabled'), value: yesNo((setting.wifiEnabled)) },
                  { key: 'locationEnabled', label: t('system.locationEnabled'), value: yesNo((setting.locationEnabled)) },
                ]} />
              )}
            </Section>
          )}
          {type === 'autostart' && (
            <Section
              title={t('system.launchAtStartup')}
              description={data.autostartSupported ? t('system.autostartDetail') : t('system.notOnPlatform')}
              action={
                data.autostartSupported ? (
                  <switch
                    data-testid="system-autostart-toggle"
                    aria-label={t('system.launchAtStartup2')}
                    value={!!data.autostartEnabled}
                    onChange={autostartToggle.run}
                  />
                ) : null
              }
            >
              <MetadataList label={t('system.launchAtStartup')} data-testid="system-autostart" items={[
                { key: 'status', label: t('system.supported'), value: yesNo((data.autostartSupported)) },
                { key: 'enabledOs', label: t('system.enabledOs'), value: yesNo((data.autostartEnabled)) },
              ]} />
              <Banner error={autostartRead.error ?? autostartToggle.error} />
              <Button size="sm" data-testid="system-autostart-refresh" onClick={autostartRead.run} label={t('system.reReadOsState')} />
            </Section>
          )}
          {type === 'cache' && (
            <Section
              data-testid="system-cache-panel"
              title={t('system.productCache')}
              description={t('system.reclaimableProductCacheHome')}
              action={
                <Button variant="primary" size="sm" data-testid="system-cache-clear" isDisabled={cacheClear.pending || data.cacheControlOnly} onClick={cacheClear.run} label={cacheClear.pending ? t('system.clearing') : t('system.clear')} />
              }
            >
              <MetadataList label={t('system.productCache')} data-testid="system-cache" items={[
                { key: 'size', label: t('system.reclaimableEstimate'), value: bytes(data.cacheBytes) },
                { key: 'freed', label: t('system.lastFreedEstimate'), value: bytes(cleared?.freedBytes) },
                ...(cleared ? [{ key: 'status', label: t('system.result'), value: cacheResult }] : []),
              ]} />
              {cacheFailure ? <Banner tone="danger" data-testid="system-cache-error" title={cacheFailure} /> : null}
              <text className="text-xs text-muted">{t('system.runningAppsKeepTheir')}</text>
              <Button size="sm" data-testid="system-cache-refresh" isDisabled={cacheClear.pending} onClick={cacheRead.run} label={t('system.reReadSize')} />
            </Section>
          )}
          {type === 'notification' && (
            <Section
              title={t('system.localNotifications')}
              description={data.notificationSupported ? t('system.notificationDetail') : t('system.notOnHost')}
              action={
                data.notificationSupported ? (
                  <Button variant="primary" size="sm" data-testid="system-notification-show" onClick={() => notificationShow.run(target.value)} label={t('system.show')} />
                ) : null
              }
            >
              <text className="text-xs text-muted">
                {t('system.pageIsNavigatetoRoute')}
              </text>
              <SegmentedControl
                data-testid="system-notification-target"
                label={t('system.pageIsNavigatetoRoute')}
                value={target.value}
                items={targets()}
                onChange={target.set}
              />
              <MetadataList label={t('system.localNotifications')} data-testid="system-notification" items={[
                { key: 'supported', label: t('system.supported'), value: yesNo((data.notificationSupported)) },
                { key: 'status', label: t('system.permission'), value: shown(data.notificationPermission) },
                { key: 'result', label: t('system.lastId'), value: shown(data.notificationLastId) },
              ]} />
              <Banner error={notificationRead.error ?? notificationShow.error ?? notificationCancel.error} />
              <view className="grid gap-2 grid-cols-2">
                <Button size="sm" data-testid="system-notification-refresh" onClick={notificationRead.run} label={t('system.reReadPermission')} />
                <Button size="sm" data-testid="system-notification-cancel" onClick={notificationCancel.run} label={t('system.cancel')} />
              </view>
            </Section>
          )}
          {type === 'banner' && data.desktop && (
            <Section
              data-testid="system-banner-panel"
              title={t('system.desktopBanner')}
              description={data.bannerSupported ? t('system.bannerDetail') : t('system.notOnHost')}
            >
              <MetadataList label={t('system.desktopBanner')} data-testid="system-banner" items={[
                { key: 'supported', label: t('system.supported'), value: yesNo((data.bannerSupported)) },
                { key: 'last', label: t('system.lastResult'), value: shown(data.bannerLast) },
              ]} />
              {bannerFailure ? <Banner tone="danger" title={bannerFailure} /> : null}
              <Button size="sm" data-testid="system-banner-reread" clickAction={actions.refreshBanner} label={t('system.reReadSupport')} />
              <text className="text-xs text-muted">{t('system.toastAutoDismissesPrompt')}</text>
              <SegmentedControl
                data-testid="system-banner-background"
                label={t('system.toastAutoDismissesPrompt')}
                bind={background}
                items={backgrounds}
              />
              {!!data.bannerSupported && (
                <view className="grid gap-2 grid-cols-3">
                  <Button variant="primary" size="sm" data-testid="system-banner-toast" isDisabled={data.bannerBusy} onClick={() => bannerShow.run({ kind: 'toast', background: background.value })} label={t('system.toast')} />
                  <Button variant="primary" size="sm" data-testid="system-banner-prompt" isDisabled={data.bannerBusy} onClick={() => bannerShow.run({ kind: 'prompt', background: background.value })} label={t('system.prompt')} />
                  <Button
                    size="sm"
                    data-testid="system-banner-dismiss"
                    isDisabled={!data.bannerBusy}
                    onClick={bannerDismiss.run}
                    label={t('system.dismiss')}
                  />
                </view>
              )}
            </Section>
          )}
        </view>
      </scroll>
    </page>
  );
}
