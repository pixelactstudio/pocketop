// One machine at a glance: what runs on it now.
import { clean, cleanText } from '@pocketop/client/check.ts';
import { ENERGY_STEP, kwhByPart, POWER } from '@pocketop/client/energy.ts';
import { inSteps } from '@pocketop/client/fired.ts';
import { capacity, clock, energy, heat, midnight, partOf, power, share, since, size, speed } from '@pocketop/client/format.ts';
import type { IconName } from '@pocketop/client/icons.ts';
import { percent, watts, type Live } from '@pocketop/client/live.ts';
import { batteryWords, loadText, processorName } from '@pocketop/client/measures.ts';
import { saidOf } from '@pocketop/client/said.ts';
import { mainSensor, nearLimit, sensorName } from '@pocketop/client/sensors.ts';
import { presentText } from '@pocketop/client/watching.ts';
import type { Alert } from '@pocketop/protocol';
import { Link } from '@tanstack/react-router';
import { type ReactNode, useRef, useState } from 'react';

import { useShown } from './alerts/ignored.ts';
import { useScreen } from './context.ts';
import { LiveGraph } from './live-graph.tsx';
import { Icon } from './parts.tsx';
import { Headline, Sign } from './parts/heads.tsx';
import { CHIPS, type Chip, fullestFirst, gpuOf, graphOf, physicalOf, programsOf, speeds } from './parts/live-data.ts';
import { type Scale, useScale } from './prefs.ts';
import { Programs } from './programs.tsx';
import { useAnswer, useWatch } from './use.ts';
import { worst, worstAbout } from './words.ts';

const NEEDS = {
  cpu: true,
  memory: true,
  disks: true,
  networks: true,
  temperatures: true,
  batteries: true,
  gpus: true,
  processes: true,
};

// ---- Rows of the measurements, the one on the stage left out.

/** The page of each measurement. */
const PAGES = {
  cpu: '/machines/$id/cpu',
  memory: '/machines/$id/memory',
  network: '/machines/$id/network',
  disks: '/machines/$id/disks',
  graphics: '/machines/$id/graphics',
  heat: '/machines/$id/heat',
  power: '/machines/$id/power',
  battery: '/machines/$id/battery',
} as const;

/** The page of what the stage shows, whose row is left out. */
const SHOWN_PAGE: Record<Chip, keyof typeof PAGES> = { cpu: 'cpu', memory: 'memory', network: 'network', disks: 'disks', gpu: 'graphics' };

type Measure = { page: keyof typeof PAGES; chip?: Chip; icon: IconName; title: string; second?: string; value: ReactNode };

const value = (number: string, unit?: string, sign?: ReactNode) => (
  <>
    {sign}
    <b>{number}</b>
    {unit ? <span className="quiet">{unit}</span> : null}
  </>
);

function measuresOf(live: Live, alerts: Alert[], energyToday: number | null | undefined, scale: Scale): Measure[] {
  const { cpu, memory, disks, temperatures, batteries } = live;
  const physical = physicalOf(live);
  const [down, up] = speeds(live, 'network');
  const full = fullestFirst(live)[0];
  const gpu = gpuOf(live);
  const sensor = mainSensor(temperatures);
  const near = sensor ? nearLimit(sensor.celsius, sensor.critical) : undefined;
  const battery = batteries[0];
  const drawn = watts(live);
  const rows: (Measure | false | null | undefined)[] = [
    cpu && {
      page: 'cpu',
      chip: 'cpu',
      icon: 'processor',
      title: 'CPU',
      second: cpu.load ? `Load ${loadText(cpu.load[0])} of ${cpu.cores.length}` : clean(processorName(cpu.model)),
      value: value(share(cpu.usage)),
    },
    memory && {
      page: 'memory',
      chip: 'memory',
      icon: 'memory',
      title: 'Memory',
      second: `${share(percent(memory.used, memory.total))} of ${capacity(memory.total)}`,
      value: value(size(memory.used)),
    },
    physical.length > 0 && {
      page: 'network',
      chip: 'network',
      icon: 'network',
      title: 'Network',
      second: [`${speed(up)} up`, physical.length === 1 && clean(physical[0]!.name)].filter(Boolean).join(', '),
      value: value(speed(down), 'down'),
    },
    full && {
      page: 'disks',
      chip: 'disks',
      icon: 'disk',
      title: 'Disks',
      second:
        disks.length > 4
          ? `${clean(full.mount)}, fullest of ${disks.length} disks`
          : `${partOf(full.used, full.total)} on ${clean(full.mount)}`,
      value: value(share(percent(full.used, full.total)), undefined, <Sign of={worstAbout(alerts, full.mount)} />),
    },
    gpu && {
      page: 'graphics',
      chip: 'gpu',
      icon: 'graphics',
      title: 'Graphics card',
      second: gpu.asleep
        ? undefined
        : [
            gpu.memoryUsed !== null && gpu.memoryTotal !== null && partOf(gpu.memoryUsed, gpu.memoryTotal),
            gpu.celsius !== null && heat(gpu.celsius, scale),
            gpu.watts !== null && power(gpu.watts),
          ]
            .filter(Boolean)
            .join(', '),
      value: value(gpu.asleep ? 'Asleep' : gpu.usage === null ? '–' : share(gpu.usage)),
    },
    sensor && {
      page: 'heat',
      icon: 'heat',
      title: 'Temperatures',
      second: [sensorName(clean(sensor.label)), sensor.critical !== null && `limit ${heat(sensor.critical, scale)}`].filter(Boolean).join(', '),
      value: value(heat(sensor.celsius, scale), undefined, <Sign of={near && { severity: near }} />),
    },
    drawn !== null && {
      page: 'power',
      icon: 'power',
      title: 'Power',
      second: typeof energyToday === 'number' ? `${energy(energyToday)} today` : undefined,
      value: value(power(drawn)),
    },
    battery && {
      page: 'battery',
      icon: battery.state === 'charging' ? 'charging' : 'battery',
      title: 'Battery',
      second: batteryWords(battery),
      value: value(share(battery.percent)),
    },
  ];
  return rows.filter((row) => !!row);
}

/**
 * A row with a graph shows it above, and the sign at its end opens the page about it. Any other row
 * opens that page.
 */
function Measures({ rows, choose }: { rows: Measure[]; choose?: (chip: Chip) => void }) {
  const { machine } = useScreen();
  return (
    <div className="measure-list">
      {rows.map(({ page, chip, icon, title, second, value }) => {
        const inside = (
          <>
            <span className="circle">
              <Icon name={icon} />
            </span>
            <span className="words">
              <span className="title">{title}</span>
              {second ? <span className="second">{second}</span> : null}
            </span>
            <span className="value">{value}</span>
          </>
        );
        const details = { to: PAGES[page], params: { id: machine.id } };
        const sign = <Icon name="next" size={16} />;
        return chip && choose ? (
          <div key={page} className="measure-row">
            <button className="measure" title={`Show ${title} above`} onClick={() => choose(chip)}>
              {inside}
            </button>
            <Link {...details} className="icon-button onward" aria-label={`${title} in detail`} title={`${title} in detail`}>
              {sign}
            </Link>
          </div>
        ) : (
          <Link key={page} {...details} className="measure whole">
            {inside}
            <span className="onward">{sign}</span>
          </Link>
        );
      })}
    </div>
  );
}

// ---- The screen.

export default function Overview() {
  const scale = useScale();
  const { machine, connection, state, online, gone, now } = useScreen();
  useWatch(NEEDS);
  const { live, recent, alerts } = state;
  const [chosen, setChosen] = useState<Chip>('cpu');
  const headline = useRef<HTMLDivElement>(null);

  const alert = worst(useShown(machine.id, alerts));
  const rules = useAnswer(`rules ${state.edits}`, online && !!alert, () => connection.rules(), 0, connection).data;
  const drawn = watts(live);
  const energyToday = useAnswer(
    `power ${midnight(now)}`,
    online && drawn !== null,
    async () => {
      const range = { from: midnight(Date.now()), to: Date.now() };
      const series = await inSteps((query) => connection.history(query), POWER, range, ENERGY_STEP);
      return kwhByPart(series, ENERGY_STEP, Date.now()).total;
    },
    5 * 60_000,
    connection,
  ).data;

  const has: Record<Chip, boolean> = {
    cpu: true,
    memory: true,
    network: physicalOf(live).length > 0,
    disks: live.disks.length > 0,
    gpu: live.gpus.length > 0,
  };
  const chip = has[chosen] ? chosen : 'cpu';
  const at = live.time ? clock(live.time) : '';
  const rows = measuresOf(live, alerts, energyToday, scale);
  const programs = programsOf(live.processes);
  const stage = { live, recent, alerts, connection, online, now };

  const table = (title: string) => <Programs programs={programs} processes={live.processes.length} title={title} />;

  // The frame says why, and this is what was last known.
  if (gone) {
    return (
      <div className="sheet columns">
        <section className="measures">
          <div className="section-head">
            <h2>Last known</h2>
            <span className="quiet">at {at}</span>
          </div>
          <Measures rows={rows} />
        </section>
        {table(`Programs at ${at}`)}
      </div>
    );
  }
  return (
    <>
      {alert && online ? (
        <div role="status">
          <Link to="/machines/$id/alerts" params={{ id: machine.id }} className={`alert-line ${alert.severity}`}>
            <Icon name={alert.severity} />
            <span className="said">
              {saidOf(cleanText(presentText(alert, rules?.find((rule) => rule.settings.name === alert.rule), live, scale), 200)).line}
            </span>
            <span className="since quiet">{since(alert.since, now)}</span>
            <Icon name="next" size={16} />
          </Link>
        </div>
      ) : null}
      <div ref={headline} className="stage">
        <Headline chip={chip} {...stage} />
      </div>
      {chip === 'gpu' && gpuOf(live)?.asleep ? null : (
        // Its own graph for each chip, so that none slides over from another.
        <LiveGraph key={chip} name={CHIPS[chip]} data={graphOf(chip, live, recent)} />
      )}
      <div className="chips" role="group" aria-label="What the graph shows">
        {(Object.keys(CHIPS) as Chip[])
          .filter((one) => has[one])
          .map((one) => (
            <button key={one} aria-pressed={one === chip} onClick={() => setChosen(one)}>
              {CHIPS[one]}
            </button>
          ))}
      </div>
      <div className="sheet columns">
        <section className="measures">
          <div className="section-head">
            <h2>Measurements</h2>
            <div className="aside">
              <Link to={PAGES[SHOWN_PAGE[chip]]} params={{ id: machine.id }} className="quiet">
                {CHIPS[chip]} in detail
              </Link>
            </div>
          </div>
          <Measures
            rows={rows.filter((row) => row.chip !== chip)}
            choose={(one) => {
              setChosen(one);
              // A row below the fold: bring the graph that it changed into view.
              headline.current?.scrollIntoView({ block: 'nearest' });
            }}
          />
        </section>
        {table('Programs')}
      </div>
    </>
  );
}
