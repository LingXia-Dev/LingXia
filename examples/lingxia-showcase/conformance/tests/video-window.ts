import { expect, type Fixture } from '@lingxia/test';

/** The display decides whether to turn. The window supplies the shape to keep or restore. */
export async function videoWindow(t: Fixture) {
  const display = await t.app.logic.eval(({ lx }) => lx.device.screen.get());
  const phone = Math.min(display.width, display.height) < 600;
  const wide = async () => {
    const { width, height } = await t.app.view.viewport();
    return width > height;
  };
  const { width, height } = await t.app.view.viewport();
  if (phone) expect(height, 'the phone must start upright').toBeGreaterThan(width);
  const inline = width > height;
  const full = (pictureWide: boolean) => phone ? pictureWide : inline;
  const check = async (expected: boolean) => {
    await expect.poll(wide, { timeout: 20_000 }).toBe(expected);
  };
  return { phone, inline, full, check };
}
