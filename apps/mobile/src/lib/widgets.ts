// What the widgets show, written into one file that Android reads without this app. All words and
// numbers are ready in it. Kotlin only chooses, looks at the age and draws: see WidgetData.kt.
import { batteryEnd } from './battery.ts';
import { clean, cleanText } from './check.ts';
import { capacity, clock, diskName, share, sizeParts, span, speedParts } from './format.ts';
import { alertLink, machineLink } from './links.ts';
import { percent } from './live.ts';
import { idOf, isIgnored, markOf, type Note, type Notifications } from './notifications.ts';
import { inOrder } from './order.ts';
import type { Curve, Reading } from './reading.ts';
import type { Settings } from './settings.ts';

const DAY = 86_400_000;

type Worst = 'critical' | 'warning';

export type WidgetData = {
  theme: Settings['theme'];
  /** In the order of the widget with all machines. */
  machines: WidgetMachine[];
  /** When rules fired in the last 24 hours, on all machines. `to` is null while one fires. */
  spans: { id: string; from: number; to: number | null; severity: Worst }[];
};

export type WidgetMachine = {
  id: string;
  name: string;
  link: string;
  /** The last attempt did not reach it, so its values are from before. */
  away: boolean;
  /** When it was read. Null when it never was. */
  time: number | null;
  /** When it was last there at all. */
  seen: number | null;
  /** What fires and is not ignored, the worst first. */
  alerts: WidgetAlert[];
  values: Record<Shows, WidgetValue | null>;
};

export type WidgetAlert = {
  /** As in the messages. "Ignore for a day" on one takes the alert out at once. */
  id: string;
  link: string;
  severity: Worst;
  message: string;
  /** It is about the disk under `values.disk`. */
  isDisk: boolean;
};

/** `disk` is how full the fullest one is, `disks` is what all of them read and write. */
export type Shows = 'cpu' | 'memory' | 'disk' | 'network' | 'disks' | 'battery';

export type WidgetValue = {
  /** Such as `39.0`, `GB` and `of 64 GB`. */
  number: string;
  unit: string;
  beside: string;
  /** For a ring or a bar. */
  percent: number | null;
  /** The last 24 hours, one point for each quarter of an hour. Points are missing where it was off. */
  curves: Curve[];
  /**
   * The curve in layers, one for each program with much memory: how high all layers below the first
   * one reach, then all below the second one, and so on. The last is everything else. In percent, for
   * each point of the curve. Empty for one that has none.
   */
  layers: number[][];
  /** Where the curves end at the top. Null when they are not in percent. */
  top: 100 | null;
  charging: boolean;
};

export type WidgetSource = {
  id: string;
  name: string;
  lastSeen: number | null;
  reading: Reading | null;
  away: boolean;
};

export function widgetData(
  theme: Settings['theme'],
  machines: WidgetSource[],
  notifications: Notifications,
  now: number,
): WidgetData {
  const nobody = machines.every(({ away }) => away);
  const listed = machines.map((machine) => ({
    machine,
    name: machine.name,
    tags: [],
    // When nothing could be read, the last values count for all.
    status: machine.away && !nobody ? ('offline' as const) : ('online' as const),
    mark: markOf(notifications, machine.id, now),
  }));
  const shown = notifications.notes.filter(
    (note): note is Note & { severity: Worst } =>
      note.severity !== 'info' && !isIgnored(notifications.ignored, note, now),
  );
  const alertsOf = ({ id, reading }: WidgetSource): WidgetAlert[] =>
    shown
      .filter((note) => note.machine === id && note.ended === null)
      .sort((a, b) => rank(a) - rank(b) || b.since - a.since)
      .map((note) => ({
        id: idOf(note),
        link: alertLink(note),
        severity: note.severity,
        message: cleanText(note.message, 120),
        isDisk: note.subject === reading?.disk?.mount,
      }));
  return {
    theme,
    machines: inOrder(listed).map(({ machine }) => ({
      id: machine.id,
      name: clean(machine.name),
      link: machineLink(machine.id),
      away: machine.away,
      time: machine.reading && machine.reading.cpu !== null ? machine.reading.time : null,
      seen: machine.lastSeen,
      alerts: alertsOf(machine),
      values: valuesOf(machine.reading),
    })),
    spans: shown
      .filter(({ ended }) => ended === null || ended > now - DAY)
      .map((note) => ({
        id: idOf(note),
        from: Math.max(note.since, now - DAY),
        to: note.ended,
        severity: note.severity,
      }))
      .sort((a, b) => a.from - b.from),
  };
}

const rank = ({ severity }: { severity: Worst }) => (severity === 'critical' ? 0 : 1);

const NO_VALUES: WidgetMachine['values'] = {
  cpu: null,
  memory: null,
  disk: null,
  network: null,
  disks: null,
  battery: null,
};

export function valuesOf(reading: Reading | null): WidgetMachine['values'] {
  if (!reading) return NO_VALUES;
  const { cpu, peak, memory, disk, network, disks, battery, day, time } = reading;
  const value = (parts: Partial<WidgetValue> & Pick<WidgetValue, 'number' | 'unit' | 'curves'>): WidgetValue => ({
    beside: '',
    percent: null,
    layers: [],
    top: 100,
    charging: false,
    ...parts,
  });
  const ofHundred = (part: number) => ({ number: share(part).slice(0, -1), unit: '%', percent: part });
  const flow = (first: number, second: number, names: readonly [string, string], curves: Curve[]) => {
    const { number, unit } = speedParts(first);
    const other = speedParts(second);
    // The second one leaves its unit out when it is the same.
    const beside = `${other.number} ${other.unit === unit ? '' : `${other.unit} `}${names[1]}`;
    return value({ number, unit: `${unit} ${names[0]}`, beside, curves, top: null });
  };
  const used = memory && sizeParts(memory.used);
  return {
    cpu: cpu === null ? null : value({ ...ofHundred(cpu), beside: peak === null ? '' : `Peak ${share(peak)}`, curves: [day.cpu] }),
    memory:
      memory && used && memory.total > 0
        ? value({
            ...used,
            beside: `of ${capacity(memory.total)}`,
            percent: percent(memory.used, memory.total),
            curves: [day.memory],
            layers: layersOf(reading),
          })
        : null,
    disk: disk && value({ ...ofHundred(percent(disk.used, disk.total)), beside: diskName(clean(disk.mount)), curves: [day.disk] }),
    network: network && flow(network.down, network.up, ['down', 'up'], [day.down, day.up]),
    disks: disks && flow(disks.read, disks.written, ['read', 'written'], [day.read, day.written]),
    battery:
      battery &&
      value({
        ...ofHundred(battery.percent),
        beside: batteryWords(battery, time),
        curves: [day.battery],
        charging: battery.state === 'charging',
      }),
  };
}

function layersOf({ day, programs }: Reading): number[][] {
  if (!programs?.length) return [];
  const layers: number[][] = programs.map(() => []);
  for (const [index, [, whole]] of day.memory.entries()) {
    const parts = programs.map((program) => program.parts[index] ?? 0);
    let high = Math.max(0, whole - parts.reduce((sum, part) => sum + part, 0));
    for (let layer = parts.length - 1; layer >= 0; layer--) {
      // Memory that programs share counts for each of them, so together they can have more than there is.
      layers[layer]!.push(Math.round(Math.min(whole, high) * 10) / 10);
      high += parts[layer]!;
    }
  }
  return layers;
}

function batteryWords(battery: NonNullable<Reading['battery']>, time: number): string {
  const end = batteryEnd(battery, time);
  if (battery.state === 'charging') return end === null ? 'Charging' : `Full at ${clock(end)}`;
  if (battery.state === 'discharging') return end === null ? 'On battery' : `${span(end - time)} left`;
  return battery.state === 'full' ? 'Full' : 'Plugged in';
}
