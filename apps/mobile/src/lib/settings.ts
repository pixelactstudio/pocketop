import type { Scale } from './format.ts';

export type Settings = {
  theme: 'system' | 'light' | 'dark';
  scale: Scale;
  cost: {
    /** Without it, no money stands anywhere in the app. */
    on: boolean;
    /** For one kWh. Kept while the cost is off. */
    price: number | null;
    currency: string;
  };
  /** Ask for the fingerprint at the start. */
  lock: boolean;
  tell: Tell;
  /** The first pages were seen. */
  welcomed: boolean;
};

/** Which alerts this phone tells by itself. The others keep what was chosen while `on` is false. */
export type Tell = {
  on: boolean;
  critical: boolean;
  warnings: boolean;
  /** Only by the rule that comes with Pocketop. */
  services: boolean;
  ended: boolean;
};

export const CURRENCIES = ['€', '$', '£', 'CHF', 'kr'];

export const DEFAULTS: Settings = {
  theme: 'system',
  scale: 'C',
  cost: { on: false, price: null, currency: '€' },
  lock: false,
  tell: { on: true, critical: true, warnings: false, services: false, ended: false },
  welcomed: false,
};

/** Keeps every setting that has the expected form. */
export function checkSettings(value: unknown): Settings {
  const saved = fields(value);
  const [cost, tell] = [fields(saved.cost), fields(saved.tell)];
  const flag = (value: unknown, otherwise: boolean) => (typeof value === 'boolean' ? value : otherwise);
  const { price, currency } = cost;
  const isPrice = typeof price === 'number' && Number.isFinite(price) && price > 0;
  return {
    theme: saved.theme === 'light' || saved.theme === 'dark' ? saved.theme : DEFAULTS.theme,
    scale: saved.scale === 'F' ? 'F' : 'C',
    cost: {
      on: flag(cost.on, false) && isPrice,
      price: isPrice ? price : null,
      currency: typeof currency === 'string' && currency ? currency.slice(0, 8) : DEFAULTS.cost.currency,
    },
    lock: flag(saved.lock, DEFAULTS.lock),
    tell: {
      on: flag(tell.on, DEFAULTS.tell.on),
      critical: flag(tell.critical, DEFAULTS.tell.critical),
      warnings: flag(tell.warnings, DEFAULTS.tell.warnings),
      services: flag(tell.services, DEFAULTS.tell.services),
      ended: flag(tell.ended, DEFAULTS.tell.ended),
    },
    welcomed: flag(saved.welcomed, DEFAULTS.welcomed),
  };
}

function fields(value: unknown): Record<string, unknown> {
  return typeof value === 'object' && value !== null ? (value as Record<string, unknown>) : {};
}

/** A price as typed, also with a comma. Null when it is none. */
export function priceOf(text: string): number | null {
  const value = text.trim().replace(',', '.');
  return /^\d+(\.\d+)?$/.test(value) && Number(value) > 0 && Number(value) < 1e6 ? Number(value) : null;
}

/** What one kWh costs, or null while the cost is off. Then no money may be shown. */
export function costOf({ cost }: Settings): { price: number; currency: string } | null {
  return cost.on && cost.price !== null ? { price: cost.price, currency: cost.currency } : null;
}

/** The line below "Notifications" in the settings: `Of critical alerts`. */
export function tellsWhat({ on, critical, warnings, services }: Tell): string {
  const names = [critical && 'critical alerts', warnings && 'warnings', services && 'failed services'];
  const chosen = names.filter((name) => name !== false);
  if (!on || chosen.length === 0) return 'Off';
  return `Of ${chosen.length > 1 ? `${chosen.slice(0, -1).join(', ')} and ` : ''}${chosen.at(-1)}`;
}
