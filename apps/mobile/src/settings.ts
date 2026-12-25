// The settings of this app, for all machines.
import { checkSettings, type Settings } from './lib/settings.ts';
import { Kept } from './lib/storage.ts';
import { storage, useKept } from './storage.ts';

const settings = new Kept(storage, 'settings', checkSettings);

export const getSettings = settings.get;
export const subscribeToSettings = settings.subscribe;

export function useSettings(): Settings {
  return useKept(settings);
}

export function changeSettings(parts: Partial<Settings>): void {
  settings.set({ ...settings.get(), ...parts });
}
