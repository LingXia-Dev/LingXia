import { expect, type Fixture, type Locator } from '@lingxia/test';

let made = 0;

/** A Markdown file on the device, opened from the library and edited as a person does. */
export interface Editor {
  /** Waits until the file on the device says exactly this. */
  is(markdown: string): Promise<void>;
  text(): Promise<string>;
  /** Opens the file again from the library's recent files. */
  openAgain(): Promise<void>;
  /** Writes the file from outside, as another app would. */
  write(markdown: string): Promise<void>;
  remove(): Promise<void>;
  /** Puts the caret at the start or the end of the field being edited. */
  place(caret: 'start' | 'end'): Promise<void>;
  /** The field being edited. */
  readonly field: Locator;
  /** Opens the paragraph, heading or item that says `words`, with the caret at its start or end. */
  edit(words: string, caret?: 'start' | 'end'): Promise<void>;
  /** Opens the line after the last block. */
  writeOn(): Promise<void>;
  type(text: string): Promise<void>;
  /** A line-start rule such as `## `, whose last letter puts another field in the place of this one. */
  rule(text: string): Promise<void>;
  /** Picks the word in the middle of the first line, as a held finger or a double click does; says where it is. */
  pickWord(): Promise<[number, number]>;
  key(...keys: string[]): Promise<void>;
  press(name: string | RegExp): Promise<void>;
  /** An entry of the menu that is open. */
  item(name: string): Promise<void>;
  /** Entries of the open block's menu, one inside the other. */
  menu(...names: string[]): Promise<void>;
  done(): Promise<void>;
}

/** Whether the app has a phone's width, where the toolbar is at the foot. */
export const isPhone = async (t: Fixture) => (await t.app.view.viewport()).width < 600;

/** Whether a finger edits, at any width: nothing hovers, and there is no hardware keyboard. */
export const isTouch = (t: Fixture) => t.app.logic.eval(({ lx }) => !/mac|windows/i.test(String(lx.host.info.os)));

/** Presses a cell or the handle of a row or column. A finger opens the table before them, at any width; with a mouse they are at hand. */
export async function inTable(t: Fixture, name: RegExp) {
  const [found, closed] = [t.app.view.getByRole('button', { name }).first(), t.app.view.getByRole('button', { name: /^表格：/ }).first()];
  if (!(await found.count()) && (await closed.count())) await closed.click();
  // Pressed again it lets go: a row stays picked after what was done with it.
  if ((await found.getAttribute('aria-pressed')) !== 'true') await found.click();
}

const button = (t: Fixture, name: string | RegExp) => t.app.view.getByRole('button', { name }).first();
/** Words, a block's title, a cell or a header cell, code, and the Markdown of the whole document. */
const FIELD = ['编辑', '折叠块标题', '提示块标题', '第 ', '代码内容', 'Markdown 文本'].map(name => `textarea[aria-label^="${name}"]`).join(', ');

export async function openFile(t: Fixture, markdown: string): Promise<Editor> {
  const name = `e2e-${Date.now().toString(36)}-${made++}.md`;
  const path = `lx://userdata/${name}`;
  const write = (text: string) => t.app.logic.eval(({ lx }, at, body) => lx.fs.write(at as 'lx://userdata/a', body), path, text);
  const remove = () => t.app.logic.eval(async ({ lx }, at) => { if (await lx.fs.exists(at as 'lx://userdata/a')) await lx.fs.remove(at as 'lx://userdata/a'); }, path);
  await write(markdown);
  t.defer(async () => {
    await t.app.logic.eval(async ({ lx }, file) => { for (const handle of await lx.fs.handles()) if (handle.name === file) await handle.forget(); }, name);
    await remove();
  });
  await t.app.nav.reset({ page: 'home' });
  await t.app.system.answer('pick.file.readwrite', { files: [`${(await t.app.info()).dataDir.replace(/[\\/]+$/, '')}/${name}`] });
  await t.app.view.testId('open-local-file').click();
  await ready(t);
  const openAgain = async () => {
    await button(t, new RegExp(`^${name.replace('.md', '')}`)).click();
    await ready(t);
  };
  return { ...editorOf(t), write, remove, openAgain, ...fileAt(t, path) };
}

/** Opens one of the app's own documents in the editor. */
export async function openDoc(t: Fixture, doc: string): Promise<Omit<Editor, 'is' | 'text' | 'write' | 'remove' | 'openAgain'>> {
  await t.app.nav.reset({ page: 'doc', params: { doc, mode: 'edit' } });
  await ready(t);
  return editorOf(t);
}

// The end of a long document is not laid out yet.
const ready = (t: Fixture) => expect(button(t, /^(编辑.+|在末尾继续写)/)).toBeAttached({ timeout: 20_000 });

function fileAt(t: Fixture, path: string) {
  const text = () => t.app.logic.eval(({ lx }, at) => lx.fs.file(at as 'lx://userdata/a').text(), path);
  return { text, is: async (want: string) => { await expect.poll(text, { timeout: 12_000 }).toBe(want); } };
}

function editorOf(t: Fixture) {
  const field = t.app.view.css(FIELD);
  const opened = () => field.waitFor();
  // By a tap, as a finger or the mouse does it: on the first letter, or past the last.
  const place = async (caret: 'start' | 'end') => {
    const input = (await isTouch(t)) ? {} : { input: 'mouse' as const };
    let said = '';
    const goal = async () => (caret === 'start' ? 0 : (await field.inputValue()).length);
    // A tap that changes nothing cannot be waited for, and its caret can land behind the next key.
    const [now, wanted] = [await field.selection(), await goal()];
    if (now?.[0] === wanted && now[1] === wanted) return;
    for (let tries = 0; tries < 4; tries++) {
      const box = await field.boundingBox();
      const tapped = await t.app.view.tap(caret === 'start' ? [box.x + 1, box.y + 8] : [box.x + box.width - 3, box.y + box.height - 8], input);
      const at = await goal();
      // One tap at a time: two quick ones pick a word. It misses while a keyboard still coming up moves the text.
      const isThere = await t.waitFor(() => field.selection(), { timeout: 1200, until: now => now !== null && now[0] === at && now[1] === at }).then(() => true, () => false);
      if (isThere) return;
      said = JSON.stringify([await field.selection(), box, tapped]);
    }
    throw new Error(`The caret did not go to the ${caret} of the field: ${said}.`);
  };
  const item = (name: string) => t.app.view.css('[role^="menuitem"]').filter({ hasText: new RegExp(`^${name}`) }).first().click();
  return {
    field,
    place,
    async edit(words: string, caret?: 'start' | 'end') {
      await t.app.view.getByRole('button', { name: new RegExp(`^编辑.*[：:]${words}`) }).first().click();
      await opened();
      if (caret) await place(caret);
    },
    async writeOn() { await button(t, /^在末尾继续写/).click(); await opened(); },
    async type(text: string) {
      // The driver types into a field that lost the keys; a person cannot.
      await expect(field).toBeFocused();
      await field.type(text);
    },
    async rule(text: string) {
      for (const letter of text.slice(0, -1)) await field.type(letter);
      // The driver calls an edit refused when its field is gone after it.
      await field.type(text.slice(-1)).catch((error: Error) => { if (!/E_EDIT_/.test(error.message)) throw error; });
      await opened();
    },
    async pickWord(): Promise<[number, number]> {
      await place('end');
      const box = await field.boundingBox();
      if (await isTouch(t)) {
        // A finger set down in the same instant as the tap before it is not a long press yet.
        const from = Date.now();
        await t.waitFor(() => Date.now() - from, { until: ms => ms >= 500 });
        const finger = await t.app.view.touch([box.x + box.width / 2, box.y + 12]);
        await finger.hold(700);
        await finger.up();
      } else await field.dblclick();
      const range = await t.waitFor(() => field.selection(), { until: at => at !== null && at[0] !== at[1] });
      return [Math.min(...range!), Math.max(...range!)];
    },
    async key(...keys: string[]) { for (const key of keys) await field.press(key); },
    item,
    async press(name: string | RegExp) {
      // On a phone the toolbar's end is behind its arrow, some of it half hidden.
      const [end, target] = [button(t, '转到工具栏末尾'), button(t, name)];
      const placeOf = async (found: typeof end) => ((await found.count()) ? found.boundingBox().catch(() => null) : null);
      const [arrow, box] = [await placeOf(end), await placeOf(target)];
      // The arrow goes with the bar when a field closes.
      if (arrow && (!box || (Math.abs(box.y - arrow.y) < arrow.height && box.x + box.width > arrow.x))) await end.click({ timeout: 1500 }).catch(() => {});
      await target.click();
    },
    async menu(...names: string[]) {
      await button(t, /^块操作/).click();
      for (const name of names) await item(name);
    },
    async done() {
      const close = button(t, '完成');
      if (await close.count()) await close.click(); else await field.press('Escape');
      await expect(field).toHaveCount(0);
    },
  };
}
