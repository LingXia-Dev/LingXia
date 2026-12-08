import { definePage, lx, type, type DeviceInfo, type DeviceOrientation, type NetworkInfo, type ScreenInfo } from '@lingxia/logic';

const SECTION_ALIASES: Record<string, string> = { phone: 'dial', network: 'networkType' };

export default definePage({
  params: type<{ type?: string }>(),
  data: {
    currentType: 'device',
    deviceInfo: null as DeviceInfo | null,
    screenInfo: null as ScreenInfo | null,
    networkInfo: null as NetworkInfo | null,
    networkChange: null as NetworkInfo | null,
    networkListening: false,
    orientationListening: false,
    deviceOrientationValue: '',
    orientationEvents: [] as string[],
    orientationLock: '',
  },
  setup(page) {
    // Each running listener ends when its controller aborts: a stop button, hiding, or unload.
    let network: AbortController | undefined;
    let orientation: AbortController | undefined;
    const stopNetwork = () => {
      network?.abort();
      network = undefined;
      page.set({ networkListening: false });
    };
    const stopOrientation = () => {
      orientation?.abort();
      orientation = undefined;
      page.set({ orientationListening: false });
    };
    const stopAll = () => {
      stopNetwork();
      stopOrientation();
    };

    return {
      onLoad({ type }) {
        const requested = typeof type === 'string' && type ? type : 'device';
        page.set({ currentType: SECTION_ALIASES[requested] ?? requested });
      },
      onHide: stopAll,
      onUnload: stopAll,
      actions: {
        getDeviceInfo() {
          page.set({ deviceInfo: lx.device.info });
        },
        getScreenInfo() {
          page.set({ screenInfo: lx.device.screen() });
        },
        vibrate(style: 'short' | 'long') {
          return style === 'long' ? lx.device.haptics('long') : lx.device.haptics();
        },
        makePhoneCall(phoneNumber: string) {
          return lx.openExternal(`tel:${phoneNumber.replace(/^tel:/i, '').trim()}`);
        },
        getNetworkInfo() {
          page.set({ networkInfo: lx.network.status.get() });
        },
        startNetworkChangeListen() {
          if (network) return;
          network = new AbortController();
          lx.network.status.watch(info => page.set({ networkChange: info }), { signal: network.signal });
          page.set({ networkListening: true });
        },
        stopNetworkChangeListen: stopNetwork,
        lockOrientation(value: DeviceOrientation) {
          page.orientation.lock(value);
          page.set({ orientationLock: lx.device.orientation.get() });
        },
        startDeviceOrientationListen() {
          if (orientation) return;
          const controller = new AbortController();
          lx.device.orientation.watch(value => {
            page.update(d => {
              d.deviceOrientationValue = value;
              d.orientationEvents = [`${new Date().toISOString()}  ${value}`, ...d.orientationEvents].slice(0, 20);
            });
          }, { signal: controller.signal });
          orientation = controller;
          page.set({ orientationListening: true });
        },
        stopDeviceOrientationListen: stopOrientation,
        clearOrientationEvents() {
          page.set({ orientationEvents: [] });
        },
      },
    };
  },
});
