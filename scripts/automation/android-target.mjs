import { execFileSync } from 'node:child_process';
import { pathToFileURL } from 'node:url';

// Reject known emulators. A property check cannot authenticate hardware.
export function androidTarget(serial, get = key => execFileSync('adb', ['-s', serial, 'shell', 'getprop', key], { encoding: 'utf8' }).trim()) {
  const model = get('ro.product.model');
  if (!model || /^emulator-/.test(serial) || /emulator|sdk_gphone/i.test(model)
      || ['ro.kernel.qemu', 'ro.boot.qemu'].some(key => get(key) === '1')) {
    throw new Error('Expected an Android phone with a model and no emulator indicators');
  }
  return { model, emulatorCheck: 'passed' };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  console.log(JSON.stringify(androidTarget(process.argv[2])));
}
