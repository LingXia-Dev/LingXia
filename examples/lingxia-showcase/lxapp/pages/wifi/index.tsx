import { errorText, t, useAction, useLocal } from '@lingxia/view';
import '../../theme/index.css';
import { Button } from '@liulidesign/core/Button';
import { EmptyState } from '@liulidesign/core/EmptyState';
import { Icon } from '@liulidesign/core/Icon';
import { MetadataList } from '@liulidesign/core/MetadataList';
import { Section } from '@liulidesign/core/Section';
import { TextInput } from '@liulidesign/core/TextInput';
import type { View } from './$types';
import type { PageConfig } from '@lingxia/logic';

export const config = { orientation: 'landscape' } satisfies PageConfig;

type Wifi = { ssid?: string; bssid?: string; secure?: boolean; signalStrength?: number; frequency?: number; connected?: boolean; state?: string };
type WifiEvent = Wifi & { id: string; time: string };
const shown = (value: unknown) => (value === undefined || value === null || value === '' ? '--' : String(value));
const percent = (value?: number) => (typeof value === 'number' ? `${value}%` : '--');

export function render({ data, actions }: View) {
  const ssid = useLocal('');
  const password = useLocal('');
  const scan = useAction(actions.getWifiList);
  const current = useAction(actions.getConnectedWifi);
  const connect = useAction(actions.connectWifi);
  const calls = { scan, current, connect };
  const failed = { scan: t('wifi.scanFailed'), current: t('wifi.readFailed'), connect: t('wifi.connectFailed') };
  // The status line reports the call made last, so an older failure does not outlive a later success.
  const last = useLocal<keyof typeof calls | null>(null);
  const error = last.value && calls[last.value].error;
  const status = scan.pending ? t('wifi.state.scanning')
    : error ? errorText(error, failed[last.value!])
      : data.status === 'found' ? t('wifi.state.found', { count: data.wifiList?.length ?? 0 })
        : data.status === 'connected' ? t('wifi.connected') : t(`wifi.state.${data.status}`);
  const listening = !!data.wifiListenerEnabled;
  const networks = (data.wifiList ?? []) as Wifi[];
  const connected = data.connectedWifi as Wifi | null;
  const events = (data.wifiConnectedEvents ?? []) as WifiEvent[];
  return (
    <page title={t('title.wifi')} className="bg-canvas text-text">
      <scroll data-testid="page-scroll" className="grow basis-0">
        <view className="w-full max-w-3xl self-center px-4 pt-5 pb-10 gap-4">
          {last.value !== null && (
            <text data-testid="wifi-status" className="text-xs text-muted">
              {status}
            </text>
          )}
          <Section
            title={t('wifi.connectedWifi')}
            description={t('wifi.getCurrentWifiConnection')}
            action={
              <Button variant="primary" size="sm" data-testid="wifi-current" onClick={() => { last.set('current'); current.run(); }} label={t('wifi.getInfo')} />
            }
          >
            {!!connected && (
              <MetadataList label={t('wifi.connectedWifi')} data-testid="wifi-connected" items={[
                { id: 'SSID', label: "SSID", value: shown(connected.ssid) },
                { id: 'BSSID', label: "BSSID", value: shown(connected.bssid) },
                { id: 'secure', label: t('wifi.secure'), value: shown(connected.secure ? 'Yes' : 'No') },
                { id: 'signal', label: t('wifi.signal'), value: percent(connected.signalStrength) },
                { id: 'frequency', label: t('wifi.frequency'), value: shown(connected.frequency === undefined ? undefined : `${connected.frequency} MHz`) },
              ]} />
            )}
          </Section>
          <Section
            title={t('wifi.wifiConnectedEvents')}
            description={t('wifi.listenToWifiConnection')}
            action={
              <view className="flex-row gap-2">
                <Button variant="primary" size="sm" data-testid="wifi-listener-on" isDisabled={listening} clickAction={actions.onWifiConnected} label={t('wifi.on')} />
                <Button size="sm" data-testid="wifi-listener-off" isDisabled={!listening} clickAction={actions.offWifiConnected} label={t('wifi.off')} />
              </view>
            }
          >
            <view className="flex-row items-center justify-between">
              <text data-testid="wifi-listener-status" className="text-xs text-muted">{`Listening: ${listening ? 'On' : 'Off'}`}</text>
              {events.length > 0 && (
                <Button variant="ghost" size="sm" data-testid="wifi-clear-events" clickAction={actions.clearWifiConnectedEvents} label={t('wifi.clear')} />
              )}
            </view>
            {!events.length ? (
              <text data-testid="wifi-events" className="text-sm text-muted">
                {t('wifi.noEventsYet')}
              </text>
            ) : (
              <view data-testid="wifi-events" className="gap-2">
                {events.map(event => (
                  <view key={event.id} className="p-3 gap-1 rounded-lg border border-line">
                    <view className="flex-row justify-between">
                      <text className="text-xs text-muted">{event.time}</text>
                      <text className="text-xs text-muted">{percent(event.signalStrength)}</text>
                    </view>
                    <text className="text-sm font-semibold">{event.ssid || '--'}</text>
                    <text className="text-[11px] text-muted">
                      {t('wifi.eventState', { state: event.state ?? (event.connected === undefined ? '--' : event.connected ? t('wifi.connected') : t('wifi.disconnected')) })}
                    </text>
                    <text className="text-[11px] text-muted">{`Secure: ${event.secure === undefined ? '--' : event.secure ? 'Yes' : 'No'}`}</text>
                  </view>
                ))}
              </view>
            )}
          </Section>
          <Section
            title={t('wifi.scanWifiNetworks')}
            description={t('wifi.getListOfAvailable')}
            action={
              <Button variant="primary" size="sm" data-testid="wifi-scan" isDisabled={scan.pending} onClick={() => { last.set('scan'); scan.run(); }} label={scan.pending ? t('wifi.scanning') : t('wifi.scan')} />
            }
          >
            {data.wifiList !== null && (
              <text data-testid="wifi-scan-count" className="text-sm font-semibold">{t('wifi.availableNetworks', { count: networks.length })}</text>
            )}
            {data.wifiList !== null && !networks.length && <EmptyState size="sm" media={<Icon name="wifi" />} title={t('wifi.noNetworksFound')} />}
            <scroll className="max-h-96 gap-2">
              {networks.map((wifi, index) => (
                <button
                  key={wifi.bssid || `${wifi.ssid}-${index}`}
                  data-testid={`wifi-network-${index}`}
                  onClick={() => ssid.set(wifi.ssid || '')}
                  className="p-3 rounded-lg border border-line bg-surface text-text text-left active:bg-surface-sunken"
                >
                  <view className="gap-1">
                    <view className="flex-row items-center justify-between gap-2">
                      <text className="grow basis-0 min-w-0 text-sm font-semibold">{wifi.ssid || t('wifi.hiddenNetwork')}</text>
                      <text className="px-2 py-1 rounded-full bg-accent-soft text-xs text-accent">{percent(wifi.signalStrength)}</text>
                    </view>
                    {!!wifi.bssid && <text className="text-xs text-muted">{`BSSID: ${wifi.bssid}`}</text>}
                    <text className="text-xs text-muted">{wifi.secure ? t('wifi.securitySecured') : t('wifi.securityOpen')}</text>
                  </view>
                </button>
              ))}
            </scroll>
          </Section>
          <Section
            title={t('wifi.connectToWifi')}
            description={networks.length ? t('wifi.connectPick') : t('wifi.connectManual')}
          >
            <TextInput data-testid="wifi-ssid" label={t('wifi.ssid')} bind={ssid} placeholder={networks.length ? t('wifi.ssidPlaceholder') : t('wifi.ssid')} />
            <TextInput data-testid="wifi-password" label={t('wifi.password')} bind={password} type="password" placeholder={t('wifi.passwordOptional')} />
            <Button variant="primary"
              data-testid="wifi-connect"
              isDisabled={!ssid.value.trim() || connect.pending}
              onClick={() => {
                last.set('connect');
                connect.run({ ssid: ssid.value.trim(), password: password.value || undefined });
              }}
              label={t('wifi.connect')}
            />
          </Section>
        </view>
      </scroll>
    </page>
  );
}
