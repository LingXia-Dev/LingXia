import { definePage, lx, type, type DeviceInfo, type DeviceOrientation, type NetworkInfo, type ScreenInfo } from '@lingxia/logic';

export default definePage({
  params: type<{ type?: string }>(),
  data: {
    currentType: 'device',
    deviceInfo: null as DeviceInfo | null,
    screenInfo: null as ScreenInfo | null,
    networkInfo: null as NetworkInfo | null,
    networkChange: null as NetworkInfo | null,
    networkListening: false,
    orientationLock: '',
    capabilities: [] as string[],
    shake: '',
    acceleration: '',
    rate: '',
  },
  setup(page) {
    // Each running listener ends when its controller aborts: a stop button, hiding, or unload.
    let network: AbortController | undefined;
    const stopNetwork = () => {
      network?.abort();
      network = undefined;
      page.set({ networkListening: false });
    };
    return {
      onLoad({ type }) {
        if (type === 'sensors') {
          const kinds = ['accelerometer', 'gyroscope', 'compass', 'motion', 'shake'] as const;
          page.set({ capabilities: kinds.filter(kind => lx.supports(`device.sensors.${kind}`)) });
          const shake = page.sensors.open('shake');
          shake.state.watch(state => page.set({ shake: state.error?.code ?? state.status }));
          let count = 0;
          shake.onSample(sample => page.set({ shake: `#${++count} · ${sample.peakAcceleration.toFixed(2)} m/s²` }));
        }
        page.set({ currentType: typeof type === 'string' && type ? type : 'device' });
      },
      onHide: stopNetwork,
      onUnload() { network?.abort(); },
      actions: {
        async readVectors() {
          const read = async (kind: 'accelerometer' | 'gyroscope') => {
            try {
              const v = await page.sensors.read(kind);
              return [v.x, v.y, v.z].map(x => x.toFixed(3)).join('  ');
            } catch (error) {
              return String((error as { code?: string }).code ?? error);
            }
          };
          const [acceleration, rate] = await Promise.all([read('accelerometer'), read('gyroscope')]);
          if (!page.signal.aborted && page.visible.get()) page.set({ acceleration, rate });
        },
        readDeviceInfo() {
          page.set({ deviceInfo: lx.device.info });
        },
        readScreen() {
          page.set({ screenInfo: lx.device.screen.get() });
        },
        vibrate(style: 'short' | 'long') {
          return lx.device.haptics(style);
        },
        dial(phoneNumber: string) {
          return lx.openExternal(`tel:${phoneNumber.replace(/^tel:/i, '').trim()}`);
        },
        readNetworkStatus() {
          page.set({ networkInfo: lx.network.status.get() });
        },
        watchNetworkStatus() {
          if (network) return;
          network = new AbortController();
          lx.network.status.watch(info => page.set({ networkChange: info }), { signal: network.signal });
          page.set({ networkListening: true });
        },
        unwatchNetworkStatus: stopNetwork,
        lockOrientation(value: DeviceOrientation) {
          page.orientation.lock(value);
          page.set({ orientationLock: value });
        },
      },
    };
  },
});
