// What was set for this browser: the theme, the unit of temperatures and the price of electricity.
// It stays in the browser, and another tab of the page sees a change at once.
import { CURRENCIES, priceOf } from '@pocketop/client/energy.ts';
import { useSyncExternalStore } from 'react';

export type Theme = 'system' | 'dark' | 'light';
export type Scale = 'C' | 'F';
export type Price = { text: string; currency: string };

/** `public/theme.js` reads it too, before anything is drawn. */
const THEME = 'pocketop-theme';
const SCALE = 'pocketop-scale';
const PRICE = 'pocketop-price';

/** What the browser did not store, such as with storage that is not allowed. Holds until the page is left. */
const unsaved = new Map<string, string>();
const listeners = new Set<() => void>();

function read(key: string): string | null {
  try {
    return unsaved.get(key) ?? localStorage.getItem(key);
  } catch {
    return unsaved.get(key) ?? null;
  }
}

function write(key: string, value: string) {
  try {
    localStorage.setItem(key, value);
    unsaved.delete(key);
  } catch {
    unsaved.set(key, value);
  }
  for (const tell of listeners) tell();
}

function subscribe(tell: () => void) {
  listeners.add(tell);
  addEventListener('storage', tell);
  return () => {
    listeners.delete(tell);
    removeEventListener('storage', tell);
  };
}

const useStored = (key: string) => useSyncExternalStore(subscribe, () => read(key));

// Anything can stand in the storage.
export const themeOf = (text: string | null): Theme => (text === 'dark' || text === 'light' ? text : 'system');

export const scaleOf = (text: string | null): Scale => (text === 'F' ? 'F' : 'C');

export function priceFrom(text: string | null): Price {
  try {
    const { text: price, currency } = JSON.parse(text ?? '{}') as Partial<Price>;
    return {
      text: typeof price === 'string' ? price.slice(0, 12) : '',
      currency: CURRENCIES.find((one) => one === currency) ?? CURRENCIES[0]!,
    };
  } catch {
    return { text: '', currency: CURRENCIES[0]! };
  }
}

export const useTheme = (): Theme => themeOf(useStored(THEME));

export function setTheme(theme: Theme) {
  write(THEME, theme);
  document.documentElement.dataset.theme = theme;
}

/** The unit that temperatures are shown in. */
export const useScale = (): Scale => scaleOf(useStored(SCALE));

export const setScale = (scale: Scale) => write(SCALE, scale);

/** The price of electricity, and as a number with its currency where it is one. */
export function usePrice() {
  const price = priceFrom(useStored(PRICE));
  const value = priceOf(price.text);
  return {
    price,
    keep: (next: Price) => write(PRICE, JSON.stringify(next)),
    cost: value === null ? null : { price: value, currency: price.currency },
  };
}
