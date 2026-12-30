// What the list of machines and the switcher show about each machine.
import { useEffect, useSyncExternalStore } from 'react';
import type { Needs } from '@pocketop/protocol';
import { clean } from '@pocketop/client/check.ts';
import type { Connection, Status } from '@pocketop/client/connection.ts';
import { diskName, heat, share, when } from '@pocketop/client/format.ts';
import { isLongterm, shortKernel } from '@pocketop/client/kernels.ts';
import { curve, fullest, hottest, percent } from '@pocketop/client/live.ts';
import { inOrder, type Listed } from '@pocketop/client/order.ts';

import { inFrontOf, markOf } from '@/lib/notifications';
import { useArranged, useMachineState, type Entry } from '@/machines';
import { useNotifications } from '@/notifications';
import { askForRow, useReading } from '@/reading';
import { useSettings } from '@/settings';
import { useNow } from './now.ts';
import type { MachineState } from './machine-row.tsx';

const DAY = 86_400_000;
/** A row does not need more than this. */
export const ROW_NEEDS: Partial<Needs> = { cpu: true, memory: true, disks: true };
/** A large one also shows the hottest sensor. */
export const LARGE_ROW_NEEDS: Partial<Needs> = { ...ROW_NEEDS, temperatures: true };

/** Only changes with the status, not with every value. */
export function useStatus(connection: Connection): Status {
  return useSyncExternalStore(connection.subscribe, () => connection.state.status);
}

/** All machines in the order of the list. Renders again when one comes or goes, not with each value. */
export function useListed(entries: Entry[]): (Listed & { entry: Entry })[] {
  const statuses = useSyncExternalStore(
    (listener) => {
      const stops = entries.map(({ connection }) => connection.subscribe(listener));
      return () => stops.forEach((stop) => stop());
    },
    () => entries.map(({ connection }) => connection.state.status).join(' '),
  ).split(' ') as Status[];
  const notifications = useNotifications();
  const now = useNow();
  const arranged = useArranged();
  return inOrder(
    entries.map((entry, index) => ({
      entry,
      name: entry.machine.name,
      tags: entry.machine.tags,
      status: statuses[index]!,
      mark: markOf(notifications, entry.machine.fingerprint, now),
    })),
    arranged,
  );
}

export function useGlance({ machine, connection }: Entry, needs: Partial<Needs>) {
  const id = machine.fingerprint;
  const { status, live, recent, problem } = useMachineState(connection, needs);
  const reading = useReading(id);
  const notifications = useNotifications();
  const { scale } = useSettings();
  const now = useNow();

  useEffect(() => {
    if (status === 'online') askForRow(id, connection);
  }, [status, id, connection]);

  const online = status === 'online';
  const mark = markOf(notifications, id, now);
  const front = inFrontOf(notifications, id, now)[0];
  const disk = online ? fullest(live) : null;
  const celsius = hottest(live);

  const state: MachineState =
    status === 'offline' || status === 'refused' ? status : online ? (mark?.severity ?? 'fine') : 'connecting';
  const system = reading?.system ? clean(reading.system) : undefined;
  const kernel = reading?.kernel ? clean(reading.kernel) : null;
  const seen = machine.lastSeen === null ? '' : `, seen ${when(machine.lastSeen, now)}`;
  const points = (reading?.day.cpu ?? []).map(([time, value]) => ({ time, value }));
  const last = points.at(-1)?.time ?? now;

  return {
    state,
    // Not from the first reading after connecting, which counted over almost no time.
    cpu: online ? (curve(recent, 'cpu', ({ cpu }) => cpu?.usage).at(-1)?.value ?? null) : null,
    system,
    kernel: kernel ? shortKernel(kernel) : undefined,
    longterm: isLongterm(kernel, system ?? ''),
    memory: online && live.memory ? share(percent(live.memory.used, live.memory.total)) : undefined,
    disk: disk ? { name: diskName(clean(disk.mount)), value: share(disk.percent) } : undefined,
    heat: online && celsius !== null ? heat(celsius, scale) : undefined,
    words: status === 'offline' ? `Offline${seen}` : status === 'refused' ? `Refused${seen}` : undefined,
    problem: state === 'offline' || state === 'refused' ? (problem ?? undefined) : undefined,
    alert: mark ? { severity: mark.severity, seen: !mark.isNew } : undefined,
    front: online ? front : undefined,
    points,
    range: { from: now - DAY, to: Math.max(now, last) },
  };
}
