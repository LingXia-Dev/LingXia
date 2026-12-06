import { t, type MessageKey } from '../../src/index.js';

declare global {
  interface LxAppMessages {
    'home.title': {};
    'cart.count': { count: number };
    'status.on': {};
    'status.off': {};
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
