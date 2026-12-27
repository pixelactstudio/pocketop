// Which version is the newest, when to ask for it, and what to say when an update does not work.

export const RELEASES = 'https://github.com/pixelactstudio/pocketop/releases';

const DAY = 24 * 3_600_000;
const HOUR = 3_600_000;

// Strict, because the version becomes a part of the address of the download.
const VERSION = /^(0|[1-9]\d{0,2})\.(0|[1-9]\d{0,2})\.(0|[1-9]\d{0,2})(?:-nightly\.(\d{8}))?$/;

export const isVersion = (text: unknown): text is string => typeof text === 'string' && VERSION.test(text);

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
  for (let part = 1; part <= 4; part++) {
    const [x, y] = [Number(a[part] ?? Infinity), Number(b[part] ?? Infinity)];
    if (x !== y) return x > y;
  }
  return false;
}

export type Update = {
  /** When to ask again. */
  next: number;
  /** The newest version, as far as it is known. */
  found: string | null;
  /** The version whose line on the first screen was closed. */
  dismissed: string | null;
};

export function checkUpdate(value: unknown): Update {
  const { next, found, dismissed } = (typeof value === 'object' && value !== null ? value : {}) as Record<string, unknown>;
  return {
    next: typeof next === 'number' && Number.isFinite(next) ? next : 0,
    found: isVersion(found) ? found : null,
    dismissed: isVersion(dismissed) ? dismissed : null,
  };
}

/** A time further away than a day is from before the clock of the phone was put back. */
export const isDue = ({ next }: Update, now: number): boolean => now >= next || next - now > DAY;

/**
 * Asks for the latest release and says what to keep. `ask` gives the address it was led to, and
 * throws when there is no answer. Then what was known stays.
 */
export async function lookUp(kept: Update, ask: () => Promise<string>, now: number): Promise<{ kept: Update; failed: boolean }> {
  try {
    const found = versionFrom(await ask());
    return { kept: { ...kept, next: now + DAY, found }, failed: false };
  } catch {
    return { kept: { ...kept, next: now + HOUR }, failed: true };
  }
}

/** Why an update did not happen, as Kotlin names it. */
export type Problem = 'missing' | 'checksum' | 'space' | 'network' | 'cancelled' | 'signature' | 'failed';

export const PROBLEMS: Record<Problem, string> = {
  missing: 'This release has no app yet. Try again later.',
  checksum: 'The download is not the file of the release, so it was deleted. Try again.',
  space: 'There is not enough free space on this phone.',
  network: 'The download did not work. Check the network and try again.',
  cancelled: 'The update was cancelled.',
  signature:
    'Android refused the update, because this app is signed with another key than the release. To change over, remove Pocketop, install the new file and pair your machines again.',
  failed: 'Android could not install the update.',
};
