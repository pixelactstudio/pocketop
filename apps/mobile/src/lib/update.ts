// Which version is the newest, when to ask for it, and what to say about an update.
import type { Updating } from '../../modules/pocketop-phone/index.ts';

export const RELEASES = 'https://github.com/pixelactstudio/pocketop/releases';

const DAY = 24 * 3_600_000;
const HOUR = 3_600_000;

// Strict, because the version becomes a part of the address of the download.
const VERSION = /^(0|[1-9]\d{0,2})\.(0|[1-9]\d{0,2})\.(0|[1-9]\d{0,2})(?:-nightly\.(\d{8})(?:\.([1-9]\d{0,4}))?)?$/;

export const isVersion = (text: unknown): text is string => typeof text === 'string' && VERSION.test(text);

export const isNightly = (version: string): boolean => version.includes('-nightly.');

/** The release that has the files of a version. All nightly builds are in one. */
const tagOf = (version: string): string => (isNightly(version) ? 'nightly' : `v${version}`);

export const pageOf = (version: string): string => `${RELEASES}/tag/${tagOf(version)}`;

/** The address of the nightly release has no version, so one of its files says it. */
export const NIGHTLY_VERSION = `${RELEASES}/download/nightly/VERSION`;

/** Of that file. */
export function versionIn(text: string): string | null {
  const version = text.trim();
  return isVersion(version) && isNightly(version) ? version : null;
}

/** Of the address that `releases/latest` leads to. Null when it is no release. */
export function versionFrom(address: string): string | null {
  const start = `${RELEASES}/tag/v`;
  const version = address.startsWith(start) ? address.slice(start.length) : null;
  return isVersion(version) ? version : null;
}

/** A nightly comes before the release of the same number. False when one of them cannot be read. */
export function isNewer(found: string, than: string): boolean {
  const [a, b] = [VERSION.exec(found), VERSION.exec(than)];
  if (!a || !b) return false;
  for (let part = 1; part <= 5; part++) {
    // A release has no night, and the first nightly builds had no run number.
    const without = part === 5 ? 0 : Infinity;
    const [x, y] = [Number(a[part] ?? without), Number(b[part] ?? without)];
    if (x !== y) return x > y;
  }
  return false;
}

/** What to offer: a release only gets releases, and a nightly build only nightly builds. */
export const offered = (found: string | null, installed: string): string | null =>
  found && isNightly(found) === isNightly(installed) && isNewer(found, installed) ? found : null;

export type Update = {
  /** When to ask again. */
  next: number;
  /** The newest version, as far as it is known. */
  found: string | null;
  /** The version whose line on the first screen was closed. */
  dismissed: string | null;
  /** The version that the person knows is installed. Another one is there after an update. */
  installed: string | null;
  /** To update to, once Android lets this app install apps. */
  wanted: string | null;
};

export function checkUpdate(value: unknown): Update {
  const { next, found, dismissed, installed, wanted } = (typeof value === 'object' && value !== null ? value : {}) as Record<string, unknown>;
  return {
    next: typeof next === 'number' && Number.isFinite(next) ? next : 0,
    found: isVersion(found) ? found : null,
    dismissed: isVersion(dismissed) ? dismissed : null,
    installed: isVersion(installed) ? installed : null,
    wanted: isVersion(wanted) ? wanted : null,
  };
}

/** A time further away than a day is from before the clock of the phone was put back. */
export const isDue = ({ next }: Update, now: number): boolean => now >= next || next - now > DAY;

/**
 * Asks for the newest version and says what to keep. `ask` throws when there is no answer. Then what
 * was known stays.
 */
export async function lookUp(
  kept: Update,
  ask: () => Promise<string | null>,
  now: number,
): Promise<{ kept: Update; failed: boolean }> {
  try {
    const found = await ask();
    return { kept: { ...kept, next: now + DAY, found }, failed: false };
  } catch {
    return { kept: { ...kept, next: now + HOUR }, failed: true };
  }
}

/** A version of the app that did not keep `installed` has asked for the newest one at least. */
export const isUpdated = ({ installed, next }: Update, now: string): boolean =>
  installed === null ? next > 0 : installed !== now;

/** 0 to 100, or null when nobody knows. */
export const percentOf = ({ done, total }: Pick<Updating, 'done' | 'total'>): number | null =>
  total > 0 ? Math.min(100, Math.floor((done * 100) / total)) : null;

/**
 * What the first screen says about updates, or null for nothing. `newer` is what is offered. `closes`
 * is false while an update is under way.
 */
export function lineOf(
  updating: Updating,
  newer: string | null,
  kept: Update,
  installed: string,
): { text: string; closes: boolean; isUpdated: boolean } | null {
  const { step, version, problem } = updating;
  if (step !== 'idle') {
    const percent = percentOf(updating);
    const text = {
      downloading: `Downloading ${version}${percent === null ? '' : `, ${percent}%`}`,
      installing: `Preparing ${version}`,
      confirm: `Version ${version} is ready to install`,
    }[step];
    return { text, closes: false, isUpdated: false };
  }
  if (isUpdated(kept, installed)) return { text: `Updated to ${installed}`, closes: true, isUpdated: true };
  if (!newer || newer === kept.dismissed) return null;
  const ended = version === newer && problem;
  return {
    text: !ended
      ? `Version ${newer} is out`
      : problem === 'cancelled'
        ? `The update to ${newer} was cancelled`
        : `The update to ${newer} did not work`,
    closes: true,
    isUpdated: false,
  };
}

/** Why an update did not happen, as Kotlin names it. */
export type Problem = 'missing' | 'checksum' | 'space' | 'network' | 'cancelled' | 'stopped' | 'blocked' | 'signature' | 'failed';

export const PROBLEMS: Record<Problem, string> = {
  missing: 'This release has no app yet. Try again later.',
  checksum: 'The download is not the file of the release, so it was deleted. Try again.',
  space: 'There is not enough free space on this phone.',
  network: 'The download did not work. Check the network and try again.',
  cancelled: 'The update was cancelled. Nothing has changed.',
  stopped: 'The update was cut off, because the app was closed. Nothing has changed. Try again.',
  blocked: 'This phone, or a security app on it, blocked the update.',
  signature:
    'Android refused the update, because this app is signed with another key than the release. To change over, remove Pocketop, install the new file and pair your machines again.',
  failed: 'Android could not install the update.',
};
