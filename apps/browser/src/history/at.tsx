// The machine at one moment of the past: its values, everything that ran and what happened around
// it, one step earlier and later.
import { clean } from '@pocketop/client/check.ts';
import { allPower, POWER } from '@pocketop/client/energy.ts';
import { gapAt, gaps } from '@pocketop/client/events.ts';
import {
  type Amount,
  clock,
  coresParts,
  count,
  dateAndYear,
  heatParts,
  sizeParts,
  speedParts,
  weekday,
} from '@pocketop/client/format.ts';
import { appName, gapSentence } from '@pocketop/client/measures.ts';
import { asProcesses, curvesOf, HISTORY_METRICS } from '@pocketop/client/past.ts';
import { keyOf, type Row, rowsOfProcesses, whereOf } from '@pocketop/client/running.ts';
import { usualStep } from '@pocketop/client/series.ts';
import type { Point, ProcessesAt } from '@pocketop/protocol';
import { Link, useNavigate, useParams } from '@tanstack/react-router';
import { useState } from 'react';

import { useScreen } from '../context.ts';
import { nearest } from '../graph.ts';
import { ProgramMark } from '../parts.tsx';
import { SearchField } from '../parts/controls.tsx';
import { GraphGroup, RecordedGraph } from '../parts/graph.tsx';
import { PageHead, Section } from '../parts/page.tsx';
import { Fold } from '../parts/rows.tsx';
import { Figures } from '../parts/stage.tsx';
import { Answer, Nothing } from '../parts/states.tsx';
import { type Column, Table } from '../parts/table.tsx';
import { useScale } from '../prefs.ts';
import { useAsk, useWatch } from '../use.ts';
import { EventRow, lastLook } from './shared.tsx';
import './history.css';
import { runningNow } from './logic.ts';

const MINUTE = 60_000;
/** On each side of the moment, for the graphs and the events. */
const AROUND = 30 * MINUTE;
const DAY = 1440 * MINUTE;
/** A row shows nothing for less than this, such as a byte now and then. */
const LEAST_RATE = 1024;

export default function At() {
  const scale = useScale();
  const { machine, connection, now } = useScreen();
  const navigate = useNavigate();
  const time = Number(useParams({ strict: false }).time);
  const isMoment = Number.isFinite(time) && time > 0 && time <= now + MINUTE;
  const back = { to: '/machines/$id/history', params: { id: machine.id }, search: lastLook.get(machine.id) } as const;

  const at = useAsk(`at ${time}`, () => connection.processesAt(time));
  const around = useAsk(`around ${time}`, async () => {
    const range = { from: time - AROUND, to: Math.min(time + AROUND, Date.now()) };
    const metrics = [...HISTORY_METRICS, ...POWER];
    return { range, series: await connection.history({ range, points: 120, metrics }) };
  });
  const events = useAsk(`events around ${time}`, () => connection.events({ from: time - AROUND, to: time + AROUND }, 200));
  // A gap is told when it ends, which can be days after the moment.
  const agent = useAsk(`gaps at ${time}`, () => connection.events({ from: time - AROUND, to: time + 7 * DAY }, 500, ['agent']));

  if (!isMoment) {
    return (
      <div className="sheet page">
        <PageHead title="What ran" back={back} />
        <Nothing>There is no such moment.</Nothing>
      </div>
    );
  }

  const curves = curvesOf(around.data?.series ?? []);
  const watts = allPower(around.data?.series ?? []);
  const step = usualStep(curves.cpu.map((point) => point.time)) || 30_000;
  const breaks = gaps(agent.data ?? [], curves.cpu);
  const gap = gapAt(breaks, time);

  // Each step is one reading of the processes, and out of a gap it is its other side.
  const length = Math.max(30_000, at.data ? at.data.range.to - at.data.range.from : 0);
  const earlier = gap ? gap.from - length : time - length;
  const later = gap ? gap.to + length : time + length;
  const go = (to: number) =>
    void navigate({
      to: '/machines/$id/history/at/$time',
      params: { id: machine.id, time: String(Math.round(to)) },
      replace: true,
      resetScroll: false,
    });

  const valueOf = (points: Point[]) => (gap ? null : (nearest(points, time, step * 1.5)?.average ?? null));
  const figure = (name: string, points: Point[], parts: (value: number) => Amount) => {
    if (points.length === 0) return null;
    const value = valueOf(points);
    const { number, unit } = value === null ? { number: '–', unit: '' } : parts(value);
    return { name, value: number, unit: unit || undefined };
  };
  const percent = (value: number): Amount => ({ number: String(Math.round(value)), unit: '%' });
  const figures = [
    figure('CPU', curves.cpu, percent),
    figure('Memory', curves.memory, percent),
    figure('Received', curves.received, speedParts),
    figure('Sent', curves.sent, speedParts),
    figure('Read', curves.read, speedParts),
    figure('Written', curves.written, speedParts),
    figure('Graphics card', curves.graphics, percent),
    figure('Heat', curves.heat, (value) => heatParts(value, scale)),
    figure('Power', watts, (value) => ({ number: value.toFixed(0), unit: 'W' })),
    figure('Battery', curves.battery, percent),
  ].filter((one) => one !== null);

  return (
    <div className="sheet page history-wrap">
      <PageHead
        title="What ran"
        second={`${weekday(time)} ${dateAndYear(time)} at ${clock(time)}`}
        back={back}
        actions={
          <>
            <button type="button" className="button" onClick={() => go(earlier)}>
              Earlier
            </button>
            <button type="button" className="button" disabled={later > now} onClick={() => go(later)}>
              Later
            </button>
          </>
        }
      />
      {gap ? <Nothing>{`${gapSentence(gap)}, from ${clock(gap.from)} to ${clock(gap.to)}`}</Nothing> : null}
      <Answer of={around} height={260}>
        {(data) => (
          <>
            {figures.length ? <Figures figures={figures} /> : null}
            <GraphGroup range={data.range} moment={time} onPick={go}>
              <RecordedGraph name="CPU" title="CPU" lines={[{ points: curves.cpu }]} format={(v) => `${Math.round(v)}%`} top={100} gaps={breaks} height={100} />
              <RecordedGraph name="Memory" title="Memory" lines={[{ points: curves.memory }]} format={(v) => `${Math.round(v)}%`} top={100} gaps={breaks} height={90} />
            </GraphGroup>
          </>
        )}
      </Answer>
      <div className="history-two">
        <Ran at={at} />
        <Section title="Events around it">
          <Answer of={events}>
            {(found) =>
              found.length === 0 ? (
                <Nothing>Nothing happened within half an hour.</Nothing>
              ) : (
                <Fold items={found} first={8} keyOf={(event) => `${event.time} ${event.kind} ${event.subject} ${event.message}`}>
                  {(event) => <EventRow event={event} time={clock(event.time)} />}
                </Fold>
              )
            }
          </Answer>
        </Section>
      </div>
    </div>
  );
}

const disk = (row: Row) => row.use.readRate + row.use.writeRate;
const network = (row: Row) => (row.use.downRate ?? 0) + (row.use.upRate ?? 0);

const COLUMNS: Column<Row>[] = [
  { id: 'name', name: 'Name', by: (row) => row.name, className: 'c-name' },
  { id: 'cpu', name: 'CPU', by: (row) => row.use.cpu, className: 'c-cpu' },
  { id: 'memory', name: 'Memory', by: (row) => row.use.memory, className: 'c-memory' },
  { id: 'disk', name: 'Disk', by: disk, className: 'c-disk' },
  { id: 'network', name: 'Network', by: network, className: 'c-network' },
];

const Value = ({ of }: { of: Amount | null }) =>
  of ? (
    <>
      <b>{of.number}</b> <span className="quiet">{of.unit}</span>
    </>
  ) : (
    <span className="dash">–</span>
  );

/** Everything that ran at the moment, with what each of them took. */
function Ran({ at }: { at: ReturnType<typeof useAsk<ProcessesAt>> }) {
  const { machine, state } = useScreen();
  const [filter, setFilter] = useState('');
  // Read once: the list says which of them ended since, and does not follow them.
  useWatch({ processes: true });
  const [opened] = useState(state.live.time);
  const [running, setRunning] = useState<ReadonlySet<string> | null>(null);
  const found = running === null ? runningNow(state, opened) : null;
  if (found) setRunning(found);
  const rows = at.data ? rowsOfProcesses(asProcesses(at.data), 'CPU') : [];
  const exact = at.data?.exact ?? true;
  const total = at.data ? (exact ? at.data.processes.length : rows.length) : 0;
  const wanted = filter.trim().toLowerCase();
  const ofWhom = (row: Row) => {
    const first = row.processes[0]!;
    return clean(whereOf(first) ?? first.user);
  };
  const shows = (row: Row) => `${row.name} ${ofWhom(row)}`.toLowerCase().includes(wanted);
  const hasNetwork = rows.some((row) => network(row) > 0);

  return (
    <Section
      title="What ran"
      className="programs history-ran"
      aside={
        at.data ? (
          <>
            <span className="quiet">
              {count(total)} {exact ? (total === 1 ? 'process' : 'processes') : total === 1 ? 'app' : 'apps'}
            </span>
            <SearchField label="Filter programs" value={filter} onChange={setFilter} />
          </>
        ) : null
      }
    >
      <Answer of={at}>
        {() =>
          rows.length === 0 ? (
            <Nothing>Nothing was recorded at this moment.</Nothing>
          ) : (
            <>
              {exact ? null : <p className="quiet history-note">Older than two weeks: averages of 15 minutes, and apps in place of single processes.</p>}
              <Table
                label="What ran"
                noun="programs"
                columns={COLUMNS.filter((column) => column.id !== 'network' || hasNetwork)}
                rows={rows}
                keyOf={(row) => row.key}
                initial={{ by: 'cpu', isDown: true }}
                shows={shows}
              >
                {(row) => {
                  const [first] = row.processes;
                  const { pid, started, name, container, service } = first!;
                  const isRunning = row.processes.some((one) => running?.has(`${one.pid} ${one.started}`));
                  const second = `${ofWhom(row)}${exact && running && !isRunning ? ', ended since' : ''}`;
                  const inner = (
                    <>
                      <ProgramMark name={name} inside={container ?? service} />
                      <span className="words">
                        <span className="title">{clean(name)}</span>
                        <span className="second">{second}</span>
                      </span>
                    </>
                  );
                  return (
                    <tr key={keyOf(first!)}>
                      <th scope="row">
                        {exact && isRunning && row.processes.length === 1 ? (
                          <Link to="/machines/$id/running/process/$pid" params={{ id: machine.id, pid: String(pid) }} search={{ started }} className="program">
                            {inner}
                          </Link>
                        ) : (
                          <Link to="/machines/$id/running/app/$name" params={{ id: machine.id, name: appName(name) }} className="program">
                            {inner}
                          </Link>
                        )}
                      </th>
                      <td className="c-cpu">
                        <Value of={coresParts(row.use.cpu)} />
                      </td>
                      <td className="c-memory">
                        <Value of={sizeParts(row.use.memory)} />
                      </td>
                      <td className="c-disk">
                        <Value of={disk(row) < LEAST_RATE ? null : speedParts(disk(row))} />
                      </td>
                      {hasNetwork ? (
                        <td className="c-network">
                          <Value of={network(row) < LEAST_RATE ? null : speedParts(network(row))} />
                        </td>
                      ) : null}
                    </tr>
                  );
                }}
              </Table>
              {wanted && !rows.some(shows) ? <Nothing>{`No program with “${filter.trim()}”`}</Nothing> : null}
            </>
          )
        }
      </Answer>
    </Section>
  );
}
