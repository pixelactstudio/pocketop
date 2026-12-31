// Every address of the page. A screen is a file of its own and loads apart from the first page.
import { createRootRoute, createRoute, createRouter, lazyRouteComponent, redirect, type StaticDataRouteOption } from '@tanstack/react-router';
import type { ReactNode } from 'react';

import { named } from './address.ts';
import { MachineFrame, type Tab } from './frame.tsx';
import { Broken, NoPage } from './pages.tsx';
import { ListPage, Shell } from './shell.tsx';

const chunks: (() => unknown)[] = [];
function screen(load: () => Promise<{ default: () => ReactNode }>) {
  const component = lazyRouteComponent(load);
  chunks.push(() => component.preload?.());
  return component;
}
/**
 * Loads every screen. After the first paint, so that a page that was open when `pocketop web`
 * stopped can still be walked through.
 */
export const preload = (): void => chunks.forEach((load) => void Promise.resolve(load()).catch(() => {}));

const text = (value: unknown): string | undefined =>
  value === undefined || value === null || value === '' ? undefined : String(value);

const root = createRootRoute({ component: Shell, notFoundComponent: () => <NoPage title="There is no page here" /> });
const top = <const P extends string>(path: P, load: Parameters<typeof screen>[0]) =>
  createRoute({ getParentRoute: () => root, path, component: screen(load) });

const machine = createRoute({ getParentRoute: () => root, path: '/machines/$id', component: MachineFrame });
const under = <const P extends string>(tab: Tab, path: P, title: string, load: Parameters<typeof screen>[0]) =>
  createRoute({ getParentRoute: () => machine, path, component: screen(load), staticData: { tab, title } });

// ---- Settings of a machine, and the addresses that its parts had before the tab.

const general = createRoute({
  getParentRoute: () => machine,
  path: 'settings',
  component: screen(() => import('./settings/general.tsx')),
  staticData: { tab: 'settings', title: 'Settings', saysSeen: true },
});
const moved = <const P extends string>(
  path: P,
  to: '/machines/$id/settings' | '/machines/$id/settings/recording' | '/machines/$id/settings/about',
) =>
  createRoute({
    getParentRoute: () => machine,
    path,
    beforeLoad: () => {
      throw redirect({ to, params: true, replace: true });
    },
  });

// ---- History. What it shows is in the address, so that a reload and a copied link show the same.

export type Look = { range?: string; end?: number; show?: string; by?: string; app?: string; find?: string };

const historyPage = <const P extends string>(path: P, title: string, load: Parameters<typeof screen>[0]) =>
  createRoute({
    getParentRoute: () => machine,
    path,
    component: screen(load),
    staticData: { tab: 'history', title },
    validateSearch: (search: Record<string, unknown>): Look => ({
      range: text(search.range),
      end: Number(search.end) || undefined,
      show: text(search.show),
      by: text(search.by),
      app: text(search.app),
      find: text(search.find),
    }),
  });

// ---- Overview, and the pages of one measurement below it.

const overview = createRoute({
  getParentRoute: () => machine,
  path: '/',
  component: lazyRouteComponent(() => import('./machine.tsx')),
});
const disks = under('overview', 'disks', 'Disks', () => import('./details/disks.tsx'));
const disk = createRoute({
  getParentRoute: () => disks,
  path: '$mount',
  params: named('mount'),
  component: screen(() => import('./details/disk.tsx')),
  staticData: { tab: 'overview', title: 'Disk', detail: true },
});

// ---- Running: each list with the details of one of its entries.

const detail = (tab: Tab, title: string): StaticDataRouteOption => ({ tab, title, detail: true });

const programs = under('running', 'running', 'Running', () => import('./running/programs.tsx'));
const program = createRoute({
  getParentRoute: () => programs,
  path: 'app/$name',
  params: named('name'),
  component: screen(() => import('./running/app.tsx')),
  staticData: detail('running', 'Program'),
});
const process = createRoute({
  getParentRoute: () => programs,
  path: 'process/$pid',
  // A number is used again by another process; with when it started, it is one.
  validateSearch: (search: Record<string, unknown>) => ({ started: Number(search.started) || 0 }),
  component: screen(() => import('./running/process.tsx')),
  staticData: detail('running', 'Process'),
});

const services = createRoute({
  getParentRoute: () => machine,
  id: 'services',
  component: screen(() => import('./running/services.tsx')),
});
const serviceList = createRoute({
  getParentRoute: () => services,
  path: 'running/services',
  staticData: { tab: 'running', title: 'Services' },
});
const service = createRoute({
  getParentRoute: () => services,
  path: 'running/service/$name',
  params: named('name'),
  component: screen(() => import('./running/service.tsx')),
  staticData: detail('running', 'Service'),
});

const containers = createRoute({
  getParentRoute: () => machine,
  id: 'containers',
  component: screen(() => import('./running/containers.tsx')),
});
const containerList = createRoute({
  getParentRoute: () => containers,
  path: 'running/containers',
  staticData: { tab: 'running', title: 'Containers' },
});
const container = createRoute({
  getParentRoute: () => containers,
  path: 'running/container/$name',
  params: named('name'),
  component: screen(() => import('./running/container.tsx')),
  staticData: detail('running', 'Container'),
});

const logs = createRoute({
  getParentRoute: () => machine,
  path: 'logs',
  validateSearch: (search: Record<string, unknown>): { service?: string; time?: number; level?: string } => ({
    service: text(search.service),
    time: Number(search.time) || undefined,
    level: text(search.level),
  }),
  component: screen(() => import('./running/logs.tsx')),
  staticData: { tab: 'running', title: 'Logs' },
});

// ---- Alerts: what fires and what did, each list with the details of one.

// One alert of a rule: firing, or since `since`.
const alertOf = (search: Record<string, unknown>): { rule?: string; subject?: string; since?: number } => ({
  rule: text(search.rule),
  subject: text(search.subject),
  since: Number(search.since) || undefined,
});

const now = createRoute({
  getParentRoute: () => machine,
  id: 'now',
  component: screen(() => import('./alerts/alerts.tsx')),
});
const firing = createRoute({
  getParentRoute: () => now,
  path: 'alerts',
  validateSearch: alertOf,
  // Links from before name the alert here.
  beforeLoad: ({ search, params }) => {
    if (search.rule) throw redirect({ to: '/machines/$id/alerts/one', params, search, replace: true });
  },
  staticData: { tab: 'alerts', title: 'Alerts' },
});
const alert = createRoute({
  getParentRoute: () => now,
  path: 'alerts/one',
  validateSearch: alertOf,
  component: screen(() => import('./alerts/one.tsx')),
  staticData: detail('alerts', 'Alert'),
});
const past = createRoute({
  getParentRoute: () => machine,
  id: 'past',
  component: screen(() => import('./alerts/past.tsx')),
});
const pastList = createRoute({
  getParentRoute: () => past,
  path: 'alerts/past',
  // With a rule and a thing, the address from before of all times of one.
  validateSearch: (search: Record<string, unknown>): { rule?: string; thing?: string; range?: string } => ({
    rule: text(search.rule),
    thing: text(search.thing),
    range: text(search.range),
  }),
  staticData: { tab: 'alerts', title: 'Past alerts' },
});
const pastAlert = createRoute({
  getParentRoute: () => past,
  path: 'alerts/past/one',
  validateSearch: (search: Record<string, unknown>): ReturnType<typeof alertOf> & { range?: string } => ({
    ...alertOf(search),
    range: text(search.range),
  }),
  component: screen(() => import('./alerts/one.tsx')),
  staticData: detail('alerts', 'Past alert'),
});
const rules = under('alerts', 'alerts/rules', 'Alert rules', () => import('./alerts/rules.tsx'));
const rule = createRoute({
  getParentRoute: () => rules,
  path: '$name',
  params: named('name'),
  component: screen(() => import('./alerts/rule.tsx')),
  staticData: detail('alerts', 'Alert rule'),
});
const newRule = createRoute({
  getParentRoute: () => rules,
  path: 'new',
  // What a page that offers "Alert me" fills in, see `filledIn` of `@pocketop/client/alert-me.ts`.
  validateSearch: (search: Record<string, unknown>): { what?: string; which?: string; number?: string; unit?: string } => ({
    what: text(search.what),
    which: text(search.which),
    number: text(search.number),
    unit: text(search.unit),
  }),
  component: screen(() => import('./alerts/rule-new.tsx')),
  staticData: detail('alerts', 'New rule'),
});
const receivers = under('alerts', 'alerts/receivers', 'Receivers', () => import('./alerts/receivers.tsx'));
const receiver = createRoute({
  getParentRoute: () => receivers,
  path: '$name',
  params: named('name'),
  component: screen(() => import('./alerts/receiver.tsx')),
  staticData: detail('alerts', 'Receiver'),
});
const newReceiver = createRoute({
  getParentRoute: () => receivers,
  path: 'new',
  component: screen(() => import('./alerts/receiver-new.tsx')),
  staticData: detail('alerts', 'New receiver'),
});

const routeTree = root.addChildren([
  createRoute({ getParentRoute: () => root, path: '/', component: ListPage }),
  top('/add', () => import('./machines/add.tsx')),
  top('/alerts', () => import('./machines/firing.tsx')),
  top('/all', () => import('./machines/all.tsx')),
  top('/settings', () => import('./settings/browser.tsx')),
  top('/settings/devices', () => import('./settings/devices.tsx')),
  top('/share', () => import('./machines/share.tsx')),
  // All the pages that show the parts, only while the page is being worked on.
  ...(import.meta.env.DEV ? [top('/dev/parts', () => import('./dev/parts.tsx'))] : []),
  machine.addChildren([
    overview,
    under('overview', 'cpu', 'CPU', () => import('./details/cpu.tsx')),
    under('overview', 'memory', 'Memory', () => import('./details/memory.tsx')),
    under('overview', 'network', 'Network', () => import('./details/network.tsx')),
    disks.addChildren([disk]),
    under('overview', 'graphics', 'Graphics card', () => import('./details/graphics.tsx')),
    under('overview', 'heat', 'Temperatures', () => import('./details/heat.tsx')),
    under('overview', 'power', 'Power', () => import('./details/power.tsx')),
    under('overview', 'battery', 'Battery', () => import('./details/battery.tsx')),
    general,
    under('settings', 'settings/recording', 'Recording', () => import('./details/recording.tsx')),
    under('settings', 'settings/about', 'About', () => import('./details/about.tsx')),
    moved('edit', '/machines/$id/settings'),
    moved('recording', '/machines/$id/settings/recording'),
    moved('about', '/machines/$id/settings/about'),
    historyPage('history', 'History', () => import('./history/history.tsx')),
    under('history', 'history/at/$time', 'History', () => import('./history/at.tsx')),
    historyPage('history/records', 'Records', () => import('./history/records.tsx')),
    historyPage('history/events', 'Events', () => import('./history/events.tsx')),
    historyPage('history/usage', 'Who used what', () => import('./history/usage.tsx')),
    under('history', 'history/night', 'Night watch', () => import('./history/night.tsx')),
    programs.addChildren([program, process]),
    services.addChildren([serviceList, service]),
    containers.addChildren([containerList, container]),
    under('running', 'running/ports', 'Ports', () => import('./running/ports.tsx')),
    logs,
    now.addChildren([firing, alert]),
    past.addChildren([pastList, pastAlert]),
    rules.addChildren([newRule, rule]),
    receivers.addChildren([newReceiver, receiver]),
  ]),
]);

export const router = createRouter({ routeTree, defaultErrorComponent: Broken, scrollRestoration: true });

declare module '@tanstack/react-router' {
  interface Register {
    router: typeof router;
  }
}
