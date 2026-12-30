import { createRequire } from 'node:module';
import { fileURLToPath, pathToFileURL } from 'node:url';

const require = createRequire(new URL('../lxapp/package.json', import.meta.url));
const { render } = await import(pathToFileURL(require.resolve('@lingxia/view/testing')));
const { createLxMock, mount, setLx } = await import(pathToFileURL(require.resolve('@lingxia/logic/testing')));

// Import after installing lx so module-scope stores see the same services as
// actions. Each test file runs in its own Node process.
export async function renderPage(t, name, services, params) {
  const lx = createLxMock(services);
  setLx(lx);
  t.after(() => setLx(undefined));
  const entry = new URL('../lxapp/pages/' + name + '/index.ts', import.meta.url);
  const { default: definition } = await import(entry);
  const page = await mount(definition, { lx, params });
  t.after(() => page.unmount());
  const screen = await render(fileURLToPath(entry) + 'x', { data: page.data, actions: page.actions });
  async function sync() {
    await screen.settle();
    screen.rerender({ data: page.data });
  }
  return { page, screen, sync };
}
