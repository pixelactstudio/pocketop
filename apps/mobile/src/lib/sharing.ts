// Several machines at once: adding them from one link, which of them can be asked to let a device in,
// and what of a device can be removed from here.
import type { State } from '@pocketop/client/connection.ts';
import type { Everywhere } from '@pocketop/client/devices.ts';
import type { PairingLink } from '@pocketop/client/link.ts';
import { explain } from '@pocketop/client/reasons.ts';

/** What came of one machine. `again`: it was here already, and is paired anew. */
export type Added = 'added' | 'again' | { why: string };

/** The words for one machine name a command on it, which is not how a link for several is made. */
const USED_CODE = 'Its code was already used or is older than five minutes. Make a new link.';

/**
 * Adds the machines of a link one after the other, and says how far it is. Leaves out those that
 * worked before, whose codes are used up. Stops when `told` answers false. True when all are here.
 */
export async function addAll(
  links: readonly PairingLink[],
  before: ReadonlyMap<string, Added>,
  has: (link: PairingLink) => boolean,
  add: (link: PairingLink) => Promise<void>,
  told: (results: Map<string, Added>, adding: string | null) => boolean,
): Promise<boolean> {
  const results = new Map(before);
  for (const link of links) {
    const id = link.fingerprint;
    if (typeof results.get(id) === 'string') continue;
    results.delete(id);
    if (!told(new Map(results), id)) return false;
    const again = has(link);
    try {
      await add(link);
      results.set(id, again ? 'again' : 'added');
    } catch (error) {
      const why = error instanceof Error ? error.message : String(error);
      results.set(id, { why: why === explain('code') ? USED_CODE : why });
    }
  }
  told(new Map(results), null);
  return links.every(({ fingerprint }) => typeof results.get(fingerprint) === 'string');
}

/** The first level of an agent that lets a device do this. */
const INVITE_LEVEL = 9;

/** Why a machine cannot be asked to let a device in, or which devices there are. Null when it can. */
export function whyNot({ status, level, permissions }: Pick<State, 'status' | 'level' | 'permissions'>) {
  if (status === 'connecting') return 'connecting';
  if (status !== 'online') return 'off';
  if (level < INVITE_LEVEL) return 'old';
  return permissions.invite ? null : 'right';
}

export type WhyNot = NonNullable<ReturnType<typeof whyNot>>;

/**
 * The places where a device is not this phone, which are all that it may be removed from here: a
 * phone does not lock itself out. Another device with the same name is one entry with it.
 */
export const removable = ({ places }: Everywhere): Everywhere['places'] =>
  places.filter(({ place, device }) => device.id !== place.connection.state.device);
