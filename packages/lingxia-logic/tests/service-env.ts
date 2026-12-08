import type { HostEnv, ServiceEnvState } from '../src/index.js';

// What `import { lx } from '@lingxia/logic'` gives.
declare const lx: import('../src/index.js').Lx;

const state: ServiceEnvState = lx.control.serviceEnv.get();
const running: HostEnv = state.serviceEnv;
const next: HostEnv = state.nextLaunchEnv;
if (state.canSwitch) {
  const result = lx.control.serviceEnv.set(state.serviceEnv === 'prod' ? 'dev' : 'prod');
  const saved: HostEnv = result.state.nextLaunchEnv;
  const current: HostEnv = result.state.serviceEnv;
  const requested: boolean = result.exitRequested;
  const error: string | undefined = result.exitError;
  // @ts-expect-error the target is exposed through the returned state
  result.override;
  // @ts-expect-error a successful switch always takes effect on next launch
  result.takesEffect;
  // @ts-expect-error the target environment is named
  lx.control.serviceEnv.set();
  // @ts-expect-error only a host env is a target
  lx.control.serviceEnv.set('staging');
}
// @ts-expect-error persistence details are not part of the public state
state.override;
// @ts-expect-error service URLs are managed by the framework
state.lingxiaServer;
