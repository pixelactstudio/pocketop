// The highest values of a stretch of time and who caused them, what stands out among its days, and
// how long the machine keeps all of this.
import { allPower, POWER } from '@pocketop/client/energy.ts';
import { inSteps } from '@pocketop/client/fired.ts';
import { date, dates, dateAndYear, energy, heat, midnight, period, plural, share, size } from '@pocketop/client/format.ts';
import { curvesOf, HISTORY_METRICS } from '@pocketop/client/past.ts';
import { averageOf, type Day, daysOf, factsOf, YEAR_STEP } from '@pocketop/client/range.ts';
import { combine, usualStep } from '@pocketop/client/series.ts';
import type { Metric } from '@pocketop/protocol';
import { Link, useNavigate } from '@tanstack/react-router';

import { useScreen } from '../context.ts';
import { RANGES, type Range } from '../graph.ts';
import { Chips } from '../parts/controls.tsx';
import { RecordedGraph } from '../parts/graph.tsx';
import { PageHead, Section } from '../parts/page.tsx';
import { Facts, LinkItem } from '../parts/rows.tsx';
import { Answer, Nothing } from '../parts/states.tsx';
import { type Scale, useScale } from '../prefs.ts';
import { useAnswer, useAsk, useStatus } from '../use.ts';
import { peaksOf } from './logic.ts';
import { Peaks, spanOf, TimeBar, useLook } from './shared.tsx';
import './history.css';

const SHOWN: Range[] = ['24h', '7d', '30d', '1y'];
const DAY = 86_400_000;

type Kind = { metrics: Metric[]; how: 'average' | 'sum'; words: (value: number) => string };

/** What the days can show. Watts added up over time are joules. */
const kindsOf = (scale: Scale) =>
  ({
    CPU: { metrics: ['cpu.used_percent'], how: 'average', words: share },
    Memory: { metrics: ['memory.used_percent'], how: 'average', words: share },
    Data: { metrics: ['network.down_rate', 'network.up_rate'], how: 'sum', words: size },
    Power: { metrics: ['cpu.watts', 'gpu.watts'], how: 'sum', words: (joules) => energy(joules / 3.6e6) },
    Temperature: { metrics: ['temperature.celsius'], how: 'average', words: (value) => heat(value, scale) },
  }) satisfies Record<string, Kind>;
type Shown = keyof ReturnType<typeof kindsOf>;

const SAYS: Record<Shown, string> = {
  CPU: 'CPU, average of each day',
  Memory: 'Memory, average of each day',
  Data: 'Data of each day',
  Power: 'Energy of each day',
  Temperature: 'Hottest sensor, average of each day',
};

export default function Records() {
  const scale = useScale();
  const { connection } = useScreen();
  const { range, end, set } = useLook(SHOWN, '7d');
  const past = useAsk(
    `records ${range} ${end ?? 'now'}`,
    async () => {
      const span = spanOf(range, end);
      const metrics = [...HISTORY_METRICS, ...POWER];
      return { range: span, series: await connection.history({ range: span, points: RANGES[range].points, metrics }) };
    },
    { every: end === null ? Math.max(60_000, RANGES[range].every) : 0 },
  );

  return (
    <div className="sheet page">
      <PageHead title="Records" />
      <TimeBar ranges={SHOWN} range={range} end={end} onChange={set} />
      <div className="history-two even">
        <Section title="Highest values">
          <Answer of={past} rows={6}>
            {(data) => {
              const curves = curvesOf(data.series);
              const step = usualStep(curves.cpu.map((point) => point.time)) || RANGES[range].span / RANGES[range].points;
              return <Peaks peaks={peaksOf(curves, allPower(data.series), scale)} range={data.range} step={step} />;
            }}
          </Answer>
        </Section>
        <div className="history-stack">
          {range === '24h' ? null : <Days range={range} end={end} />}
          <Kept />
        </div>
      </div>
    </div>
  );
}

/** One value for each day: the busiest and the quietest one, and the times without records. */
function Days({ range, end }: { range: Range; end: number | null }) {
  const { machine, connection, online, now } = useScreen();
  const { show, set } = useLook(SHOWN, '7d');
  const navigate = useNavigate();
  const kinds = kindsOf(useScale());
  const shown: Shown = show && show in kinds ? (show as Shown) : 'CPU';
  const kind: Kind = kinds[shown];
  // A year in the steps of the app is nine questions.
  const step = range === '1y' ? YEAR_STEP : RANGES['1h'].span / 2;
  const key = `days ${shown} ${range} ${end ?? 'now'}`;
  const days = useAnswer(
    key,
    online,
    async () => {
      const span = spanOf(range, end);
      // One day more than is shown: the facts leave out the first day, which is often not whole.
      const asked = { from: midnight(span.from, -1), to: span.to };
      const series = await inSteps((query) => connection.history(query), kind.metrics, asked, step);
      return { range: span, days: daysOf(combine(series, shown === 'Temperature' ? 'max' : 'sum'), asked, kind.how, step) };
    },
    end === null ? 30 * 60_000 : 0,
    connection,
  );
  /** The history of the 24 hours of a day. */
  const dayOf = (time: number) => {
    const next = midnight(time, 1);
    return {
      to: '/machines/$id/history',
      params: { id: machine.id },
      search: { range: '24h', end: next < now ? next : undefined },
    } as const;
  };

  return (
    <Section title="Days">
      <Chips label="What the days show" options={{ CPU: 'CPU', Memory: 'Memory', Data: 'Data', Power: 'Power', Temperature: 'Temperature' }} value={shown} onChange={(next) => set({ show: next })} />
      <Answer of={days} height={300}>
        {({ range: span, days: all }) => {
          const found = all.slice(1);
          const known = found.filter((one): one is Day & { value: number } => one.value !== null);
          if (known.length === 0) return <Nothing>{shown === 'Power' ? 'Not measured in this time.' : 'Nothing was recorded in this time.'}</Nothing>;
          const { busiest, quietest, off } = factsOf(all, now);
          const points = known.map(({ time, value }) => ({ time: time + DAY / 2, average: value, peak: value }));
          const average = averageOf(found)!;
          const fact = (name: string, one: Day | null) =>
            one && one.value !== null ? <LinkItem {...dayOf(one.time)} name={name} second={date(one.time)} value={<b>{kind.words(one.value)}</b>} /> : null;
          return (
            <>
              <RecordedGraph
                name={SAYS[shown]}
                title={SAYS[shown]}
                kind={range === '1y' ? 'lines' : 'bars'}
                lasting={DAY}
                range={{ from: midnight(span.from), to: midnight(span.to, 1) }}
                lines={[{ points: range === '1y' ? points : known.map(({ time, value }) => ({ time, average: value, peak: value })) }]}
                format={kind.words}
                base={shown === 'Data' ? 1024 : 10}
                height={160}
                onPick={(time) => void navigate(dayOf(time))}
              />
              <ul className="items">
                <li>{fact('Busiest day', busiest)}</li>
                <li>{fact('Quietest day', quietest)}</li>
                {off[0] ? (
                  <li>
                    <LinkItem
                      {...dayOf(off[0].from)}
                      name="Without records"
                      second={`${dates(off[0].from, off[0].to)}${off.length > 1 ? ` and ${plural(off.length - 1, 'other time')}` : ''}`}
                    />
                  </li>
                ) : null}
              </ul>
              <Facts rows={[['Average of a day', kind.words(average)]]} />
            </>
          );
        }}
      </Answer>
    </Section>
  );
}

/** How far the records go back, and how long they stay. */
function Kept() {
  const { machine, connection, online, state } = useScreen();
  const status = useStatus(connection, online);
  const knows = !state.tooOldFor.includes('recording');
  const recording = useAnswer(knows ? 'recording' : '', online && knows, () => connection.recording(), 0, connection);
  const values = recording.data?.values;
  return (
    <Section title="What is kept">
      <Facts
        rows={[
          ['Goes back to', status?.oldest ? dateAndYear(status.oldest) : null],
          ['Values are read every', values && period(values.everySystem)],
          ['Processes are read every', values && period(values.everyProcesses)],
          ['Single values stay', values && period(values.keepRaw)],
          ['Averages of a minute stay', values && period(values.keepMinute)],
          ['Averages of 15 minutes stay', values && period(values.keepQuarterHour)],
          ['Events stay', values && period(values.keepEvents)],
        ]}
      />
      <Link to="/machines/$id/settings/recording" params={{ id: machine.id }} className="button history-more">
        What it records
      </Link>
    </Section>
  );
}
