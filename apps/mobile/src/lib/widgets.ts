// What the widgets show, written into one file that Android reads without this app. All words and
// numbers are ready in it. Kotlin only chooses, looks at the age and draws: see WidgetData.kt.
import { batteryEnd } from '@pocketop/client/battery.ts';
import { clean, cleanText } from '@pocketop/client/check.ts';
import { capacity, clock, coresParts, diskName, heat, heatParts, power, share, size, sizeParts, span, speedParts } from '@pocketop/client/format.ts';
import type { Scale } from '@pocketop/client/format.ts';
import { percent } from '@pocketop/client/live.ts';
import { inUnit } from '@pocketop/client/measures.ts';
import { inOrder } from '@pocketop/client/order.ts';
import { shortService } from '@pocketop/client/running.ts';
import { saidOf } from '@pocketop/client/said.ts';

import { alertLink, machineLink, thingLink } from './links.ts';
import { widgetMark, type WidgetMark } from './marks.ts';
import { idOf, isIgnored, markOf, type Note, type Notifications } from './notifications.ts';
import { pickedOf, type Busy, type Curve, type Picked, type Reading, type Space } from './reading.ts';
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
  /** Why the machine has no such value: `No temperature sensor`. Only for those that it was asked for. */
  missing: Partial<Record<Shows, string>>;
  /** The three fullest, the first one is also `values.disk`. */
  disks: WidgetDisk[];
  /** Null when no widget shows them, or nobody has asked yet. The most first. */
  programs: { cpu: WidgetPrograms; memory: WidgetPrograms } | null;
  /** What was picked for any widget of this machine. */
  services: WidgetService[];
};

export type WidgetDisk = {
  name: string;
  link: string;
  /** `91%`. */
  used: string;
  percent: number;
  /** `1.4 TB free`. */
  free: string;
};

export type WidgetPrograms = {
  /** Of all `short` numbers: `cores`, `GB` or `MB`. */
  unit: string;
  rows: {
    name: string;
    link: string;
    /** `6.1 cores`. */
    value: string;
    /** `6.1`, where the unit stands in the title. */
    short: string;
    mark: WidgetMark | null;
  }[];
};

export type WidgetService = {
  /** As in the settings of the widget: see `pickOf`. */
  pick: string;
  name: string;
  link: string;
  state: Picked['state'];
  /** Of the last change, when the machine says it. */
  since: number | null;
  mark: WidgetMark | null;
};

export type WidgetAlert = {
  /** As in the messages. "Ignore for a day" on one takes the alert out at once. */
  id: string;
  link: string;
  severity: Worst;
  message: string;
  /** Which one of `disks` it is about. */
  disk: number | null;
};

/** `disk` is how full the fullest one is, `disks` is what all of them read and write. */
export type Shows = 'cpu' | 'memory' | 'disk' | 'network' | 'disks' | 'heat' | 'power' | 'battery';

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
  { theme, scale }: Pick<Settings, 'theme' | 'scale'>,
  machines: WidgetSource[],
  notifications: Notifications,
  now: number,
  arranged = false,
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
        message: saidOf(cleanText(note.message, 120)).line,
        disk: reading ? indexOf(disksOf(reading).map(({ mount }) => mount), note.subject) : null,
      }));
  return {
    theme,
    machines: inOrder(listed, arranged).map(({ machine }) => ({
      id: machine.id,
      name: clean(machine.name),
      link: machineLink(machine.id),
      away: machine.away,
      time: machine.reading && machine.reading.cpu !== null ? machine.reading.time : null,
      seen: machine.lastSeen,
      alerts: alertsOf(machine),
      values: valuesOf(machine.reading, scale),
      missing: missingOf(machine.reading),
      ...thingsOf(machine.id, machine.reading),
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

const indexOf = (names: string[], name: string): number | null => (names.includes(name) ? names.indexOf(name) : null);

const disksOf = ({ disk, otherDisks }: Reading): Space[] => (disk ? [disk, ...(otherDisks ?? [])] : []);

/** Everything with a page of its own: disks, programs and services. */
function thingsOf(id: string, reading: Reading | null): Pick<WidgetMachine, 'disks' | 'programs' | 'services'> {
  if (!reading) return { disks: [], programs: null, services: [] };
  const { busiest, picked } = reading;
  return {
    disks: disksOf(reading).map(({ mount, used, total }) => ({
      // `C:` for `C:\\`.
      name: clean(mount).replace(/^([A-Za-z]:)\\$/, '$1'),
      link: thingLink(id, 'disk', mount),
      used: share(percent(used, total)),
      percent: percent(used, total),
      free: `${size(total - used)} free`,
    })),
    programs: busiest ? { cpu: programsOf(id, busiest.cpu, 'cpu'), memory: programsOf(id, busiest.memory, 'memory') } : null,
    services: (picked ?? []).flatMap((one) => serviceOf(id, one)),
  };
}

/** A service or container as the widget has it. Nothing for a pick that is neither. */
export function serviceOf(id: string, { pick, state, since, image }: Picked): WidgetService[] {
  const { kind, name } = pickedOf(pick) ?? {};
  if (!kind || !name) return [];
  const short = shortService(name);
  const mark = kind === 'service' ? widgetMark(short, null, kind) : widgetMark(image ?? name, name, kind);
  return [{ pick, name: clean(short), link: thingLink(id, kind, name), state, since, mark }];
}

function programsOf(id: string, rows: Busy[], by: 'cpu' | 'memory'): WidgetPrograms {
  // Small machines have programs with much less than a GB.
  const unit = by === 'cpu' ? 'cores' : (rows[0]?.memory ?? 0) < 1024 ** 3 ? 'MB' : 'GB';
  return {
    unit,
    rows: rows.map(({ name, inside, cpu, memory }) => {
      const { number } = coresParts(cpu);
      return {
        name: clean(name),
        link: thingLink(id, 'app', name),
        value: by === 'cpu' ? `${number} ${unit}` : size(memory),
        short: by === 'cpu' ? number : inUnit(memory, unit),
        mark: widgetMark(name, inside, 'program'),
      };
    }),
  };
}

/** What the machine said that it does not have. What nobody has asked for is not here. */
function missingOf(reading: Reading | null): WidgetMachine['missing'] {
  if (!reading || reading.cpu === null) return {};
  const { disk, battery, heat, power } = reading;
  return {
    ...(!disk && { disk: 'No disks' }),
    ...(!battery && { battery: 'No battery' }),
    ...(heat && heat.now === null && { heat: 'No temperature sensor' }),
    ...(power && power.now === null && { power: power.tooOld ? 'Needs a newer Pocketop' : 'Not measured' }),
  };
}

const NO_VALUES: WidgetMachine['values'] = {
  cpu: null,
  memory: null,
  disk: null,
  network: null,
  disks: null,
  heat: null,
  power: null,
  battery: null,
};

export function valuesOf(reading: Reading | null, scale: Scale = 'C'): WidgetMachine['values'] {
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
  const [hot, watts] = [reading.heat, reading.power];
  const peakOf = (value: number | null, words: (value: number) => string) => (value === null ? '' : `Peak ${words(value)}`);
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
    // The curves stay in °C, because only their form can be seen.
    heat:
      typeof hot?.now === 'number'
        ? value({
            ...heatParts(hot.now, scale),
            ...{ beside: peakOf(hot.peak, (celsius) => heat(celsius, scale)), curves: [day.heat ?? []], top: null },
          })
        : null,
    power:
      typeof watts?.now === 'number'
        ? value({
            ...{ number: watts.now.toFixed(0), unit: 'W' },
            ...{ beside: peakOf(watts.peak, (value) => power(value)), curves: [day.power ?? []], top: null },
          })
        : null,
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
