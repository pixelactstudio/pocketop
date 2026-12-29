// Who used what in a stretch of time, by app, user, service, container or address, and what one app
// sent and received.
import { placeName } from '@pocketop/client/addresses.ts';
import { clean } from '@pocketop/client/check.ts';
import { hourOf, kwhByPart, POWER } from '@pocketop/client/energy.ts';
import { cpuHours, energyParts, midnight, size, sizeParts } from '@pocketop/client/format.ts';
import { sum } from '@pocketop/client/live.ts';
import { appName, trafficPer } from '@pocketop/client/measures.ts';
import { shortService } from '@pocketop/client/running.ts';
import { combine, usualStep } from '@pocketop/client/series.ts';
import type { GroupBy, TimeRange, UsagePoint, UsageTotal } from '@pocketop/protocol';
import { Link } from '@tanstack/react-router';

import { useScreen } from '../context.ts';
import { RANGES, type Range } from '../graph.ts';
import { Icon, ProgramMark } from '../parts.tsx';
import { Chips, Segmented } from '../parts/controls.tsx';
import { RecordedGraph } from '../parts/graph.tsx';
import { PageHead, Section } from '../parts/page.tsx';
import { Facts } from '../parts/rows.tsx';
import { Figures } from '../parts/stage.tsx';
import { Answer, Nothing } from '../parts/states.tsx';
import { type Column, Table } from '../parts/table.tsx';
import { useAsk } from '../use.ts';
import { startsOf } from './logic.ts';
import { percentOf, spanOf, spanWords, TimeBar, useLook } from './shared.tsx';
import './history.css';

const SHOWN: Range[] = ['1h', '24h', '7d', '30d', '1y'];
const DATA_SHOWN: Range[] = ['24h', '7d', '30d', '1y'];
const HOUR = 3_600_000;
const DAY = 24 * HOUR;
/** The addresses with the most data whose names are asked for. */
const NAMED = 200;

const BY: Record<GroupBy, string> = { app: 'App', user: 'User', service: 'Service', container: 'Container', remote: 'Address' };
const MEASURES = { cpu: 'CPU time', memory: 'Memory', disk: 'Disk', data: 'Data' };
type Measure = keyof typeof MEASURES;

const AMOUNT: Record<Measure, (total: UsageTotal) => number> = {
  cpu: (total) => total.cpuMs,
  memory: (total) => total.memoryAverage,
  disk: (total) => total.readBytes + total.writtenBytes,
  data: (total) => total.downBytes + total.upBytes,
};

type Value = { id: string; name: string; measure: Measure; of: (total: UsageTotal) => number; words: (value: number) => string };

const VALUES: Value[] = [
  { id: 'cpu', name: 'CPU time', measure: 'cpu', of: (t) => t.cpuMs, words: cpuHours },
  { id: 'memory', name: 'Memory', measure: 'memory', of: (t) => t.memoryAverage, words: size },
  { id: 'peak', name: 'Peak', measure: 'memory', of: (t) => t.memoryPeak, words: size },
  { id: 'read', name: 'Read', measure: 'disk', of: (t) => t.readBytes, words: size },
  { id: 'written', name: 'Written', measure: 'disk', of: (t) => t.writtenBytes, words: size },
  { id: 'received', name: 'Received', measure: 'data', of: (t) => t.downBytes, words: size },
  { id: 'sent', name: 'Sent', measure: 'data', of: (t) => t.upBytes, words: size },
];

export default function Usage() {
  const look = useLook(SHOWN, '24h');
  return look.app ? <AppData app={look.app} /> : <Totals />;
}

function Totals() {
  const { connection, state } = useScreen();
  const { range, end, by: asked, show, set } = useLook(SHOWN, '24h');
  const by = asked && asked in BY ? (asked as GroupBy) : 'app';
  // Only data is known by address.
  const measure: Measure = by === 'remote' ? 'data' : show && show in MEASURES ? (show as Measure) : 'cpu';
  const every = end === null ? Math.max(60_000, RANGES[range].every) : 0;
  const names = state.tooOldFor.includes('names');
  const used = useAsk(
    `usage ${by} ${range} ${end ?? 'now'}`,
    async () => {
      const span = spanOf(range, end);
      const totals = by === 'app' ? await connection.usage(span) : await connection.usageBy(span, by);
      let found = new Map<string, string>();
      if (by === 'remote' && !names) {
        const most = [...totals].sort((a, b) => AMOUNT.data(b) - AMOUNT.data(a)).slice(0, NAMED);
        found = await connection.names(most.map(({ name }) => name)).catch(() => found);
      }
      return { totals, names: found };
    },
    { every },
  );
  const energy = useAsk(
    `energy ${range} ${end ?? 'now'}`,
    async () => {
      const series = await connection.history({ range: spanOf(range, end), points: 240, metrics: POWER });
      const step = usualStep(combine(series, 'sum').map((point) => point.time)) || RANGES[range].span / 240;
      return kwhByPart(series, step, Date.now());
    },
    { every },
  );

  return (
    <div className="sheet page">
      <PageHead title="Who used what" />
      <TimeBar ranges={SHOWN} range={range} end={end} onChange={set} />
      <div className="history-filters">
        <Segmented label="Grouped by" options={BY} value={by} onChange={(next) => set({ by: next })} />
        {by === 'remote' ? null : <Chips label="Sorted by" options={MEASURES} value={measure} onChange={(next) => set({ show: next })} />}
      </div>
      <Answer of={used}>
        {({ totals, names }) => {
          const rows = totals.filter((total) => VALUES.some((value) => value.of(total) > 0));
          if (rows.length === 0) return <Nothing>Nothing was recorded in this time.</Nothing>;
          return <Ranking rows={rows} by={by} measure={measure} names={names} energy={energy.data} />;
        }}
      </Answer>
    </div>
  );
}

/** A number that is large, with its unit small. */
const figureOf = (name: string, words: string) => {
  const [value = words, ...unit] = words.split(' ');
  return { name, value, unit: unit.join(' ') || undefined };
};

function Ranking({
  rows,
  by,
  measure,
  names,
  energy,
}: {
  rows: UsageTotal[];
  by: GroupBy;
  measure: Measure;
  names: Map<string, string>;
  energy: ReturnType<typeof kwhByPart> | undefined;
}) {
  const { machine } = useScreen();
  const { range, end } = useLook(SHOWN, '24h');
  const values = VALUES.filter((value) => by !== 'remote' || value.measure === 'data');
  const total = sum(rows, AMOUNT[measure]);
  // A sum of zero is mostly something the agent cannot see, so it is left out.
  const figure = (name: string, of: (total: UsageTotal) => number, words = size) => {
    const value = sum(rows, of);
    return value > 0 ? figureOf(name, words(value)) : null;
  };
  const figures = [
    by === 'remote' ? null : figure('CPU time', AMOUNT.cpu, cpuHours),
    by === 'remote' ? null : figure('Read', (t) => t.readBytes),
    by === 'remote' ? null : figure('Written', (t) => t.writtenBytes),
    figure('Received', (t) => t.downBytes),
    figure('Sent', (t) => t.upBytes),
    energy?.total === null || energy?.total === undefined
      ? null
      : { name: 'Energy of the machine', value: energyParts(energy.total).number, unit: energyParts(energy.total).unit },
  ].filter((figure) => figure !== null);
  const columns: Column<UsageTotal>[] = [
    { id: 'name', name: BY[by], by: (row) => shownName(row.name), className: 'history-name' },
    ...values.map((value) => ({
      id: value.id,
      name: value.name,
      by: value.of,
      className: `history-value ${value.measure === measure ? 'on' : ''}`,
    })),
  ];

  function shownName(name: string) {
    return clean(by === 'service' ? shortService(name) : (names.get(name) ?? name));
  }

  function who(row: UsageTotal) {
    const { name } = row;
    const second = [
      total > 0 ? `${percentOf(AMOUNT[measure](row), total)} of all ${measure === 'cpu' ? 'CPU time' : MEASURES[measure].toLowerCase()}` : null,
      by === 'remote' ? placeName(name) : null,
    ]
      .filter(Boolean)
      .join(', ');
    const inner = (
      <>
        {by === 'user' || by === 'remote' ? (
          <span className="mark">
            <span className="quiet">
              <Icon name={by === 'user' ? 'user' : 'network'} />
            </span>
          </span>
        ) : (
          <ProgramMark name={name} inside={by === 'app' ? null : name} />
        )}
        <span className="words">
          <span className="title">{shownName(name)}</span>
          <span className="second">{second}</span>
        </span>
      </>
    );
    const params = { id: machine.id, name };
    if (by === 'app') {
      return (
        <Link to="/machines/$id/history/usage" params={{ id: machine.id }} search={{ range, end: end ?? undefined, app: name }} className="program">
          {inner}
        </Link>
      );
    }
    if (by === 'service') {
      return (
        <Link to="/machines/$id/running/service/$name" params={params} className="program">
          {inner}
        </Link>
      );
    }
    if (by === 'container') {
      return (
        <Link to="/machines/$id/running/container/$name" params={params} className="program">
          {inner}
        </Link>
      );
    }
    return <span className="program">{inner}</span>;
  }

  return (
    <>
      <Figures figures={figures} />
      <div className="history-table">
        <Table
          // Another measure sorts by its own column again.
          key={`${by} ${measure}`}
          label="Who used what"
          noun={by === 'remote' ? 'addresses' : `${BY[by].toLowerCase()}s`}
          columns={columns}
          rows={rows}
          keyOf={(row) => row.name}
          initial={{ by: values.find((value) => value.measure === measure)!.id, isDown: true }}
        >
          {(row) => (
            <tr key={row.name}>
              <th scope="row">{who(row)}</th>
              {values.map((value) => (
                <td key={value.id} className={`history-value ${value.measure === measure ? 'on' : ''}`}>
                  {value.of(row) > 0 ? <b>{value.words(value.of(row))}</b> : <span className="dash">–</span>}
                </td>
              ))}
            </tr>
          )}
        </Table>
      </div>
    </>
  );
}

/** What one app sent and received: how much, when, with which addresses, and what it is. */
function AppData({ app }: { app: string }) {
  const { machine, connection, state } = useScreen();
  const { range, end, by, show, set } = useLook(DATA_SHOWN, '24h');
  const key = `${app} ${range} ${end ?? 'now'}`;
  const every = end === null ? Math.max(60_000, RANGES[range].every) : 0;
  const older = state.tooOldFor.includes('usageOver');
  // Bars of an hour for a day, of a day otherwise.
  const step = range === '24h' ? HOUR : DAY;
  const startOf = range === '24h' ? hourOf : (time: number) => midnight(time);
  const addresses = useAsk(
    `addresses of ${key}`,
    async () => {
      const found = await connection.usage(spanOf(range, end), app);
      const list = [...found].sort((a, b) => AMOUNT.data(b) - AMOUNT.data(a)).slice(0, NAMED);
      const names = state.tooOldFor.includes('names')
        ? new Map<string, string>()
        : await connection.names(list.map(({ name }) => name)).catch(() => new Map<string, string>());
      return { list, names };
    },
    { every },
  );
  const over = useAsk(
    older ? '' : `data of ${key}`,
    async (): Promise<{ range: TimeRange; points: UsagePoint[] }> => {
      if (older) return { range: spanOf(range, end), points: [] };
      const span = spanOf(range, end);
      const whole = { from: startOf(span.from), to: span.to };
      // Small steps that fit every time zone, and not more than one answer takes.
      const points = Math.min(1500, Math.ceil((whole.to - whole.from) / (HOUR / 2)) + 1);
      const found = await connection.usageOver({ range: whole, by: 'app', names: [app], points });
      return { range: whole, points: found[0]?.points ?? [] };
    },
    { every },
  );
  // What the app is shows in the processes of its busiest time, also when it does not run now.
  const busiest = [...(over.data?.points ?? [])].sort((a, b) => b.downBytes + b.upBytes - (a.downBytes + a.upBytes))[0];
  const moment = busiest ? Math.round(busiest.time + busiest.lasting / 2) : null;
  const then = useAsk(moment === null ? '' : `what ${app} was at ${moment}`, async () =>
    moment === null ? null : ((await connection.processesAt(moment)).processes.find((one) => appName(one.name) === app) ?? null),
  );

  // Not every byte has its address recorded, so the figures count what the bars show.
  const counted: { downBytes: number; upBytes: number }[] = over.data?.points.length ? over.data.points : (addresses.data?.list ?? []);
  const service = then.data?.service ?? null;
  // An agent without the right to see traffic by app answers with zeros, which says nothing
  // about what the app sent.
  const known = counted.some((one) => one.downBytes + one.upBytes > 0);

  return (
    <div className="sheet page history-wrap">
      <PageHead
        title={clean(app)}
        second={`What it sent and received, ${spanWords(range, end, Date.now()).replace(/^The/, 'the')}`}
        back={{ to: '/machines/$id/history/usage', params: { id: machine.id }, search: { range, end: end ?? undefined, by, show } }}
        actions={
          <Link to="/machines/$id/running/app/$name" params={{ id: machine.id, name: app }} className="button">
            Open the program
          </Link>
        }
      />
      <TimeBar ranges={DATA_SHOWN} range={range} end={end} onChange={set} />
      {known ? (
        <Figures
          figures={[
            figureOf('Received', size(sum(counted, (one) => one.downBytes))),
            figureOf('Sent', size(sum(counted, (one) => one.upBytes))),
          ]}
        />
      ) : null}
      {older ? null : (
        <Answer of={over} height={220}>
          {({ range: whole, points }) => {
            if (!points.some((point) => point.downBytes + point.upBytes > 0)) return <Nothing>No data was recorded in this time.</Nothing>;
            const bars = new Map(trafficPer(points, startOf).map((bar) => [bar.time, bar]));
            const starts = startsOf(whole, step);
            const line = (of: 'downBytes' | 'upBytes') =>
              starts.map((time) => {
                const value = bars.get(time)?.[of] ?? 0;
                return { time, average: value, peak: value };
              });
            return (
              <RecordedGraph
                name="Data"
                title={step === HOUR ? 'Data in each hour' : 'Data on each day'}
                kind="bars"
                lasting={step}
                range={{ from: starts[0]!, to: Math.max(whole.to, starts.at(-1)! + step) }}
                lines={[
                  { name: 'Received', points: line('downBytes') },
                  { name: 'Sent', points: line('upBytes') },
                ]}
                format={size}
                base={1024}
                height={180}
              />
            );
          }}
        </Answer>
      )}
      <Section title="Addresses">
        <Answer of={addresses}>
          {({ list, names }) =>
            list.length === 0 ? (
              <Nothing>No address was recorded in this time.</Nothing>
            ) : (
              <div className="history-table history-addresses">
                <Table
                  label="Addresses"
                  noun="addresses"
                  columns={[
                    { id: 'name', name: 'Address', by: (row) => names.get(row.name) ?? row.name, className: 'history-name' },
                    { id: 'received', name: 'Received', by: (row) => row.downBytes, className: 'history-value on' },
                    { id: 'sent', name: 'Sent', by: (row) => row.upBytes, className: 'history-value on' },
                  ]}
                  rows={list}
                  keyOf={(row) => row.name}
                  initial={{ by: 'received', isDown: true }}
                >
                  {(row) => {
                    const place = placeName(row.name);
                    const name = names.get(row.name);
                    return (
                      <tr key={row.name}>
                        <th scope="row">
                          <span className="program">
                            <span className="words">
                              <span className="title">{clean(name ?? row.name)}</span>
                              <span className="second">{[name ? clean(row.name) : null, place].filter(Boolean).join(', ')}</span>
                            </span>
                          </span>
                        </th>
                        {[row.downBytes, row.upBytes].map((value, i) => {
                          const { number, unit } = sizeParts(value);
                          return (
                            <td key={i} className="history-value on">
                              <b>{number}</b> <span className="quiet">{unit}</span>
                            </td>
                          );
                        })}
                      </tr>
                    );
                  }}
                </Table>
              </div>
            )
          }
        </Answer>
      </Section>
      {service || then.data?.user ? (
        <Facts
          rows={[
            [
              'Service',
              service ? (
                <Link to="/machines/$id/running/service/$name" params={{ id: machine.id, name: service }} className="history-link">
                  {clean(shortService(service))}
                </Link>
              ) : null,
            ],
            ['User', then.data?.user ? clean(then.data.user) : null],
          ]}
        />
      ) : null}
    </div>
  );
}
