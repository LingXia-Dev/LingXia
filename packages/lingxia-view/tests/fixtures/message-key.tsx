import { t, type BareMessageKey, type MessageArgs, type MessageKey, type RichMessageKey, type TagContents } from '../../src/index.js';

// As the build generates the registry: the import loads the package it augments.
import type {} from '@lingxia/logic';
declare module '@lingxia/logic' {
  interface LxAppMessages {
    'home.title': {};
    'cart.count': { count: number };
    'status.on': {};
    'status.off': {};
    /** Footer. `Read the <link>terms</link>, {name}.` */
    'terms.read': { name: string | number };
    'terms.only': Record<string, never>;
  }
  interface LxAppMessageTags {
    'terms.read': 'link' | 'b';
    'terms.only': 'link';
  }
}

export const plain: string = t('home.title');
export const counted: string = t('cart.count', { count: 3 });
// @ts-expect-error a key the catalogue lacks
export const unknown = t('home.titel');
// @ts-expect-error a message with arguments needs them
export const bare = t('cart.count');
// @ts-expect-error an argument of the wrong type
export const wrong = t('cart.count', { count: 'three' });
declare const state: 'on' | 'off';
// A key built from a union is checked as each key it can be.
export const built: string = t(`status.${state}`);
declare const other: 'on' | 'idle';
// @ts-expect-error `status.idle` is not in the catalogue
export const halfBuilt = t(`status.${other}`);
declare const raw: string;
// @ts-expect-error a plain string is not a key: name a key, or type the value as `MessageKey`
export const unchecked = t(raw);
const labels: Record<'on' | 'off', MessageKey> = { on: 'status.on', off: 'status.off' };
export const looked: string = t(labels[state]);
// @ts-expect-error a `MessageKey` holds only catalogue keys
export const badLabel: MessageKey = 'status.idle';
const WORDS = { on: 'status.on', off: 'status.off' } as const;
// A key a generic lookup picks is taken when no key it can be needs arguments.
export const picked = <S extends keyof typeof WORDS>(value: S): string => t(WORDS[value]);
const COUNTED = { cart: 'cart.count' } as const;
// @ts-expect-error a generic lookup that can pick a message with arguments needs them
export const pickedBare = <S extends keyof typeof COUNTED>(value: S) => t(COUNTED[value]);
// @ts-expect-error a message with tags reads through t.rich or t.plain
export const tagged = t('terms.only');
export const label: string = t.plain('terms.read', { name: 'Ann' });
export const bareLabel: string = t.plain('terms.only');
// @ts-expect-error t.plain still needs the message's arguments
export const labelBare = t.plain('terms.read');
const link = (c: TagContents) => <link onClick={() => {}}>{c}</link>;
export const runs = <text>Hi, {t.rich('terms.read', { name: 'Ann', link, b: c => <span>{c}</span> })}</text>;
export const spanned = <text><span>{t.rich('terms.only', { link })}</span></text>;
// @ts-expect-error each tag needs its function
export const missing = t.rich('terms.read', { name: 'Ann', link });
// @ts-expect-error a message without tags reads through t
export const untagged = t.rich('home.title', {});
// @ts-expect-error runs are no text for a prop
export const inProp = <view aria-label={t.rich('terms.only', { link })} />;
// @ts-expect-error runs sit in <text> or <span>, not a <view>
export const inView = <view>{t.rich('terms.only', { link })}</view>;
// @ts-expect-error a `MessageKey` names a message without tags
export const taggedKey: MessageKey = 'terms.read';
const richKey: RichMessageKey = 'terms.only';
export const richLabel: string = t.plain(richKey);

// Pure label tables accept only parameterless keys (`BareMessageKey`) and pass directly to `t`.
const pureLabels: Record<'on' | 'off', BareMessageKey> = { on: 'status.on', off: 'status.off' };
export const pureLooked: string = t(pureLabels[state]);
// @ts-expect-error a `BareMessageKey` rejects keys that require arguments
export const bareNeedsArgs: BareMessageKey = 'cart.count';

// Mixed tables pair each key with its checked `MessageArgs<K>` without casting `t`.
type MixedWord = BareMessageKey | { readonly speak: () => string };
const word = <K extends MessageKey>(key: K, ...args: MessageArgs<K>): MixedWord => ({ speak: () => t(key, ...args) });
const speakWord = (w: MixedWord): string => (typeof w === 'string' ? t(w) : w.speak());
export const mixedBare: string = speakWord('home.title');
export const mixedArgs: string = speakWord(word('cart.count', { count: 2 }));
// @ts-expect-error missing required argument for `cart.count`
export const mixedMissing = word('cart.count');
// @ts-expect-error wrong argument type for `cart.count`
export const mixedWrong = word('cart.count', { count: 'two' });
