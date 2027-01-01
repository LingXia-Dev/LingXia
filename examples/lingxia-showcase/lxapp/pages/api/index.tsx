import { errorText, t, useAction, useLocal, type Child, type LinkTarget, type MessageKey } from '@lingxia/view';
import { Banner } from '@liulidesign/core/Banner';
import { Card } from '@liulidesign/core/Card';
import { Icon, type IconName } from '@liulidesign/core/Icon';
import type { View } from './$types';

type Runs = { open(target: Parameters<View['actions']['openApp']>[0]): unknown; showcaseWeb(): unknown; website(): unknown; exit(): unknown };
// An entry either opens a page (`LinkTarget`) or runs an action that decides for itself.
type Go = LinkTarget | ((runs: Runs) => unknown);
type Entry = { id: string; label: MessageKey; go: Go; description?: MessageKey; desktopOnly?: boolean; webviewOnly?: boolean };
type Group = { id: keyof typeof groupIcons; label: MessageKey; entries: Entry[] };
const groupIcons = { bridge: 'transfer', navigation: 'route', interface: 'window', system: 'settings', device: 'devices', media: 'images', file: 'file' } satisfies Record<string, IconName>;
const entry = (id: string, label: MessageKey, go: Go, description?: MessageKey): Entry => ({ id, label, go, description });
const ui = (type: string, label: MessageKey) => entry(`api-ui-${type}`, label, { page: 'ui', params: { type } });
const device = (id: string, type: string, label: MessageKey) => entry(`api-device-${id}`, label, { page: 'device', params: { type } });
const media = (id: string, type: string, label: MessageKey) => entry(`api-media-${id}`, label, { page: 'media', params: { type } });

export const groups: Group[] = [
  {
    id: 'bridge',
    label: 'api.group.bridge',
    entries: [
      entry('api-stream', 'api.stream', { page: 'stream' }, 'api.streamDetail'),
      entry('api-channel', 'api.channel', { page: 'channel' }, 'api.channelDetail'),
      entry('api-native', 'api.native', { page: 'native' }, 'api.nativeDetail'),
    ],
  },
  {
    id: 'navigation',
    label: 'api.group.navigation',
    entries: [
      entry('api-deepseek', 'api.deepseek', r => r.website()),
      entry('api-liuli-gallery', 'api.liuliGallery', r => r.open({ app: 'liuli-gallery' })),
      entry('api-jinshu-showcase', 'api.jinshuShowcase', r => r.open({ app: 'jinshu-showcase' })),
      entry('api-huaping-showcase', 'api.huapingShowcase', r => r.open({ app: 'huaping-showcase' })),
      entry('api-lingxia-game', 'api.lingxiaGame', r => r.open({ app: 'lingxia-game' })),
      { ...entry('api-showcase-web', 'api.showcaseWeb', r => r.showcaseWeb()), webviewOnly: true },
    ],
  },
  {
    id: 'interface',
    label: 'api.group.interface',
    entries: [
      ui('navigation', 'api.uiNavigation'),
      ui('toast', 'api.uiToast'),
      ui('modal', 'api.uiModal'),
      ui('navbar', 'api.uiNavbar'),
      ui('tabbar', 'api.uiTabbar'),
      ui('appearance', 'api.uiAppearance'),
      ui('actionsheet', 'api.uiActionsheet'),
      entry('api-refresh', 'api.refresh', { page: 'pull-to-refresh' }),
    ],
  },
  {
    id: 'system',
    label: 'api.group.system',
    entries: [
      entry('api-system-appBaseInfo', 'api.systemAppBaseInfo', { page: 'system', params: { type: 'appBaseInfo' } }),
      entry('api-system-systemSetting', 'api.systemSystemSetting', { page: 'system', params: { type: 'systemSetting' } }),
      entry('api-system-autostart', 'api.systemAutostart', { page: 'system', params: { type: 'autostart' } }, 'api.systemAutostartDetail'),
      entry(
        'api-system-notification',
        'api.systemNotification',
        { page: 'system', params: { type: 'notification' } },
        'api.systemNotificationDetail',
      ),
      entry('api-system-cache', 'api.systemCache', { page: 'system', params: { type: 'cache' } }, 'api.systemCacheDetail'),
      {
        ...entry('api-system-banner', 'api.systemBanner', { page: 'system', params: { type: 'banner' } }, 'api.systemBannerDetail'),
        desktopOnly: true,
      },
      entry('api-exit', 'api.exit', r => r.exit(), 'api.exitDetail'),
    ],
  },
  {
    id: 'device',
    label: 'api.group.device',
    entries: [
      device('device', 'device', 'api.deviceDevice'),
      device('screen', 'screen', 'api.deviceScreen'),
      device('vibrate', 'vibrate', 'api.deviceVibrate'),
      device('phone', 'dial', 'api.devicePhone'),
      device('sensors', 'sensors', 'device.title.sensors'),
      device('orientation', 'orientation', 'api.deviceOrientation'),
      device('network', 'networkType', 'api.deviceNetwork'),
      device('localIP', 'localIP', 'api.deviceLocalIP'),
      device('networkStatus', 'networkStatus', 'api.deviceNetworkStatus'),
      entry('api-wifi', 'api.wifi', { page: 'wifi' }),
      entry('api-share', 'api.share', { page: 'share' }, 'api.shareDetail'),
      entry('api-clipboard', 'api.clipboard', { page: 'clipboard' }, 'api.clipboardDetail'),
      entry('api-leaveguard', 'api.leaveguard', { page: 'leave-guard' }, 'api.leaveguardDetail'),
    ],
  },
  {
    id: 'media',
    label: 'api.group.media',
    entries: [
      media('Pictures', 'Pictures', 'api.mediaPictures'),
      media('Videos', 'Videos', 'api.mediaVideos'),
      entry('api-audio', 'api.mediaAudio', { page: 'audio' }, 'api.mediaAudioDetail'),
      entry('api-record', 'record.title', { page: 'record' }, 'record.detail'),
      media('ScanCode', 'ScanCode', 'api.mediaScanCode'),
      media('ImageInfo', 'ImageInfo', 'api.mediaImageInfo'),
      media('VideoTools', 'VideoTools', 'api.mediaVideoTools'),
      media('SaveToAlbum', 'SaveToAlbum', 'api.mediaSaveToAlbum'),
    ],
  },
  {
    id: 'file',
    label: 'api.group.file',
    entries: [
      entry('api-file', 'api.file', { page: 'file', params: { section: 'openFile' } }),
      entry('api-choose-file', 'api.chooseFile', { page: 'file', params: { section: 'pickFile' } }),
    ],
  },
];

const rowClass = 'px-4 py-3 min-h-11 rounded-none bg-transparent text-text text-left active:bg-surface-sunken';

function EntryRow({ item, runs, children }: { item: Entry; runs: Runs; children: Child }) {
  const go = item.go;
  return typeof go === 'function' ? (
    <button data-testid={item.id} onClick={() => go(runs)} className={rowClass}>{children}</button>
  ) : (
    <button data-testid={item.id} to={go} className={rowClass}>{children}</button>
  );
}

export function render({ data, actions }: View) {
  const expanded = useLocal<Record<string, boolean>>({});
  const toggle = (id: string) => expanded.set({ ...expanded.value, [id]: !expanded.value[id] });
  const open = useAction(actions.openApp);
  const showcaseWeb = useAction(actions.openShowcaseWeb);
  const website = useAction(actions.openWebsite);
  const exit = useAction(actions.exitApp);
  const runs: Runs = { open: open.run, showcaseWeb: showcaseWeb.run, website: website.run, exit: exit.run };
  const openError = open.error ?? showcaseWeb.error;
  const failure = openError ? errorText(openError, t('api.openAppFailed'))
    : website.error ? errorText(website.error, t('api.openPageFailed'))
      : errorText(exit.error);
  return (
    <page title={t('title.api')} data-testid="api-page" className="bg-canvas text-text">
      <scroll data-testid="page-scroll" className="grow basis-0">
        <view className="w-full max-w-3xl self-center px-4 pt-5 pb-10 gap-4">
          <Card padding="lg" className="items-center">
            <Icon name="bolt" className="w-12 h-12 text-accent" />
            <text className="text-center text-base font-medium line-clamp-3">{t('api.intro')}</text>
          </Card>
          {failure ? <Banner tone="danger" data-testid="api-error" title={failure} /> : null}
          {groups
            .map(group => (
              <Card key={group.id} padding="none">
                <button
                  data-testid={`api-${group.id}-section`}
                  aria-expanded={Boolean(expanded.value[group.id])}
                  aria-label={t('api.sectionState', { name: t(group.label), state: expanded.value[group.id] ? 'expanded' : 'collapsed' })}
                  onClick={() => toggle(group.id)}
                  className="px-4 py-4 rounded-2xl bg-transparent text-text text-left active:bg-surface-sunken"
                >
                  <view className="flex-row items-center justify-between gap-3">
                    <text className="text-base">{t(group.label)}</text>
                    <Icon name={groupIcons[group.id]} />
                  </view>
                </button>
                {expanded.value[group.id] && (
                  <view className="divide-y divide-line border-t border-line">
                    {group.entries
                      .filter(item => (!item.desktopOnly || data.desktop) && (!item.webviewOnly || data.webview))
                      .map(item => (
                        <EntryRow key={item.id} item={item} runs={runs}>
                          <view className="flex-row items-center gap-3">
                            <view className="grow basis-0 min-w-0 gap-1">
                              <text className="text-sm">{t(item.label)}</text>
                              {item.description && <text className="text-xs text-muted line-clamp-3">{t(item.description)}</text>}
                            </view>
                            <Icon name={item.id === 'api-exit' ? 'sign-out' : 'chevron-end'} size="sm" className="text-muted" />
                          </view>
                        </EntryRow>
                      ))}
                  </view>
                )}
              </Card>
            ))}
          <Card padding="none">
            <button
              data-testid="api-location"
              to={{ page: 'location' }}
              className="px-4 py-4 rounded-2xl bg-transparent text-text text-left active:bg-surface-sunken"
            >
              <view className="flex-row items-center justify-between">
                <text className="text-base">{t('api.location')}</text>
                <Icon name="location" />
              </view>
            </button>
          </Card>
        </view>
      </scroll>
    </page>
  );
}
