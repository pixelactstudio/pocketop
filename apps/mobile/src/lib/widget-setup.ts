// What a widget is set to: what of it has to be read, and what the page that sets it up can offer.
import type { Service } from '@pocketop/protocol';
import { clean, cleanText } from '@pocketop/client/check.ts';
import type { Live } from '@pocketop/client/live.ts';
import { shortService } from '@pocketop/client/running.ts';

import { NOTHING_MORE, pickOf, type Reading, type Wants } from './reading.ts';
import type { Shows } from './widgets.ts';

/** `space` is the disk space, `number` the one with one number. The names are also in Widgets.kt. */
export type WidgetKind = 'all' | 'machine' | 'graph' | 'battery' | 'alerts' | 'programs' | 'services' | 'space' | 'number';

/** One widget on the home screen that a machine was chosen for. */
export type WidgetThere = {
  kind: WidgetKind;
  machine: string;
  shows: string;
  /** See `pickOf`. In the order of the widget. */
  picked: string[];
  /** One machine, so high that all four values stand below its graph. */
  isLarge: boolean;
};

/** More names do not fit into 4 by 2. */
export const MOST_PICKED = 6;

/** What the widgets of a machine show that has to be asked for. */
export function wantsOf(widgets: WidgetThere[], machine: string): Wants {
  const own = widgets.filter((one) => one.machine === machine);
  const has = (kind: WidgetKind, shows?: Shows) =>
    own.some((one) => one.kind === kind && (shows === undefined || one.shows === shows));
  return {
    layers: has('graph', 'memory'),
    busiest: has('programs'),
    heat: has('graph', 'heat') || has('number', 'heat') || own.some((one) => one.kind === 'machine' && one.isLarge),
    heatDay: has('graph', 'heat'),
    power: has('graph', 'power'),
    picks: [...new Set(own.filter(({ kind }) => kind === 'services').flatMap(({ picked }) => picked))],
  };
}

/** What the page that sets up such a widget has to know of every machine, once. */
export function wantsToChoose(kind: WidgetKind): Wants {
  const isGraph = kind === 'graph';
  return { ...NOTHING_MORE, busiest: kind === 'programs', heat: isGraph || kind === 'number', heatDay: isGraph, power: isGraph };
}

export const together = (a: Wants, b: Wants): Wants => ({
  layers: a.layers || b.layers,
  busiest: a.busiest || b.busiest,
  heat: a.heat || b.heat,
  heatDay: a.heatDay || b.heatDay,
  power: a.power || b.power,
  picks: [...new Set([...a.picks, ...b.picks])],
});

/** As on the chips. */
export const SHOWS_TITLES: Record<Shows, string> = {
  cpu: 'CPU',
  memory: 'Memory',
  disk: 'Disk',
  network: 'Network',
  disks: 'Disks',
  heat: 'Temperature',
  power: 'Power',
  battery: 'Battery',
};

const CHOICES: Partial<Record<WidgetKind, Shows[]>> = {
  graph: ['cpu', 'memory', 'network', 'disks', 'heat', 'power'],
  number: ['cpu', 'memory', 'disk', 'heat', 'battery'],
  programs: ['cpu', 'memory'],
};

/**
 * The chips for the chosen machine, none for a widget without a choice. A value that the machine does
 * not have is left out. One that is not known yet is too, unless it is the one that was `chosen`.
 */
export function offered(kind: WidgetKind, reading: Reading | null, chosen: string | null): Shows[] {
  const has = (shows: Shows): boolean => {
    const known = { disk: reading?.disk, battery: reading?.battery, heat: reading?.heat, power: reading?.power };
    if (!(shows in known)) return true;
    // A row of the list of machines keeps a reading without any values.
    const found = reading?.cpu == null ? undefined : known[shows as keyof typeof known];
    if (found === undefined) return shows === chosen;
    return found !== null && !('now' in found && found.now === null);
  };
  return (CHOICES[kind] ?? []).filter(has);
}

/** A service or container that can be picked. */
export type Pickable = {
  pick: string;
  kind: 'service' | 'container';
  /** As the machine calls it, for its mark. */
  name: string;
  image: string | null;
  title: string;
  /** `Up 2 weeks (healthy)`, or what a service is for. */
  second: string;
  state: Service['state'];
};

/** All containers and services of a machine, each by name. */
export function pickable({ services, containers }: Pick<Live, 'services' | 'containers'>): Pickable[] {
  const byTitle = (a: Pickable, b: Pickable) => a.title.toLowerCase().localeCompare(b.title.toLowerCase());
  const found = containers.map(
    ({ name, image, running, status }): Pickable => ({
      ...{ pick: pickOf('container', name), kind: 'container', name, image },
      ...{ title: clean(name), second: cleanText(status, 80), state: running ? 'running' : 'stopped' },
    }),
  );
  const others = services.map(
    ({ name, description, state }): Pickable => ({
      ...{ pick: pickOf('service', name), kind: 'service', name: shortService(name), image: null },
      ...{ title: clean(shortService(name)), second: cleanText(description, 120), state },
    }),
  );
  return [...found.sort(byTitle), ...others.sort(byTitle)];
}
