import { definePage, lx, type ConnectWifiOptions, type WifiConnectedInfo, type WifiInfo } from '@lingxia/logic';

type WifiEvent = WifiConnectedInfo & { id: string; time: string };

export default definePage({
  data: {
    /** What the last successful call did, for the status line. */
    status: 'ready' as 'ready' | 'found' | 'connected' | 'requested',
    wifiList: null as readonly WifiInfo[] | null,
    connectedWifi: null as WifiInfo | null,
    wifiListenerEnabled: false,
    wifiConnectedEvents: [] as WifiEvent[],
  },
  setup(page) {
    let listener: AbortController | undefined;
    const stopListening = () => {
      listener?.abort();
      listener = undefined;
      page.set({ wifiListenerEnabled: false });
    };

    return {
      onHide: stopListening,
      onUnload: stopListening,
      actions: {
        // Wi-Fi starts on the first call.
        async getWifiList() {
          const wifiList = await lx.network.wifi.list();
          page.set({ wifiList, status: 'found' });
        },
        async getConnectedWifi() {
          const connectedWifi = await lx.network.wifi.current();
          page.set({ connectedWifi, status: 'connected' });
        },
        async connectWifi(options: ConnectWifiOptions) {
          const joined = await lx.network.wifi.connect({ ...options, signal: page.signal });
          if (joined.status === 'canceled') return;
          page.set({ status: 'requested' });
        },
        onWifiConnected() {
          if (listener) return;
          const controller = new AbortController();
          lx.network.wifi.onConnected(payload => {
            const event = { id: `${Date.now()}-${Math.random().toString(16).slice(2)}`, time: new Date().toLocaleTimeString(), ...payload };
            page.update(d => { d.wifiConnectedEvents = [event, ...d.wifiConnectedEvents].slice(0, 5); });
          }, { signal: controller.signal });
          listener = controller;
          page.set({ wifiListenerEnabled: true });
        },
        offWifiConnected: stopListening,
        clearWifiConnectedEvents() {
          page.set({ wifiConnectedEvents: [] });
        },
      },
    };
  },
});
