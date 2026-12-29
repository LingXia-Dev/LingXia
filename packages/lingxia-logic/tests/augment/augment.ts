// Every extension point, augmented as a project does: `declare module '@lingxia/logic'` from a
// file that imports the package, checked through the types that read each one.
import type {} from '@lingxia/logic';
import {
  definePage,
  type ConfiguredPageName,
  type Lx,
  type LxAppMessageKey,
  type LxAppMessageTags,
  type LxResolvedScope,
  type NavResult,
  type PageParamsOf,
  type PlainMessageKey,
  type PluginAlias,
  type PluginLx,
  type ResolvedPlugin,
  type TabName,
} from '@lingxia/logic';
import { type } from '@lingxia/logic/page';

const order = definePage({ params: type<{ id: string }>(), result: type<{ paid: boolean }>() });

interface PayApi { charge(cents: number): Promise<string> }

declare module '@lingxia/logic' {
  interface Lx { readonly acme: { token(): Promise<string> } }
  interface LxAppMessages { 'cart.count': { count: number }; 'home.title': Record<string, never>; 'terms.read': Record<string, never> }
  interface LxAppMessageTags { 'terms.read': 'link' }
  interface LxAppPages { home: true; order: true }
  interface LxAppTabs { home: true }
  interface LxAppPageTypes { order: typeof order }
  interface LxAppPlugins { pay: PayApi }
  interface LxStorageSchema { lastTab: string }
  interface LxRuntimeScope { readonly plugin: true }
}

declare const lx: Lx;

export async function augmented(): Promise<void> {
  // Lx: an extension's member, also on a plugin's scoped `lx`.
  const token: string = await lx.acme.token();
  const scoped: PluginLx = null! as LxResolvedScope;
  const pluginToken: Promise<string> = scoped.acme.token();
  // @ts-expect-error a plugin's `lx` has no `nav`, only the plugin-scoped one
  scoped.nav.reset;
  // @ts-expect-error only a page that native code opened has it
  scoped.control.preferences;
  if (!scoped.control) return;
  const { language } = scoped.control.preferences;
  await language.set(language.get());
  language.watch(() => {})();
  // @ts-expect-error a plugin only gets the language preference
  scoped.control.preferences.appearance;
  // @ts-expect-error no other control members
  scoped.control.exit;

  // LxStorageSchema
  await lx.storage.set('lastTab', 'orders');
  // @ts-expect-error `lastTab` holds a string
  await lx.storage.set('lastTab', 1);

  // LxAppPages, LxAppTabs, LxAppPageTypes
  const page: ConfiguredPageName = 'order';
  // @ts-expect-error not a page of this lxapp
  const noPage: ConfiguredPageName = 'nope';
  const tab: TabName = 'home';
  // @ts-expect-error a page, not a tab
  const noTab: TabName = 'order';
  const params: PageParamsOf<'order'> = { id: '7' };
  const result: NavResult<'order'> = { paid: true };
  // @ts-expect-error `order` takes `id`
  const badParams: PageParamsOf<'order'> = { id: 7 };

  // LxAppMessages, LxAppMessageTags
  const key: LxAppMessageKey = 'cart.count';
  // @ts-expect-error not in the catalogue
  const noKey: LxAppMessageKey = 'cart.cuont';
  const plain: PlainMessageKey = 'home.title';
  // @ts-expect-error `cart.count` needs its arguments
  const notPlain: PlainMessageKey = 'cart.count';
  const tags: LxAppMessageTags['terms.read'] = 'link';

  // LxAppPlugins
  const alias: PluginAlias = 'pay';
  // @ts-expect-error not a declared plugin
  const noAlias: PluginAlias = 'shop';
  const pay: ResolvedPlugin<'pay'> = null! as PayApi;
  const receipt: Promise<string> = pay.charge(100);

  void [token, pluginToken, page, noPage, tab, noTab, params, result, badParams, key, noKey, plain, notPlain, tags, alias, noAlias, receipt];
}
