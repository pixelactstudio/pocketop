// The head of the stage for each measurement: on the overview, and on the page of the measurement.
import { clean } from '@pocketop/client/check.ts';
import type { Connection } from '@pocketop/client/connection.ts';
import { capacity, clock, heat, midnight, partOf, power, share, size, sizeParts, speed, speedParts, type Amount } from '@pocketop/client/format.ts';
import { curve, percent, sum, type Live, type Moment } from '@pocketop/client/live.ts';
import { inUnit, loadText, processorName } from '@pocketop/client/measures.ts';
import { highestToday } from '@pocketop/client/range.ts';
import { diskSensor, graphicsLimit, nearLimit, processorSensor } from '@pocketop/client/sensors.ts';
import type { Alert } from '@pocketop/protocol';

import { Icon } from '../parts.tsx';
import { useScale } from '../prefs.ts';
import { useAnswer } from '../use.ts';
import { worstAbout } from '../words.ts';
import { CHIPS, type Chip, fullestFirst, gpuOf, largestOf, layerColors, speeds } from './live-data.ts';
import { Beside, Figure, Head } from './stage.tsx';

export type Stage = { live: Live; recent: Moment[]; alerts: Alert[]; connection: Connection; online: boolean; now: number };

/** A temperature below a large number, amber when it comes close to its limit. */
function Degrees({ of, limit, after = '' }: { of: number; limit: number | null; after?: string }) {
  const scale = useScale();
  const near = nearLimit(of, limit);
  return (
    <span className={near} title={limit === null ? undefined : `Its limit is ${heat(limit, scale)}`}>
      {heat(of, scale)}
      {after}
      {near ? <span className="sr">, close to its limit</span> : null}
    </span>
  );
}

export function CpuHead({ live, recent, connection, online, now }: Stage) {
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
  const hot = processorSensor(live.temperatures);
  return (
    <Head
      name="CPU"
      beside={highest ? <Beside name="Highest today" figure={share(highest.peak)} after={`at ${clock(highest.at)}`} /> : null}
    >
      <Figure number={cpu ? share(cpu.usage) : '–'} />
      <div className="below">
        {hot ? <Degrees of={hot.celsius} limit={hot.critical} /> : null}
        {!cpu ? null : cpu.load ? (
          <span title={`Load of the last 1, 5 and 15 minutes: ${cpu.load.map(loadText).join(', ')}`}>
            Load {loadText(cpu.load[0])} of {cpu.cores.length}
          </span>
        ) : (
          clean(processorName(cpu.model))
        )}
      </div>
    </Head>
  );
}

export function MemoryHead({ live }: Stage) {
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

export function SpeedHead(stage: Stage & { chip: 'network' | 'disks' }) {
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
  const warm = chip === 'disks' ? diskSensor(live.temperatures) : null;
  const beside = chip === 'disks' ? <DiskLegend {...stage} /> : today?.length ? <Today total={today} /> : null;
  return (
    <Head name={CHIPS[chip]} beside={beside}>
      <Figure number={main.number} unit={`${main.unit} ${a}`} keyed />
      <div className="below">
        <span>
          {speed(second)} {b} <i className="key second" />
        </span>
        {warm ? <Degrees of={warm.celsius} limit={warm.critical} after={live.disks.length > 1 ? ', the warmest' : ''} /> : null}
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
          <Sign of={worstAbout(alerts, mount)} />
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

export const Sign = ({ of }: { of: Pick<Alert, 'severity'> | undefined }) =>
  of && of.severity !== 'info' ? (
    <span className={`warn ${of.severity}`} role="img" aria-label={of.severity}>
      <Icon name={of.severity} size={16} />
    </span>
  ) : null;

export function GpuHead({ live }: Stage) {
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
        {gpu.celsius === null ? null : <Degrees of={gpu.celsius} limit={graphicsLimit(live.temperatures)} />}
        {gpu.watts === null ? null : <span>{power(gpu.watts)}</span>}
        {gpu.celsius === null && gpu.watts === null ? clean(gpu.name) : null}
      </div>
    </Head>
  );
}

export function Headline({ chip, ...stage }: Stage & { chip: Chip }) {
  if (chip === 'cpu') return <CpuHead {...stage} />;
  if (chip === 'memory') return <MemoryHead {...stage} />;
  if (chip === 'gpu') return <GpuHead {...stage} />;
  return <SpeedHead key={chip} {...stage} chip={chip} />;
}
