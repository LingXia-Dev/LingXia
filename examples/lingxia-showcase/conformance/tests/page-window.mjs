// @ts-check
/**
 * Window shots have no page owner. Check the same live instance on both
 * sides of the capture, before its pixels count towards either appearance.
 * @param {import('@lingxia/test').Fixture} t
 * @param {{name: string, instanceId: string}} page
 * @param {'light' | 'dark'} look
 */
export async function pageWindow(t, page, look) {
  const check = async () => {
    const current = await t.app.nav.current();
    if (current.name !== page.name || current.instanceId !== page.instanceId) {
      throw new Error(`Window capture (${look}) expected ${page.name}#${page.instanceId}, found ${current.name}#${current.instanceId}`);
    }
  };
  await check();
  const shot = await t.automation.lxapps.screenshot();
  try {
    await check();
  } catch (error) {
    await t.attach(`displaced-${page.name}-${look}.png`, { mimeType: 'image/png', base64: shot.base64 });
    throw error;
  }
  return shot;
}
