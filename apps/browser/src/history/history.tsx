// What the machine did and who did it: its graphs below each other with one line through all of
// them, what used the most, what happened and the highest values.
import { clean, cleanText } from '@pocketop/client/check.ts';
import { allPower, POWER } from '@pocketop/client/energy.ts';
import { gaps } from '@pocketop/client/events.ts';
import { count, cpuHours, heat, period, periodMs, power, share, speed, when } from '@pocketop/client/format.ts';
import { sum } from '@pocketop/client/live.ts';
import { curvesOf, HISTORY_METRICS } from '@pocketop/client/past.ts';
import { busiestMoments } from '@pocketop/client/range.ts';
import { usualStep } from '@pocketop/client/series.ts';
import type { Event, Recording, Series, TimeRange } from '@pocketop/protocol';
import { Link, useNavigate } from '@tanstack/react-router';
import { useState } from 'react';

import { useScreen } from '../context.ts';
import { RANGES, type Range } from '../graph.ts';
import { ProgramMark } from '../parts.tsx';
import { GraphGroup, type Line, type Mark, RecordedGraph } from '../parts/graph.tsx';
import { Section } from '../parts/page.tsx';
import { LinkItem } from '../parts/rows.tsx';
import { Answer, Command, NotAllowed, Nothing, useMay } from '../parts/states.tsx';
import { say } from '../parts/toast.tsx';
import { useScale } from '../prefs.ts';
import { type Asked, useAnswer, useAsk, useStatus } from '../use.ts';
import { folded, peaksOf } from './logic.ts';
import { EventRow, lastLook, MOST_EVENTS, Peaks, percentOf, spanOf, TimeBar, useLook } from './shared.tsx';
import './history.css';

const SHOWN: Range[] = ['1h', '24h', '7d', '30d', '1y'];
const HOUR = 3_600_000;
/** More marks than this on a graph say nothing, so then only warnings have one. */
const MOST_MARKS = 40;

export default function History() {
  const { machine, connection, state, online, now } = useScreen();
  const { range, end, set } = useLook(SHOWN, '24h');
  lastLook.set(machine.id, { range, end: end ?? undefined });
  const knows = !state.tooOldFor.includes('recording');
  const recording = useAnswer(knows ? 'recording' : '', online && knows, () => connection.recording(), 0, connection);
  const status = useStatus(connection, online);
  const every = end === null ? RANGES[range].every : 0;
  const key = `${range} ${end ?? 'now'}`;
  const past = useAsk(
    `past ${key}`,
    async () => {
      const span = spanOf(range, end);
      const metrics = [...HISTORY_METRICS, ...POWER];
      return { range: span, series: await connection.history({ range: span, points: RANGES[range].points, metrics }) };
    },
    { every },
  );
  const events = useAsk(`events ${key}`, () => connection.events(spanOf(range, end), MOST_EVENTS), { every });

  // An older agent only says it when it is asked for values.
  const isOff = recording.data ? !recording.data.values.history : /history is turned off/i.test(past.failed ?? '');
  if (isOff) {
    return (
      <Off
        recording={recording.data ?? null}
        onTurnedOn={() => {
          recording.reload();
          past.reload();
        }}
      />
    );
  }

  const oldest = status?.oldest ?? null;
  // An agent that has recorded nothing at all has no oldest record.
  const young = status !== undefined && (oldest === null || now - oldest < 2 * HOUR);

  return (
    <div className="history">
      <div className="page history-main">
        <TimeBar ranges={SHOWN} range={range} end={end} oldest={oldest} onChange={set} />
        <Answer of={past} height={620}>
          {(data) => <Graphs range={data.range} series={data.series} events={events.data ?? []} young={young} oldest={oldest} />}
        </Answer>
        <Recorded recording={recording.data ?? null} range={range} />
      </div>
      <div className="sheet page history-side">
        {young ? null : <UsedMost range={range} end={end} />}
        <Happened of={events} range={range} end={end} keptFor={recording.data?.values.keepEvents ?? '90d'} />
        {past.data && past.data.series.length > 0 ? <Records range={range} end={end} past={past.data} /> : null}
      </div>
    </div>
  );
}

const PAGES = {
  CPU: '/machines/$id/cpu',
  Memory: '/machines/$id/memory',
  Network: '/machines/$id/network',
  Disk: '/machines/$id/disks',
  'Graphics card': '/machines/$id/graphics',
  Temperature: '/machines/$id/heat',
  Power: '/machines/$id/power',
  Battery: '/machines/$id/battery',
} as const;

function Graphs({
  range,
  series,
  events,
  young,
  oldest,
}: {
  range: TimeRange;
  series: Series[];
  events: Event[];
  young: boolean;
  oldest: number | null;
}) {
  const scale = useScale();
  const { machine } = useScreen();
  const navigate = useNavigate();
  const curves = curvesOf(series);
  const watts = allPower(series);
  if (curves.cpu.length === 0) {
    return <Nothing>{young ? 'Nothing recorded yet. Recording started a moment ago.' : 'Nothing was recorded in this time.'}</Nothing>;
  }
  const breaks = gaps(events, curves.cpu);
  // Gaps show as gaps, not as events.
  const happened = events.filter((event) => event.kind !== 'agent');
  const marks: Mark[] = (happened.length > MOST_MARKS ? happened.filter((event) => event.severity !== 'info') : happened).map(
    ({ time, severity, message }) => ({ time, severity, text: cleanText(message, 120) }),
  );
  const hottest = Math.max(100, ...curves.heat.map((point) => Math.ceil(point.average / 10) * 10));
  const graphs: [keyof typeof PAGES, Line[], Partial<Parameters<typeof RecordedGraph>[0]> & { format: (value: number) => string }][] = [
    ['CPU', [{ points: curves.cpu }], { format: share, top: 100, height: 180, marks }],
    ['Memory', [{ points: curves.memory }], { format: share, top: 100 }],
    ['Network', [{ name: 'Down', points: curves.received }, { name: 'Up', points: curves.sent }], { format: speed, base: 1024 }],
    ['Disk', [{ name: 'Read', points: curves.read }, { name: 'Written', points: curves.written }], { format: speed, base: 1024 }],
    ['Graphics card', [{ points: curves.graphics }], { format: share, top: 100 }],
    ['Temperature', [{ points: curves.heat }], { format: (value) => heat(value, scale), top: hottest }],
    ['Power', [{ points: watts }], { format: (value) => power(value) }],
    ['Battery', [{ points: curves.battery }], { format: share, top: 100 }],
  ];
  const step = usualStep(curves.cpu.map((point) => point.time));

  return (
    <>
      {oldest !== null && oldest > range.from + step ? <p className="quiet history-note">Recorded since {when(oldest, Date.now())}.</p> : null}
      {events.length >= MOST_EVENTS ? <p className="quiet history-note">Events are marked from {when(events.at(-1)!.time, Date.now())} on.</p> : null}
      <GraphGroup
        range={range}
        onPick={(time) => void navigate({ to: '/machines/$id/history/at/$time', params: { id: machine.id, time: String(Math.round(time)) } })}
      >
        {graphs
          .filter(([, lines]) => lines[0]!.points.length > 0)
          .map(([name, lines, options]) => (
            <RecordedGraph
              key={name}
              height={120}
              {...options}
              name={name}
              title={
                <Link to={PAGES[name]} params={{ id: machine.id }} className="history-title">
                  {name}
                </Link>
              }
              lines={lines}
              gaps={breaks}
            />
          ))}
      </GraphGroup>
    </>
  );
}

/** How often it is read, and what older values are made of. */
function Recorded({ recording, range }: { recording: Recording | null; range: Range }) {
  const { machine } = useScreen();
  if (!recording) return null;
  const { everySystem, everyProcesses, keepRaw, keepMinute } = recording.values;
  const says =
    range === '1h' || range === '24h'
      ? `Recorded every ${period(everySystem)}, processes every ${period(everyProcesses)}.`
      : range === '7d'
        ? `Older than ${period(keepRaw)}: averages of one minute.`
        : `Older than ${period(keepMinute)}: averages of 15 minutes.`;
  return (
    <p className="quiet history-note">
      {says}{' '}
      <Link to="/machines/$id/settings/recording" params={{ id: machine.id }} className="history-link">
        What it records
      </Link>
    </p>
  );
}

function UsedMost({ range, end }: { range: Range; end: number | null }) {
  const { machine, connection } = useScreen();
  const used = useAsk(`most ${range} ${end ?? 'now'}`, () => connection.usage(spanOf(range, end)), {
    every: end === null ? Math.max(60_000, RANGES[range].every) : 0,
  });
  return (
    <Section title="What used the most" aside={<span className="quiet">CPU time</span>}>
      <Answer of={used}>
        {(totals) => {
          const apps = totals.filter((app) => app.cpuMs > 0).sort((a, b) => b.cpuMs - a.cpuMs);
          const all = sum(apps, (app) => app.cpuMs);
          return apps.length === 0 ? (
            <Nothing>Nothing was recorded in this time.</Nothing>
          ) : (
            <ul className="items">
              {apps.slice(0, 5).map((app) => (
                <li key={app.name}>
                  <LinkItem
                    to="/machines/$id/running/app/$name"
                    params={{ id: machine.id, name: app.name }}
                    mark={<ProgramMark name={app.name} inside={null} />}
                    name={clean(app.name)}
                    second={`${percentOf(app.cpuMs, all)} of all CPU time`}
                    value={<b>{cpuHours(app.cpuMs)}</b>}
                  />
                </li>
              ))}
            </ul>
          );
        }}
      </Answer>
      <Link
        to="/machines/$id/history/usage"
        params={{ id: machine.id }}
        search={{ range, end: end ?? undefined }}
        className="button history-more"
      >
        Memory, disk, data, users, addresses
      </Link>
    </Section>
  );
}

function Happened({ of, range, end, keptFor }: { of: Asked<Event[]>; range: Range; end: number | null; keptFor: string }) {
  const { machine, now } = useScreen();
  const to = end ?? now;
  const expired = to < now - (periodMs(keptFor) ?? 90 * 86_400_000);
  return (
    <Section
      title="Events"
      aside={
        <Link
          to="/machines/$id/history/events"
          params={{ id: machine.id }}
          search={{ range, end: end ?? undefined }}
          className="history-link"
        >
          {of.data?.length && of.data.length < MOST_EVENTS ? `All ${count(of.data.length)}` : 'All'}
        </Link>
      }
    >
      <Answer of={of}>
        {(events) =>
          events.length === 0 ? (
            <Nothing>{expired ? `No alert. Other events are kept for ${period(keptFor)}.` : 'Nothing happened in this time.'}</Nothing>
          ) : (
            <ul className="items">
              {folded(events).slice(0, 5).map((event, i) => (
                <li key={`${event.time} ${i}`}>
                  <EventRow event={event} time={when(event.time, now)} isBelow />
                </li>
              ))}
            </ul>
          )
        }
      </Answer>
    </Section>
  );
}

/** Which of the peaks is named here, the higher one of each pair. */
const NAMES = { cpu: 'CPU', received: 'Received', sent: 'Sent', read: 'Read', written: 'Written', graphics: 'Graphics card' };

function Records({ range, end, past }: { range: Range; end: number | null; past: { range: TimeRange; series: Series[] } }) {
  const scale = useScale();
  const { machine } = useScreen();
  const curves = curvesOf(past.series);
  const shown = busiestMoments(curves).map(({ what }) => NAMES[what]);
  const step = usualStep(curves.cpu.map((point) => point.time)) || RANGES[range].span / RANGES[range].points;
  return (
    <Section
      title="Records"
      aside={
        <Link
          to="/machines/$id/history/records"
          params={{ id: machine.id }}
          search={{ range, end: end ?? undefined }}
          className="history-link"
        >
          All
        </Link>
      }
    >
      <Peaks peaks={peaksOf(curves, [], scale).filter((peak) => shown.includes(peak.name))} range={past.range} step={step} />
    </Section>
  );
}

const LINE = 'enabled = true';

/** Nothing is recorded. Turns it on when this browser may, and otherwise says where. */
function Off({ recording, onTurnedOn }: { recording: Recording | null; onTurnedOn: () => void }) {
  const { machine, connection, online } = useScreen();
  const may = useMay('settings');
  const [working, setWorking] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const inFile = recording?.inFile.some((name) => /^history$/i.test(name)) ?? false;

  async function turnOn() {
    if (working || !online) return;
    setWorking(true);
    setProblem(null);
    try {
      // The values of now, so that nothing else changes.
      const { values } = await connection.recording();
      await connection.setRecording(values, { ...values, history: true });
      say('History is on');
      onTurnedOn();
    } catch (error) {
      setProblem(cleanText(error instanceof Error ? error.message : String(error), 300));
    } finally {
      setWorking(false);
    }
  }

  return (
    <div className="sheet page">
      <div className="note">
        <h2>History is off</h2>
        <p className="quiet">Nothing is recorded. What was recorded before is kept.</p>
        {may && recording && !inFile ? (
          <button type="button" className="button primary" aria-disabled={working || !online} onClick={turnOn}>
            {working ? 'Turning it on…' : 'Turn it on'}
          </button>
        ) : (
          <>
            {recording && !inFile ? <NotAllowed right="settings" /> : null}
            <p className="quiet">To turn it on in the config file of the machine, set this under [history]:</p>
            <Command text={LINE} />
          </>
        )}
        {problem ? (
          <p className="quiet" role="alert">
            {problem}
          </p>
        ) : null}
        {recording ? (
          <Link to="/machines/$id/settings/recording" params={{ id: machine.id }} className="history-link">
            What it records
          </Link>
        ) : null}
      </div>
    </div>
  );
}
