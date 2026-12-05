import { errorText, t, useAction, useLocal } from '@lingxia/view';
import '../../theme/index.css';
import { Banner } from '@liulidesign/core/Banner';
import { Button } from '@liulidesign/core/Button';
import { MetadataList } from '@liulidesign/core/MetadataList';
import { Section } from '@liulidesign/core/Section';
import { TextInput } from '@liulidesign/core/TextInput';
import type { View } from './$types';

const titles = ['device', 'screen', 'vibrate', 'dial', 'networkType', 'localIP', 'networkStatus', 'orientation'] as const;
type DeviceTitle = (typeof titles)[number];
const yesNo = (value: unknown) => (value === undefined ? '--' : value ? t('common.yes') : t('common.no'));
const shown = (value: unknown) => (value === undefined || value === null || value === '' ? '--' : String(value));
const number = (value: unknown, suffix = '') =>
  typeof value === 'number' && Number.isFinite(value) ? `${Number.isInteger(value) ? value : value.toFixed(2)}${suffix}` : '--';

export function render({ data, actions }: View) {
  const phone = useLocal('');
  const vibrate = useAction(actions.vibrate);
  const call = useAction(actions.makePhoneCall);
  const lock = useAction(actions.lockOrientation);
  const listenOrientation = useAction(actions.startDeviceOrientationListen);
  const requested = String(data.currentType ?? 'device');
  const type: DeviceTitle = (titles as readonly string[]).includes(requested) ? (requested as DeviceTitle) : 'device';
  const info = (data.deviceInfo ?? {}) as Record<string, unknown>;
  const screen = (data.screenInfo ?? {}) as Record<string, unknown>;
  const network = (data.networkInfo ?? {}) as Record<string, unknown>;
  const changed = (data.networkChange ?? {}) as Record<string, unknown>;
  const events = (data.orientationEvents ?? []) as string[];
  const failed = (error: { readonly code: string } | null) => error && errorText(error, t('common.requestFailed'));
  const vibrateFailure = failed(vibrate.error);
  const callFailure = failed(call.error);
  const orientationFailure = failed(lock.error ?? listenOrientation.error);
  return (
    <page title={t('title.device')} data-testid="device-page" data-mode={type} className="bg-canvas text-text">
      <scroll data-testid="page-scroll" className="grow basis-0">
        <view className="w-full max-w-3xl self-center px-4 pt-5 pb-10 gap-4">
          <text data-testid="device-mode-title" className="text-2xl font-light text-center">
            {t(`device.title.${type}`)}
          </text>
          {type === 'device' && (
            <Section
              title={t('device.getDeviceInformation')}
              description={t('device.brandModelAndOs')}
              action={
                <Button variant="primary" data-testid="device-get-info" clickAction={actions.getDeviceInfo} label={t('device.getInfo')} />
              }
            >
              {!!data.deviceInfo && (
                <MetadataList label={t('device.getDeviceInformation')} data-testid="device-info-result" items={[
                  { key: 'brand', label: t('device.brand'), value: shown(info.brand) },
                  { key: 'marketName', label: t('device.marketName'), value: shown(info.marketName || info.model) },
                  { key: 'model', label: t('device.model'), value: shown(info.model), content: <text data-testid="device-info-model" className="text-body text-text break-all">{shown(info.model)}</text> },
                  { key: 'osName', label: t('device.osName'), value: shown(info.osName), content: <text data-testid="device-info-osName" className="text-body text-text break-all">{shown(info.osName)}</text> },
                  { key: 'osVersion', label: t('device.osVersion'), value: shown(info.osVersion) },
                ]} />
              )}
            </Section>
          )}
          {type === 'screen' && (
            <Section
              title={t('device.getScreenInformation')}
              description={t('device.screenDimensionsAndScale')}
              action={
                <Button variant="primary" data-testid="device-screen-get-info" clickAction={actions.getScreenInfo} label={t('device.getInfo')} />
              }
            >
              {!!data.screenInfo && (
                <MetadataList label={t('device.getScreenInformation')} data-testid="device-screen-result" items={[
                  { key: 'width', label: t('device.width'), value: number(screen.width, 'px'), content: <text data-testid="device-screen-width" className="text-body text-text break-all">{number(screen.width, 'px')}</text> },
                  { key: 'height', label: t('device.height'), value: number(screen.height, 'px') },
                  { key: 'scale', label: t('device.scale'), value: number(screen.scale), content: <text data-testid="device-screen-scale" className="text-body text-text break-all">{number(screen.scale)}</text> },
                ]} />
              )}
            </Section>
          )}
          {type === 'networkType' && (
            <Section
              title={t('device.getNetworkType')}
              description={t('device.wiFiMobileData')}
              action={
                <Button variant="primary" data-testid="device-network-get-info" clickAction={actions.getNetworkInfo} label={t('device.getInfo')} />
              }
            >
              <MetadataList label={t('device.getNetworkType')} data-testid="device-network-result" items={[
                { key: 'connected', label: t('device.connected'), value: yesNo(network.isConnected) },
                { key: 'type', label: t('device.networkType'), value: shown(network.networkType), content: <text data-testid="device-network-type" className="text-body text-text break-all">{shown(network.networkType)}</text> },
              ]} />
            </Section>
          )}
          {type === 'localIP' && (
            <Section
              title={t('device.getLocalIpAddresses')}
              description={t('device.ipv4AndIpv6On')}
              action={
                <Button variant="primary" data-testid="device-network-get-info" clickAction={actions.getNetworkInfo} label={t('device.getIp')} />
              }
            >
              <MetadataList label={t('device.getLocalIpAddresses')} data-testid="device-network-result" items={[
                { key: 'ipv4', label: "IPv4", value: shown(network.ipv4), content: <text data-testid="device-ipv4" className="text-body text-text break-all">{shown(network.ipv4)}</text> },
                { key: 'ipv6', label: "IPv6", value: shown(network.ipv6), content: <text data-testid="device-ipv6" className="text-body text-text break-all">{shown(network.ipv6)}</text> },
              ]} />
            </Section>
          )}
          {type === 'networkStatus' && (
            <Section title={t('device.networkStatusListener')} description={t('device.reportConnectivityChangesAs')}>
              <view className="grid gap-3 grid-cols-2">
                <Button variant="primary" data-testid="device-network-listen-start" clickAction={actions.startNetworkChangeListen} label={t('device.startListening')} />
                <Button data-testid="device-network-listen-stop" clickAction={actions.stopNetworkChangeListen} label={t('device.stopListening')} />
              </view>
              <MetadataList label={t('device.networkStatusListener')} data-testid="device-network-status" items={[
                { key: 'listening', label: t('device.listening'), value: yesNo(Boolean(data.networkListening)), content: <text data-testid="device-network-listening" className="text-body text-text break-all">{yesNo(Boolean(data.networkListening))}</text> },
                { key: 'connected', label: t('device.connected'), value: yesNo(changed.isConnected) },
                { key: 'networkType', label: t('device.networkType'), value: shown(changed.networkType) },
                { key: 'IPv4', label: "IPv4", value: shown(changed.ipv4) },
                { key: 'IPv6', label: "IPv6", value: shown(changed.ipv6) },
              ]} />
            </Section>
          )}
          {type === 'vibrate' && (
            <Section title={t('device.triggerVibration')} description={t('device.tryAShortOr')}>
              <view className="grid gap-3 grid-cols-2">
                <Button variant="primary" data-testid="device-vibrate-short" onClick={() => vibrate.run('short')} label={t('device.short')} />
                <Button data-testid="device-vibrate-long" onClick={() => vibrate.run('long')} label={t('device.long')} />
              </view>
              {vibrateFailure ? <Banner tone="danger" title={vibrateFailure} /> : null}
            </Section>
          )}
          {type === 'dial' && (
            <Section title={t('device.dialAPhoneNumber')} description={t('device.openTheNativePhone')}>
              <TextInput data-testid="device-phone-number" label={t('device.phoneNumber')} bind={phone} type="tel" placeholder={t('device.enterPhoneNumber')} />
              <Button variant="primary"
                data-testid="device-phone-call"
                isDisabled={!phone.value.trim()}
                onClick={() => call.run(phone.value.trim())}
                label={t('device.call')}
              />
              {callFailure ? <Banner tone="danger" title={callFailure} /> : null}
            </Section>
          )}
          {type === 'orientation' && (
            <Section title={t('device.lockAndFollowOrientation')} description={t('device.chooseAnOrientationAnd')}>
              <view className="grid gap-3 grid-cols-2">
                <Button variant="primary" data-testid="device-orientation-portrait" onClick={() => lock.run('portrait')} label={t('device.lockPortrait')} />
                <Button variant="primary" data-testid="device-orientation-landscape" onClick={() => lock.run('landscape')} label={t('device.lockLandscape')} />
                <Button data-testid="device-orientation-listen-start" onClick={listenOrientation.run} label={t('device.startListening')} />
                <Button data-testid="device-orientation-listen-stop" clickAction={actions.stopDeviceOrientationListen} label={t('device.stopListening')} />
              </view>
              {orientationFailure ? <Banner tone="danger" title={orientationFailure} /> : null}
              <MetadataList label={t('device.lockAndFollowOrientation')} items={[
                { key: 'listening', label: t('device.listening'), value: yesNo(Boolean(data.orientationListening)) },
                { key: 'lock', label: t('device.lockTarget'), value: shown(data.orientationLock), content: <text data-testid="device-orientation-lock" className="text-body text-text break-all">{shown(data.orientationLock)}</text> },
                { key: 'value', label: t('device.currentValue'), value: shown(data.deviceOrientationValue), content: <text data-testid="device-orientation-value" className="text-body text-text break-all">{shown(data.deviceOrientationValue)}</text> },
              ]} />
              <view className="flex-row items-center justify-between gap-3">
                <text className="text-sm font-semibold">{t('device.orientationEvents')}</text>
                <Button variant="ghost" size="sm" data-testid="device-orientation-clear" clickAction={actions.clearOrientationEvents} label={t('device.clearLogs')} />
              </view>
              <scroll data-testid="device-orientation-event-scroll" className="max-h-56 p-3 rounded-lg border border-line bg-surface-sunken">
                <text data-testid="device-orientation-events" className="text-xs break-all whitespace-pre-line">
                  {events.join('\n') || '--'}
                </text>
              </scroll>
            </Section>
          )}
        </view>
      </scroll>
    </page>
  );
}
