// Screen 2: one machine.
import { clean, cleanText } from '@pocketop/client/check.ts';
import { ENERGY_STEP, kwhByPart, POWER } from '@pocketop/client/energy.ts';
import { inSteps } from '@pocketop/client/fired.ts';
import {
  capacity,
  clock,
  energy,
  heat,
  midnight,
  partOf,
  power,
  share,
  since,
  size,
  sizeParts,
  speed,
  speedParts,
  uptime,
  type Amount,
} from '@pocketop/client/format.ts';
import type { IconName } from '@pocketop/client/icons.ts';
import { curve, percent, sum, watts, type Live, type Moment } from '@pocketop/client/live.ts';
import { batteryWords, inUnit, loadText, memoryParts, processorName, samplesOf } from '@pocketop/client/measures.ts';
import { programsFrom, slices } from '@pocketop/client/programs.ts';
import { highestToday, nearestToLimit } from '@pocketop/client/range.ts';
import { saidOf } from '@pocketop/client/said.ts';
import { niceTop } from '@pocketop/client/series.ts';
import { presentText } from '@pocketop/client/watching.ts';
import type { Connection } from '@pocketop/client/connection.ts';
import type { Alert, Process, Program } from '@pocketop/protocol';
import { Link } from '@tanstack/react-router';
import { type ReactNode, useRef, useState } from 'react';

import { type GraphData, LiveGraph, type Sample } from './live-graph.tsx';
import { Icon, SystemLine, Words } from './parts.tsx';
import { Programs } from './programs.tsx';
import type { Machine } from './session.ts';
import { useAnswer, useMachine, useNow, useStatus, useTitle } from './use.ts';
import { TROUBLE, troubleOf, worst } from './words.ts';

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

const CHIPS = { cpu: 'CPU', memory: 'Memory', network: 'Network', disks: 'Disks', gpu: 'Graphics card' };
type Chip = keyof typeof CHIPS;

/** The parts of memory, the largest on top, and everything else last. */
const LAYERS = ['layer1', 'layer2', 'layer3', 'layer4', 'layer5'];
const layerColors = (names: string[]) => [...names.map((_, i) => `var(--${LAYERS[i]})`), 'var(--layer-rest)'];

// Each moment of the last minute is added up once, however often the graph is drawn.
const added = new WeakMap<Process[], Program[]>();
function programsOf(processes: Process[]): Program[] {
  let programs = added.get(processes);
  if (!programs) added.set(processes, (programs = programsFrom(processes)));
  return programs;
}

const physicalOf = (live: Live) => live.networks.filter((one) => one.physical);
const gpuOf = (live: Live) => live.gpus.find((one) => !one.asleep) ?? live.gpus[0];
const fullestFirst = (live: Live) => [...live.disks].sort((a, b) => percent(b.used, b.total) - percent(a.used, a.total));
const largestOf = (live: Live) => slices(programsOf(live.processes), 'memory', 5, live.memory?.used ?? 0);
const speeds = (live: Live, chip: 'network' | 'disks'): [number, number] =>
  chip === 'network'
    ? [sum(physicalOf(live), (one) => one.downRate), sum(physicalOf(live), (one) => one.upRate)]
    : [sum(live.disks, (disk) => disk.readRate), sum(live.disks, (disk) => disk.writeRate)];

/** The scale of a graph in one line: `2 MB/s` and not `2.0 MB/s`. */
const scaleOf = (rate: number) => speed(rate).replace('.0 ', ' ');

function graphOf(chip: Chip, live: Live, recent: Moment[]): GraphData {
  if (chip === 'memory') {
    const names = largestOf(live).slices.map(({ name }) => name);
    const total = live.memory?.total ?? 1;
    return {
      samples: samplesOf(recent, 'processes', (then) =>
        then.memory ? memoryParts(programsOf(then.processes), names, then.memory.used) : null,
      ) as Sample[],
      top: total,
      layers: layerColors(names),
      words: (parts) => [size(sum(parts, (part) => part))],
      scale: [capacity(total), ''],
    };
  }
  if (chip === 'network' || chip === 'disks') {
    const samples = samplesOf(recent, chip === 'network' ? 'networks' : 'disks', (then) => speeds(then, chip)) as Sample[];
    const top = niceTop(Math.max(1024, ...samples.flatMap(({ values }) => values)), 1024);
    const [first, second] = chip === 'network' ? ['down', 'up'] : ['read', 'written'];
    return {
      samples,
      top,
      words: ([a = 0, b = 0]) => [`${speed(a)} ${first}`, `${speed(b)} ${second}`],
      scale: [scaleOf(top), scaleOf(top / 2)],
    };
  }
  const name = gpuOf(live)?.name;
  const dots = curve(recent, chip === 'cpu' ? 'cpu' : 'gpus', (then) =>
    chip === 'cpu' ? then.cpu?.usage : then.gpus.find((one) => one.name === name)?.usage,
  );
  return {
    samples: dots.map(({ time, value }) => ({ time, values: [value] })),
    top: 100,
    words: ([value = 0]) => [share(value)],
    scale: ['100%', '50%'],
  };
}

// ---- The number on the stage and what stands beside it.

const Figure = ({ number, unit, keyed }: { number: string; unit?: string; keyed?: boolean }) => (
  <div className="num">
    <span className="number">{number}</span>
    {unit ? (
      <span className="unit">
        {unit}
        {keyed ? <i className="key" /> : null}
      </span>
    ) : null}
  </div>
);

const Beside = ({ name, figure, after }: { name: string; figure: string; after: string }) => (
  <div className="beside">
    <div className="quiet">{name}</div>
    <div className="on-line">
      <span className="figure">{figure}</span> <span className="quiet">{after}</span>
    </div>
  </div>
);

const Head = ({ name, children, beside }: { name: string; children: ReactNode; beside?: ReactNode }) => (
  <div className="headline">
    <div className="main-figure">
      <h2 className="what">{name}</h2>
      {children}
    </div>
    {beside}
  </div>
);

type Stage = { live: Live; recent: Moment[]; alerts: Alert[]; connection: Connection; online: boolean; now: number };

function CpuHead({ live, recent, connection, online, now }: Stage) {
  const recorded = useAnswer(
    `highest ${midnight(now)}`,
    online,
    async () => {
      const range = { from: midnight(Date.now()), to: Date.now() };
      const found = await connection.history({ range, points: 500, metrics: ['cpu.used_percent'] });
      return found[0]?.points ?? [];
    },
    60_000,
  ).data;
  // The record is behind by up to a minute, so what was just seen counts as well.
  const seen = curve(recent, 'cpu', (then) => then.cpu?.usage);
  const highest =
    recorded && highestToday([...recorded, ...seen.map(({ time, value }) => ({ time, average: value, peak: value }))], now);
  const { cpu } = live;
  return (
    <Head
      name="CPU"
      beside={highest ? <Beside name="Highest today" figure={share(highest.peak)} after={`at ${clock(highest.at)}`} /> : null}
    >
      <Figure number={cpu ? share(cpu.usage) : '–'} />
      <div className="below">
        {!cpu ? null : cpu.load ? (
          <>
            Load{' '}
            {cpu.load.map((load, i) => (
              <span key={i}>{loadText(load)}</span>
            ))}
          </>
        ) : (
          clean(processorName(cpu.model))
        )}
      </div>
    </Head>
  );
}

function MemoryHead({ live }: Stage) {
  const { memory } = live;
  const { slices: largest, others } = largestOf(live);
  const used: Amount = memory ? sizeParts(memory.used) : { number: '–', unit: '' };
  const colors = layerColors(largest.map(({ name }) => name));
  const parts = [...largest, { name: 'others', memory: others }];
  return (
    <Head
      name="Memory"
      beside={
        memory && largest.length ? (
          <ul className="legend" aria-label={`Memory by program, ${used.unit}`}>
            {parts.map((part, i) => (
              <li key={part.name}>
                <i style={{ background: colors[i] }} />
                <span>{clean(part.name)}</span>
                <b>{inUnit(part.memory, used.unit)}</b>
              </li>
            ))}
          </ul>
        ) : null
      }
    >
      <Figure number={used.number} unit={used.unit} />
      {memory ? (
        <div className="below">
          {share(percent(memory.used, memory.total))} of {capacity(memory.total)}
          {memory.swapTotal > 0 ? <span>Swap {partOf(memory.swapUsed, memory.swapTotal)}</span> : null}
        </div>
      ) : null}
    </Head>
  );
}

function SpeedHead(stage: Stage & { chip: 'network' | 'disks' }) {
  const { live, connection, online, now, chip } = stage;
  const today = useAnswer(
    `usage ${chip} ${midnight(now)}`,
    online && chip === 'network',
    () => connection.usage({ from: midnight(Date.now()), to: Date.now() }),
    5 * 60_000,
  ).data;
  const [first, second] = speeds(live, chip);
  const [a, b] = chip === 'network' ? ['down', 'up'] : ['read', 'written'];
  const main = speedParts(first);
  const beside = chip === 'disks' ? <DiskLegend {...stage} /> : today?.length ? <Today total={today} /> : null;
  return (
    <Head name={CHIPS[chip]} beside={beside}>
      <Figure number={main.number} unit={`${main.unit} ${a}`} keyed />
      <div className="below">
        {speed(second)} {b}
        <i className="key second" />
      </div>
    </Head>
  );
}

function Today({ total }: { total: { downBytes: number; upBytes: number }[] }) {
  const { number, unit } = sizeParts(sum(total, (app) => app.downBytes + app.upBytes));
  return <Beside name="Today" figure={number} after={unit} />;
}

/** How full each disk is, which belongs to the Disks chip. */
function DiskLegend({ live, alerts }: Stage) {
  const fullest = fullestFirst(live);
  // With more than four, the three fullest and how many there are besides them.
  const shown = fullest.length > 4 ? fullest.slice(0, 3) : fullest;
  return (
    <ul className="legend names" aria-label="How full the disks are">
      {shown.map(({ mount, used, total }) => (
        <li key={mount}>
          <span>{clean(mount)}</span>
          <Sign of={alerts.find((alert) => alert.subject === mount)} />
          <b>{share(percent(used, total))}</b>
        </li>
      ))}
      {fullest.length > shown.length ? (
        <li>
          <span>{fullest.length - shown.length} more</span>
        </li>
      ) : null}
    </ul>
  );
}

const Sign = ({ of }: { of: Alert | undefined }) =>
  of && of.severity !== 'info' ? (
    <span className={`warn ${of.severity}`} role="img" aria-label={of.severity}>
      <Icon name={of.severity} size={16} />
    </span>
  ) : null;

function GpuHead({ live }: Stage) {
  const gpu = gpuOf(live);
  if (!gpu) return null;
  if (gpu.asleep) {
    return (
      <Head name="Graphics card">
        <div className="state">
          <Icon name="asleep" size={24} />
          <span>Asleep</span>
        </div>
      </Head>
    );
  }
  const [figure = '', ...after] =
    gpu.memoryUsed === null ? [] : (gpu.memoryTotal === null ? size(gpu.memoryUsed) : partOf(gpu.memoryUsed, gpu.memoryTotal)).split(' ');
  return (
    <Head name="Graphics card" beside={figure ? <Beside name="Memory" figure={figure} after={after.join(' ')} /> : null}>
      <Figure number={gpu.usage === null ? '–' : share(gpu.usage)} />
      <div className="below">
        {[gpu.celsius !== null && heat(gpu.celsius, 'C'), gpu.watts !== null && power(gpu.watts)].filter(Boolean).join(', ') ||
          clean(gpu.name)}
      </div>
    </Head>
  );
}

function Headline({ chip, ...stage }: Stage & { chip: Chip }) {
  if (chip === 'cpu') return <CpuHead {...stage} />;
  if (chip === 'memory') return <MemoryHead {...stage} />;
  if (chip === 'gpu') return <GpuHead {...stage} />;
  return <SpeedHead key={chip} {...stage} chip={chip} />;
}

// ---- Rows of the measurements, the one on the stage left out.

type Measure = { chip?: Chip; icon: IconName; title: string; second?: string; value: ReactNode };

const value = (number: string, unit?: string, sign?: ReactNode) => (
  <>
    {sign}
    <b>{number}</b>
    {unit ? <span className="quiet">{unit}</span> : null}
  </>
);

function measuresOf(live: Live, alerts: Alert[], energyToday: number | null | undefined): Measure[] {
  const { cpu, memory, disks, temperatures, batteries } = live;
  const physical = physicalOf(live);
  const [down, up] = speeds(live, 'network');
  const full = fullestFirst(live)[0];
  const gpu = gpuOf(live);
  const sensor = nearestToLimit(temperatures, [])[0];
  const battery = batteries[0];
  const drawn = watts(live);
  const rows: (Measure | false | null | undefined)[] = [
    cpu && {
      chip: 'cpu',
      icon: 'processor',
      title: 'CPU',
      second: cpu.load ? `Load ${cpu.load.map(loadText).join(', ')}` : clean(processorName(cpu.model)),
      value: value(share(cpu.usage)),
    },
    memory && {
      chip: 'memory',
      icon: 'memory',
      title: 'Memory',
      second: `${share(percent(memory.used, memory.total))} of ${capacity(memory.total)}`,
      value: value(size(memory.used)),
    },
    physical.length > 0 && {
      chip: 'network',
      icon: 'network',
      title: 'Network',
      second: [`${speed(up)} up`, physical.length === 1 && clean(physical[0]!.name)].filter(Boolean).join(', '),
      value: value(speed(down), 'down'),
    },
    full && {
      chip: 'disks',
      icon: 'disk',
      title: 'Disks',
      second:
        disks.length > 4
          ? `${clean(full.mount)}, fullest of ${disks.length} disks`
          : `${partOf(full.used, full.total)} on ${clean(full.mount)}`,
      value: value(share(percent(full.used, full.total)), undefined, <Sign of={alerts.find((alert) => alert.subject === full.mount)} />),
    },
    gpu && {
      chip: 'gpu',
      icon: 'graphics',
      title: 'Graphics card',
      second: gpu.asleep
        ? undefined
        : [
            gpu.memoryUsed !== null && gpu.memoryTotal !== null && partOf(gpu.memoryUsed, gpu.memoryTotal),
            gpu.celsius !== null && heat(gpu.celsius, 'C'),
            gpu.watts !== null && power(gpu.watts),
          ]
            .filter(Boolean)
            .join(', '),
      value: value(gpu.asleep ? 'Asleep' : gpu.usage === null ? '–' : share(gpu.usage)),
    },
    sensor && {
      icon: 'heat',
      title: 'Heat',
      second: [clean(sensor.label), sensor.critical !== null && `limit ${heat(sensor.critical, 'C')}`].filter(Boolean).join(', '),
      value: value(heat(sensor.celsius, 'C')),
    },
    drawn !== null && {
      icon: 'power',
      title: 'Power',
      second: typeof energyToday === 'number' ? `${energy(energyToday)} today` : undefined,
      value: value(power(drawn)),
    },
    battery && {
      icon: battery.state === 'charging' ? 'charging' : 'battery',
      title: 'Battery',
      second: batteryWords(battery),
      value: value(share(battery.percent)),
    },
  ];
  return rows.filter((row) => !!row);
}

function Measures({ rows, choose }: { rows: Measure[]; choose?: (chip: Chip) => void }) {
  return (
    <div className="measure-list">
      {rows.map(({ chip, icon, title, second, value }) => {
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
        return chip && choose ? (
          <button key={title} className="measure" title={`Show ${title} above`} onClick={() => choose(chip)}>
            {inside}
          </button>
        ) : (
          <div key={title} className="measure">
            {inside}
          </div>
        );
      })}
    </div>
  );
}

// ---- The screen.

type Props = { machine: Machine; isListOpen: boolean; openList: (() => void) | null };

export function MachineScreen({ machine, isListOpen, openList }: Props) {
  useTitle(clean(machine.name));
  const { connection, state } = useMachine(machine.id, NEEDS);
  const { live, recent, alerts } = state;
  const online = state.status === 'online';
  const trouble = troubleOf(state);
  const now = useNow(10_000);
  const [chosen, setChosen] = useState<Chip>('cpu');
  const headline = useRef<HTMLDivElement>(null);

  const status = useStatus(connection, online);
  const alert = worst(alerts);
  const rules = useAnswer(`rules ${state.edits}`, online && !!alert, () => connection.rules()).data;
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
  ).data;

  const has: Record<Chip, boolean> = {
    cpu: true,
    memory: true,
    network: physicalOf(live).length > 0,
    disks: live.disks.length > 0,
    gpu: live.gpus.length > 0,
  };
  const chip = has[chosen] ? chosen : 'cpu';
  const name = clean(machine.name);
  const hasValues = live.memory !== null;
  const at = live.time ? clock(live.time) : '';
  /** The page has nothing to say but why. While it connects again, the last values stay, greyed. */
  const isGone = !!trouble && (trouble !== 'connecting' || !hasValues);
  const isOld = !!trouble;
  const rows = measuresOf(live, alerts, energyToday);
  const programs = programsOf(live.processes);
  const stage = { live, recent, alerts, connection, online, now };

  const table = (title: string) => <Programs programs={programs} processes={live.processes.length} title={title} />;

  return (
    <div className={`machine ${isOld ? 'is-old' : ''}`}>
      <div className="m-head">
        <Link to="/" className="icon-button back" aria-label="All machines">
          <Icon name="back" />
        </Link>
        <h1>
          {openList ? (
            <>
              <span className="plain">{name}</span>
              <button className="switch" aria-expanded={isListOpen} aria-controls="side" onClick={openList}>
                {name}
                <Icon name="unfold" size={18} />
              </button>
            </>
          ) : (
            name
          )}
        </h1>
        {status ? <SystemLine system={clean(status.system)} kernel={status.kernel && clean(status.kernel)} /> : null}
        {trouble ? (
          <span className="status quiet" role="status">
            {trouble === 'connecting' ? null : <Icon name="offline" size={16} />}
            {TROUBLE[trouble].short}
            {trouble !== 'connecting' && at ? `, seen ${at}` : ''}
          </span>
        ) : (
          <>
            <span className="uptime quiet">Up {uptime(live.uptimeSecs)}</span>
            <span className="status">
              <i className="live-dot" />
              Live
            </span>
          </>
        )}
      </div>

      {isGone ? (
        <>
          <div className="gone-head">
            <div className="state">
              {trouble === 'connecting' ? null : <Icon name="offline" size={24} />}
              <span>{TROUBLE[trouble].title}</span>
            </div>
            <p className="quiet">
              <Words text={TROUBLE[trouble].help} />
            </p>
            {trouble === 'failed' ? (
              <button className="button" onClick={() => connection.start()}>
                Try again
              </button>
            ) : null}
          </div>
          {hasValues ? (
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
          ) : (
            <div className="sheet" />
          )}
        </>
      ) : (
        <>
          {alert && online ? (
            <p className={`alert-line ${alert.severity}`} role="status">
              <Icon name={alert.severity} />
              <span>{saidOf(cleanText(presentText(alert, rules?.find((rule) => rule.settings.name === alert.rule), live, 'C'), 200)).line}</span>
              <span className="since quiet">{since(alert.since, now)}</span>
            </p>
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
      )}
    </div>
  );
}
