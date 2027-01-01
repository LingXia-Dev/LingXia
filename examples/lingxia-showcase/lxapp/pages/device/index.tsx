import { t, useAction, useEnv, useLocal, useMotion, useCompass, useRef, type MotionSample } from '@lingxia/view';
import { Banner } from '@liulidesign/core/Banner';
import { Button } from '@liulidesign/core/Button';
import { MetadataList } from '@liulidesign/core/MetadataList';
import { Section } from '@liulidesign/core/Section';
import { SegmentedControl } from '@liulidesign/core/SegmentedControl';
import { TextInput } from '@liulidesign/core/TextInput';
import { drawCompass, drawLevel, LightTrail, relativeTilt } from './instruments';
import type { View } from './$types';

const titles = ['device', 'screen', 'vibrate', 'dial', 'networkType', 'localIP', 'networkStatus', 'orientation', 'sensors'] as const;
type DeviceTitle = (typeof titles)[number];
const yesNo = (value: unknown) => (value === undefined ? '--' : value ? t('common.yes') : t('common.no'));
const shown = (value: unknown): string => {
  if (Array.isArray(value)) return value.length ? value.join(', ') : '--';
  return value === undefined || value === null || value === '' ? '--' : String(value);
};
const number = (value: unknown, suffix = '') =>
  typeof value === 'number' && Number.isFinite(value) ? `${Number.isInteger(value) ? value : value.toFixed(2)}${suffix}` : '--';

export function render({ data, actions }: View) {
  const phone = useLocal('');
  const vibrate = useAction(actions.vibrate);
  const call = useAction(actions.dial);
  const lock = useAction(actions.lockOrientation);
  const { width, height } = useEnv().viewport;
  const type: DeviceTitle = titles.find(title => title === data.currentType) ?? 'device';
  const info = data.deviceInfo;
  const screen = data.screenInfo;
  const network = data.networkInfo;
  const changed = data.networkChange;
  return (
    <page title={t('title.device')} data-testid="device-page" data-mode={type} className="bg-canvas text-text">
      <scroll data-testid="page-scroll" className="grow basis-0">
        <view className="w-full max-w-3xl self-center px-4 pt-5 pb-10 gap-4">
          <text data-testid="device-mode-title" className="text-2xl font-light text-center">
            {t(`device.title.${type}`)}
          </text>
          {type === 'sensors' && <Sensors data={data} actions={actions} />}
          {type === 'device' && (
            <Section
              title={t('device.getDeviceInformation')}
              description={t('device.brandModelAndOs')}
              action={
                <Button variant="primary" data-testid="device-get-info" clickAction={actions.readDeviceInfo} label={t('device.getInfo')} />
              }
            >
              {info && (
                <MetadataList label={t('device.getDeviceInformation')} data-testid="device-info" items={[
                  { id: 'brand', label: t('device.brand'), value: shown(info.brand) },
                  { id: 'marketName', label: t('device.marketName'), value: shown(info.marketName || info.model) },
                  { id: 'model', label: t('device.model'), value: shown(info.model) },
                  { id: 'osName', label: t('device.osName'), value: shown(info.os) },
                  { id: 'osVersion', label: t('device.osVersion'), value: shown(info.osVersion) },
                ]} />
              )}
            </Section>
          )}
          {type === 'screen' && (
            <Section
              title={t('device.getScreenInformation')}
              description={t('device.screenDimensionsAndScale')}
              action={
                <Button variant="primary" data-testid="device-screen-get-info" clickAction={actions.readScreen} label={t('device.getInfo')} />
              }
            >
              {screen && (
                <MetadataList label={t('device.getScreenInformation')} data-testid="device-screen" items={[
                  { id: 'width', label: t('device.width'), value: number(screen.width, 'px') },
                  { id: 'height', label: t('device.height'), value: number(screen.height, 'px') },
                  { id: 'scale', label: t('device.scale'), value: number(screen.scale) },
                ]} />
              )}
            </Section>
          )}
          {type === 'networkType' && (
            <Section
              title={t('device.getNetworkType')}
              description={t('device.wiFiMobileData')}
              action={
                <Button variant="primary" data-testid="device-network-get-info" clickAction={actions.readNetworkStatus} label={t('device.getInfo')} />
              }
            >
              <MetadataList label={t('device.getNetworkType')} data-testid="device-network" items={[
                { id: 'connected', label: t('device.connected'), value: yesNo(network?.connected) },
                { id: 'type', label: t('device.networkType'), value: shown(network?.networkType) },
              ]} />
            </Section>
          )}
          {type === 'localIP' && (
            <Section
              title={t('device.getLocalIpAddresses')}
              description={t('device.ipv4AndIpv6On')}
              action={
                <Button variant="primary" data-testid="device-network-get-info" clickAction={actions.readNetworkStatus} label={t('device.getIp')} />
              }
            >
              <MetadataList label={t('device.getLocalIpAddresses')} data-testid="device-network" items={[
                { id: 'ipv4', label: "IPv4", value: shown(network?.ipv4) },
                { id: 'ipv6', label: "IPv6", value: shown(network?.ipv6) },
              ]} />
            </Section>
          )}
          {type === 'networkStatus' && (
            <Section title={t('device.networkStatusListener')} description={t('device.reportConnectivityChangesAs')}>
              <view className="grid gap-3 grid-cols-2">
                <Button variant="primary" data-testid="device-network-listen-start" clickAction={actions.watchNetworkStatus} label={t('device.startListening')} />
                <Button data-testid="device-network-listen-stop" clickAction={actions.unwatchNetworkStatus} label={t('device.stopListening')} />
              </view>
              <MetadataList label={t('device.networkStatusListener')} data-testid="device-network" items={[
                { id: 'listening', label: t('device.listening'), value: yesNo(data.networkListening) },
                { id: 'connected', label: t('device.connected'), value: yesNo(changed?.connected) },
                { id: 'networkType', label: t('device.networkType'), value: shown(changed?.networkType) },
                { id: 'IPv4', label: "IPv4", value: shown(changed?.ipv4) },
                { id: 'IPv6', label: "IPv6", value: shown(changed?.ipv6) },
              ]} />
            </Section>
          )}
          {type === 'vibrate' && (
            <Section title={t('device.triggerVibration')} description={t('device.tryAShortOr')}>
              <view className="grid gap-3 grid-cols-2">
                <Button variant="primary" data-testid="device-vibrate-short" onClick={() => vibrate.run('short')} label={t('device.short')} />
                <Button data-testid="device-vibrate-long" onClick={() => vibrate.run('long')} label={t('device.long')} />
              </view>
              <Banner error={vibrate.error} fallback={t('common.requestFailed')} />
            </Section>
          )}
          {type === 'dial' && (
            <Section title={t('device.dialAPhoneNumber')} description={t('device.openTheNativePhone')}>
              <TextInput data-testid="device-phone-number" label={t('device.phoneNumber')} bind={phone} type="tel" placeholder={t('device.enterPhoneNumber')} />
              <Button variant="primary"
                data-testid="device-phone-call"
                disabled={!phone.value.trim()}
                onClick={() => call.run(phone.value.trim())}
                label={t('device.call')}
              />
              <Banner error={call.error} fallback={t('common.requestFailed')} />
            </Section>
          )}
          {type === 'orientation' && (
            <Section title={t('device.lockAndFollowOrientation')} description={t('device.chooseAnOrientationAnd')}>
              <view className="grid gap-3 grid-cols-2">
                <Button variant="primary" data-testid="device-orientation-portrait" onClick={() => lock.run('portrait')} label={t('device.lockPortrait')} />
                <Button variant="primary" data-testid="device-orientation-landscape" onClick={() => lock.run('landscape')} label={t('device.lockLandscape')} />
              </view>
              <Banner error={lock.error} fallback={t('common.requestFailed')} />
              <MetadataList label={t('device.lockAndFollowOrientation')} data-testid="device-orientation" items={[
                { id: 'lock', label: t('device.lockTarget'), value: shown(data.orientationLock) },
                { id: 'value', label: t('device.currentValue'), value: `${width} × ${height}` },
              ]} />
            </Section>
          )}
        </view>
      </scroll>
    </page>
  );
}

const instrumentStyle = 'w-full h-72 rounded-2xl bg-[#0b1929]';

function Level() {
  const motion = useMotion({ intervalMs: 50, smoothingMs: 70 });
  const { viewport } = useEnv();
  const isWide = viewport.width > viewport.height;
  // Tilt is measured from the screen as it stands: a turned screen needs a new zero.
  const zero = useLocal<{ tilt: MotionSample['tilt']; isWide: boolean } | null>(null);
  const m = motion.value;
  const tilt = m && relativeTilt(m.tilt, zero.value?.isWide === isWide ? zero.value.tilt : null);
  return (
    <>
      <canvas className={instrumentStyle} data-testid="sensor-level" aria-label={t('sensor.level')}
        paint={(ctx, size) => drawLevel(ctx, size, tilt)} />
      <text className="text-center text-sm text-muted">{t('sensor.hint')}</text>
      <Button data-testid="sensor-zero" disabled={!m} label={t('sensor.zero')} onClick={() => m && zero.set({ tilt: m.tilt, isWide })} />
      <MetadataList label={t('sensor.tilt')} data-testid="sensor-motion" items={[
        { id: 'pitch', label: t('sensor.pitch'), value: tilt ? number(tilt.pitchDeg, '°') : '--' },
        { id: 'roll', label: t('sensor.roll'), value: tilt ? number(tilt.rollDeg, '°') : '--' },
        { id: 'gravity', label: 'g · m/s²', value: m ? [m.gravity.x, m.gravity.y, m.gravity.z].map(v => number(v)).join('  ') : '--' },
        { id: 'motion', label: 'motion', value: motion.error?.code ?? (m ? (m.attitude ? `attitude · #${m.attitude.referenceId}` : 'tilt') : motion.status) },
      ]} />
    </>
  );
}

function Compass() {
  const compass = useCompass({ intervalMs: 80, smoothingMs: 100 });
  const c = compass.value;
  const unreliable = c?.accuracy === 'unreliable';
  return (
    <>
      <canvas className={instrumentStyle} data-testid="sensor-compass" aria-label={t('sensor.compass')}
        paint={(ctx, size) => drawCompass(ctx, size, unreliable ? undefined : c?.headingDeg)} />
      <text className={unreliable ? 'text-center text-sm text-danger' : 'text-center text-sm text-muted'}>
        {t(unreliable ? 'sensor.unreliable' : 'sensor.compassHint')}
      </text>
      <MetadataList label={t('sensor.compass')} data-testid="sensor-heading" items={[
        { id: 'magnetic', label: t('sensor.magnetic'), value: compass.error?.code ?? (c ? number(c.headingDeg, '°') : compass.status) },
        { id: 'quality', label: t('sensor.accuracy'), value: c?.accuracy ?? '--' },
      ]} />
    </>
  );
}

function Trail() {
  const { reducedMotion } = useEnv();
  const playing = useLocal(!reducedMotion);
  const motion = useMotion({ mode: 'frame', enabled: playing.value, smoothingMs: 45 });
  const trail = useRef<LightTrail | null>(null);
  const path = trail.current ??= new LightTrail();
  const active = motion.status === 'active';
  return (
    <>
      <canvas className={instrumentStyle} data-testid="sensor-trail" aria-label={t('sensor.trail')}
        frameRate={60}
        paint={active ? undefined : (ctx, size) => {
          if (playing.value) path.update(null);
          path.draw(ctx, size);
        }}
        paintFrame={active ? (ctx, frame) => {
          path.update(motion.current);
          path.draw(ctx, frame);
        } : undefined} />
      <text className="text-center text-sm text-muted">{motion.error?.code ?? t('sensor.trailHint')}</text>
      <view className="flex-row justify-center gap-3">
        <Button data-testid="sensor-play" label={t(playing.value ? 'sensor.pause' : 'sensor.start')}
          onClick={() => playing.set(!playing.value)} />
        <Button data-testid="sensor-center" disabled={!active} label={t('sensor.center')}
          onClick={() => path.update(null)} />
      </view>
    </>
  );
}

function Sensors({ data, actions }: Pick<View, 'data' | 'actions'>) {
  const mode = useLocal('level');
  return (
    <>
      <SegmentedControl data-testid="sensor-mode" label={t('device.title.sensors')} bind={mode} items={[
        { value: 'level', label: t('sensor.level') },
        { value: 'compass', label: t('sensor.compass') },
        { value: 'trail', label: t('sensor.trail') },
      ]} />
      {data.capabilities.length === 0 && <text className="text-center text-muted">{t('sensor.none')}</text>}
      {mode.value === 'level' && <Level />}
      {mode.value === 'compass' && <Compass />}
      {mode.value === 'trail' && <Trail />}
      <Section title={t('sensor.vectors')}>
        <MetadataList label={t('sensor.vectors')} data-testid="sensor-vectors" items={[
          { id: 'shake', label: 'shake', value: data.shake || '--' },
          { id: 'force', label: 'XYZ · m/s²', value: data.acceleration || '--' },
          { id: 'gyro', label: 'XYZ · rad/s', value: data.rate || '--' },
          { id: 'supported', label: t('sensor.supported'), value: data.capabilities.join(', ') || t('sensor.none') },
        ]} />
        <Button data-testid="sensor-read" clickAction={actions.readVectors} label={t('sensor.read')} />
      </Section>
    </>
  );
}
