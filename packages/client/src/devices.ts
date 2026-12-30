// Which devices get into the machines: letting a new one into several at once, and taking one out of all.
import type { Device, Permissions } from '@pocketop/protocol';

import type { Connection } from './connection.ts';
import { type PairingLink, sharedLink } from './link.ts';

export const NO_RIGHTS: Permissions = {
  kill: false,
  services: false,
  alerts: false,
  logs: false,
  settings: false,
  invite: false,
};

/** What of `wanted` a device may pass on that has `own` rights. */
export function atMost(wanted: Permissions, own: Permissions): Permissions {
  const rights = { ...NO_RIGHTS };
  for (const right in rights) {
    const key = right as keyof Permissions;
    rights[key] = wanted[key] && own[key];
  }
  return rights;
}

/** One of the machines on this device. `onlyLook`: more cannot be given from here. */
export type Place = { id: string; name: string; connection: Pick<Connection, 'state' | 'invite' | 'devices' | 'act'>; onlyLook?: boolean };

/** `link` is null when no machine gave a code. `left` are those that did not, and why. */
export type Shared = { link: string | null; count: number; left: { name: string; why: string }[] };

/** Asks each machine for a code, and makes one link of them. It works for five minutes, once for each machine. */
export async function share(places: Place[], wanted: Permissions): Promise<Shared> {
  const left: Shared['left'] = [];
  const asked = await Promise.all(
    places.map(async ({ name, connection, onlyLook }): Promise<PairingLink | null> => {
      try {
        const link = await connection.invite(onlyLook ? NO_RIGHTS : atMost(wanted, connection.state.permissions));
        return { ...link, name };
      } catch (error) {
        left.push({ name, why: error instanceof Error ? error.message : String(error) });
        return null;
      }
    }),
  );
  const links = asked.filter((link) => link !== null);
  return { link: links.length > 0 ? sharedLink(links) : null, count: links.length, left };
}

/** A device, with every machine that knows it. */
export type Everywhere = {
  name: string;
  /** The person in the config file of a machine because of whom it gets in without pairing. */
  person: string | null;
  /** This device itself. */
  own: boolean;
  online: boolean;
  lastSeen: number | null;
  places: { place: Place; device: Device; /** Why it cannot be removed from here, or null. */ stays: string | null }[];
};

/**
 * What the machines know, by the name of the device. Each machine has an ID and a key of its own for
 * it, so the name is all that they have in common. Two devices with the same name are one here.
 */
export function everywhere(lists: { place: Place; devices: Device[] }[]): Everywhere[] {
  const found = new Map<string, Everywhere>();
  for (const { place, devices } of lists) {
    const { device: own, permissions } = place.connection.state;
    for (const device of devices) {
      const entry = found.get(device.name) ?? {
        name: device.name,
        person: null,
        own: false,
        online: false,
        lastSeen: null,
        places: [],
      };
      found.set(device.name, entry);
      entry.person ??= device.person;
      entry.own ||= device.id === own;
      entry.online ||= device.online;
      entry.lastSeen = Math.max(entry.lastSeen ?? 0, device.lastSeen ?? 0) || null;
      const has = { ...NO_RIGHTS, ...device.permissions };
      const isMore = !place.onlyLook && Object.keys(NO_RIGHTS).some((right) => has[right as keyof Permissions] && !permissions[right as keyof Permissions]);
      let stays = null;
      if (device.person) stays = `It gets in as a device of ${device.person}, which the config file of ${place.name} says.`;
      else if (isMore) stays = `It may do more on ${place.name} than this device, so only ${place.name} itself can remove it.`;
      entry.places.push({ place, device, stays });
    }
  }
  return [...found.values()].sort((a, b) => Number(b.own) - Number(a.own) || a.name.localeCompare(b.name));
}

/** Removes the device from each machine that lets this one do it. Resolves with those where it did not work. */
export async function removeEverywhere({ places }: Everywhere): Promise<{ name: string; why: string }[]> {
  const left: { name: string; why: string }[] = [];
  await Promise.all(
    places.map(async ({ place, device, stays }) => {
      try {
        if (stays) throw new Error(stays);
        await place.connection.act({ type: 'revoke', device: device.id });
      } catch (error) {
        left.push({ name: place.name, why: error instanceof Error ? error.message : String(error) });
      }
    }),
  );
  return left;
}
