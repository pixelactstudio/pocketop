// What the screens of this area share: values in a table, the addresses of their details, and the
// parts of those: processes as a tree, the last minute, the records, "Alert me" and ending.
import { partsOf, ruleFor, type Wish } from '@pocketop/client/alert-me.ts';
import { clean } from '@pocketop/client/check.ts';
import { gaps, ran, type RunState } from '@pocketop/client/events.ts';
import { cores, coresParts, dates, plural, share, shareExactly, size, sizeParts, span as spanWords, speed, speedParts, when, type Amount } from '@pocketop/client/format.ts';
import { curve, percent, sum, type Live } from '@pocketop/client/live.ts';
import { appName } from '@pocketop/client/measures.ts';
import { PAST_SPANS, shifted, windowOf, type PastSpan } from '@pocketop/client/past.ts';
import { branchesOf, MEASURES, sumOf, type Measure } from '@pocketop/client/programs.ts';
import { niceTop } from '@pocketop/client/series.ts';
import { coresTop, eventWord, topName, type TreeEntry, treeLines, treeRows, usedAt } from '@pocketop/client/used.ts';
import type { Event, GroupBy, Process, TimeRange, UsagePoint } from '@pocketop/protocol';
import { useNavigate } from '@tanstack/react-router';
import { type CSSProperties, useState } from 'react';

import { useScreen } from '../context.ts';
import { LiveGraph } from '../live-graph.tsx';
import { Icon } from '../parts.tsx';
import { Chips, Segmented } from '../parts/controls.tsx';
import { useOpenDetail } from '../parts/detail.tsx';
import { askFirst } from '../parts/dialog.tsx';
import { Band, GraphGroup, RecordedGraph } from '../parts/graph.tsx';
import { Section } from '../parts/page.tsx';
import { Facts, Fold, Item, LinkItem } from '../parts/rows.tsx';
import { Figures } from '../parts/stage.tsx';
import { Answer, Nothing } from '../parts/states.tsx';
import { useAsk } from '../use.ts';
import { endsWith, endThem, keyOfProcess, notEnded, same, type Which } from './end.ts';

/** A row shows nothing for less than this, such as a byte now and then. */
const LEAST_RATE = 1024;

export const rateParts = (bytesPerSecond: number | null): Amount | null =>
  bytesPerSecond === null || bytesPerSecond < LEAST_RATE ? null : speedParts(bytesPerSecond);

export const Value = ({ of }: { of: Amount | null }) =>
  of ? (
    <>
      <b>{of.number}</b> <span className="quiet">{of.unit}</span>
    </>
  ) : (
    <span className="dash">–</span>
  );

/** The props of a link to the details of something that runs. */
export function useLinks() {
  const { id } = useScreen().machine;
  return {
    process: ({ pid, started }: Pick<Which, 'pid' | 'started'>) =>
      ({ to: '/machines/$id/running/process/$pid', params: { id, pid: String(pid) }, search: { started } }) as const,
    app: (name: string) => ({ to: '/machines/$id/running/app/$name', params: { id, name: appName(name) } }) as const,
    service: (name: string) => ({ to: '/machines/$id/running/service/$name', params: { id, name } }) as const,
    container: (name: string) => ({ to: '/machines/$id/running/container/$name', params: { id, name } }) as const,
  };
}

export const LABELS: Record<Measure, string> = { cpu: 'CPU', memory: 'Memory', disk: 'Disk', network: 'Network' };
const WORDS: Record<Measure, (value: number) => string> = { cpu: cores, memory: size, disk: speed, network: speed };
const MEASURES_SHOWN: Measure[] = ['cpu', 'memory', 'disk', 'network'];

/** The value at the upper line of a graph of this measure, for a highest value of `peak`. */
const topOf = (measure: Measure, peak: number) =>
  measure === 'cpu' ? coresTop(peak) * 100 : niceTop(Math.max(measure === 'memory' ? 1024 ** 2 : 1024, peak), 1024);

/** As many columns as the widest list has room for, `running.css` hides those that do not fit. */
const COLUMNS = 8;

/** The lines that say who started whom. Only to be seen: the rows say their level in words. */
export function TreeLines({ row }: { row: TreeEntry }) {
  return (
    <span className="running-tree" aria-hidden="true">
      {treeLines(row, COLUMNS).map(({ column, own, on }) => (
        <i
          key={column}
          data-column={column}
          className={own ? (on ? 'own on' : 'own') : 'on'}
          style={{ '--column': column } as CSSProperties}
        />
      ))}
    </span>
  );
}

/**
 * Processes as a tree by who started whom, each a way to its details. `inList` when those stand
 * beside the list that is open, so that one takes the place of the other.
 */
export function Tree({ processes, inList = false, first = 8 }: { processes: Process[]; inList?: boolean; first?: number }) {
  const links = useLinks();
  const openDetail = useOpenDetail();
  const open = inList ? openDetail : {};
  // By when they started, so that nothing moves while the values change.
  const rows = treeRows(branchesOf(processes), 'started');
  return (
    <Fold items={rows} keyOf={({ process }) => keyOfProcess(process)} first={first} label="Processes">
      {(row) => (
        <LinkItem
          {...open}
          {...links.process(row.process)}
          className="running-branch"
          style={{ '--level': row.level } as CSSProperties}
          mark={<TreeLines row={row} />}
          name={clean(row.process.name)}
          second={
            <>
              Process {row.process.pid}
              <span className="sr">, level {row.level}</span>
            </>
          }
          value={
            <>
              <b>{cores(row.process.cpu)}</b>
              <span className="quiet">{size(row.process.memory)}</span>
            </>
          }
        />
      )}
    </Fold>
  );
}

/**
 * What these processes use now, together: the same four numbers in the same order on every detail,
 * and their share of the machine. `cpu` and `memory` are for what knows these better itself.
 */
export function NowFigures({ of: processes, cpu, memory }: { of: Process[]; cpu?: number | null; memory?: number | null }) {
  const { state } = useScreen();
  const use = sumOf(processes);
  const used = cpu ?? use.cpu;
  const held = memory ?? use.memory;
  const threads = state.live.cpu?.cores.length ?? 0;
  const total = state.live.memory?.total ?? 0;
  const figure = (name: string, amount: Amount | null) =>
    amount ? { name, value: amount.number, unit: amount.unit } : { name, value: '–' };
  const measured = use.downRate !== null || use.upRate !== null;
  return (
    <>
      <Figures
        figures={[
          figure('CPU', coresParts(used)),
          figure('Memory', sizeParts(held)),
          figure('Disk', processes.length ? speedParts(use.readRate + use.writeRate) : null),
          figure('Network', measured ? speedParts((use.downRate ?? 0) + (use.upRate ?? 0)) : null),
        ]}
      />
      {threads > 0 && total > 0 ? (
        <p className="quiet">
          {share(used / threads)} of the CPU, {share(percent(held, total))} of the memory
        </p>
      ) : null}
    </>
  );
}

/** The last minute of some processes together, of the chosen measure. `own` knows better than they do. */
export function LastMinute({
  name,
  of,
  own,
}: {
  name: string;
  of: (live: Live) => Process[];
  own?: (live: Live, measure: Measure) => number | null | undefined;
}) {
  const { state } = useScreen();
  const [measure, setMeasure] = useState<Measure>('cpu');
  const dots = curve(state.recent, 'processes', (live) => {
    const members = of(live);
    return own?.(live, measure) ?? (members.length ? sum(members, MEASURES[measure]) : null);
  });
  const isUnknown = measure === 'network' && of(state.live).every((one) => one.downRate === null && one.upRate === null);
  const peak = Math.max(0, ...dots.map(({ value }) => value));
  const top = topOf(measure, peak);
  const words = WORDS[measure];
  const short = (value: number) => words(value).replace('.0 ', ' ');
  return (
    <div className="running-live">
      {isUnknown ? (
        <Nothing>Network use is not measured here.</Nothing>
      ) : (
        <LiveGraph
          name={`${LABELS[measure]} of ${name}`}
          data={{
            samples: dots.map(({ time, value }) => ({ time, values: [value] })),
            top,
            words: ([value = 0]) => [words(value)],
            scale:
              measure === 'cpu' ? [topName(coresTop(peak)), topName(coresTop(peak) / 2)] : [short(top), short(top / 2)],
          }}
        />
      )}
      <Chips label="What the graph shows" options={LABELS} value={measure} onChange={setMeasure} />
    </div>
  );
}

const POINTS: Record<PastSpan, number> = { Day: 288, Week: 336, Month: 240, Year: 365 };
const SPANS = Object.fromEntries(PAST_SPANS.map((span) => [span, span])) as Record<PastSpan, string>;

export type Past = ReturnType<typeof usePast>;

/** Which stretch of time the records show: how long, and until when. */
export function usePast(first: PastSpan) {
  const [span, setSpan] = useState(first);
  /** Null for the stretch that ends now. */
  const [end, setEnd] = useState<number | null>(null);
  const range = () => windowOf(span, end, Date.now());
  const { from, to } = range();
  return {
    span,
    end,
    range,
    /** Names what is asked for, not when. */
    key: `${span} ${end}`,
    words: span === 'Day' && end === null ? 'The last 24 hours' : dates(from, to),
    points: POINTS[span],
    every: end === null ? 60_000 : 0,
    choose: (next: PastSpan) => {
      setSpan(next);
      setEnd(null);
    },
    step: (by: 1 | -1) => setEnd(shifted(span, end, by, Date.now())),
  };
}

export const SpanChoice = ({ past }: { past: Past }) => (
  <div className="running-span">
    <Segmented label="Time shown" options={SPANS} value={past.span} onChange={past.choose} />
    <span>
      <button className="icon-button" aria-label={`One ${past.span.toLowerCase()} earlier`} onClick={() => past.step(-1)}>
        <Icon name="earlier" />
      </button>
      <button
        className="icon-button"
        aria-label={`One ${past.span.toLowerCase()} later`}
        disabled={past.end === null}
        onClick={() => past.step(1)}
      >
        <Icon name="next" />
      </button>
    </span>
    <span className="quiet">{past.words}</span>
  </div>
);

export type Use = { range: TimeRange; points: UsagePoint[]; events: Event[] };

/** What the records say one program, service or container used. */
export function useUse(past: Past, by: GroupBy, name: string) {
  const { connection, state } = useScreen();
  const knows = !state.tooOldFor.includes('usageOver');
  const asked = useAsk(
    `use ${by} ${name} ${past.key}`,
    async (): Promise<Use> => {
      const range = past.range();
      const [series, events] = await Promise.all([
        knows ? connection.usageOver({ range, by, names: [name], points: past.points }) : [],
        connection.events(range, 500, ['agent']).catch(() => []),
      ]);
      return { range, points: series[0]?.points ?? [], events };
    },
    { every: past.every },
  );
  return { ...asked, knows };
}

/** The records of one thing: CPU, memory, disk and network below each other. */
export function UseGraphs({ name, use }: { name: string; use: Use }) {
  const { machine } = useScreen();
  const navigate = useNavigate();
  const { range, points, events } = use;
  if (!points.length) return <Nothing>Nothing was recorded for it in this time.</Nothing>;
  const off = gaps(events, points.map(({ time }) => ({ time, average: 0, peak: 0 })));
  return (
    <GraphGroup
      range={range}
      onPick={(time) =>
        void navigate({ to: '/machines/$id/history/at/$time', params: { id: machine.id, time: String(Math.round(time)) } })
      }
    >
      {MEASURES_SHOWN.map((measure) => {
        const drawn = points.flatMap((point) => {
          const value = usedAt(point, measure);
          return value === null ? [] : [{ time: point.time, average: value, peak: value }];
        });
        const peak = Math.max(0, ...drawn.map(({ average }) => average));
        return (
          <RecordedGraph
            key={measure}
            name={`${LABELS[measure]} of ${name}`}
            title={LABELS[measure]}
            lines={[{ points: drawn }]}
            format={WORDS[measure]}
            top={topOf(measure, peak)}
            gaps={off}
            height={120}
          />
        );
      })}
    </GraphGroup>
  );
}

const DAY = 86_400_000;
/** More than fits on a page, and enough to reach back for one that changes each day. */
const MOST_EVENTS = 4000;

/** How long a service or a container ran in the last 30 days, and what happened to it. */
export function Last30Days({ kind, name, state }: { kind: 'service' | 'container'; name: string; state: RunState }) {
  const { connection, now } = useScreen();
  const asked = useAsk(
    `30 days ${kind} ${name} ${state}`,
    async () => {
      const range = { from: Date.now() - 30 * DAY, to: Date.now() };
      return { range, events: await connection.events(range, MOST_EVENTS, [kind, 'agent']) };
    },
    { every: 5 * 60_000 },
  );
  const word = kind === 'service' ? 'Failed' : 'Stopped';
  return (
    <Section title="Last 30 days">
      <Answer of={asked} height={140}>
        {({ range, events }) => {
          const found = ran(events, name, range, state, gaps(events));
          const bad = found[kind === 'service' ? 'failed' : 'stopped'];
          const times = plural(bad.times, 'time');
          const percent = found.percent === null ? null : shareExactly(found.percent);
          const own = events.filter((event) => event.kind === kind && event.subject === name);
          return (
            <>
              <Facts
                rows={[
                  ['Ran', percent ?? '–'],
                  [word, bad.times ? `${times}, ${spanWords(bad.ms)} in all` : times],
                ]}
              />
              <Band
                range={range}
                parts={found.parts}
                label={`${percent === null ? 'Nothing recorded' : `Ran ${percent}`} of the last 30 days, ${word.toLowerCase()} ${times}`}
              />
              {own.length ? (
                <Fold items={own.map((event, i) => ({ ...event, i }))} keyOf={({ i }) => i} label="Events">
                  {({ message, time }) => {
                    const said = eventWord(message, name);
                    return (
                      <Item
                        name={<span className={said.severity === 'info' ? undefined : `running-${said.severity}`}>{said.title}</span>}
                        second={when(time, now)}
                      />
                    );
                  }}
                </Fold>
              ) : (
                <Nothing>No events in these days.</Nothing>
              )}
            </>
          );
        }}
      </Answer>
    </Section>
  );
}

/** "Alert me" about what a page shows, each rule already filled in, or the one that is there. */
export function AlertMe({ wishes }: { wishes: Wish[] }) {
  const { connection, state, machine } = useScreen();
  const knows = !state.tooOldFor.includes('rules');
  const rules = useAsk('rules', () => (knows ? connection.rules() : Promise.resolve([])), { version: state.edits });
  if (!knows) return null;
  return (
    <Section title="Alert me">
      <ul className="items">
        {wishes.map(({ icon, title, second, simple }) => {
          const rule = rules.data && ruleFor(rules.data, simple);
          return (
            <li key={title}>
              {rule ? (
                <LinkItem
                  to="/machines/$id/alerts/rules/$name"
                  params={{ id: machine.id, name: rule.settings.name }}
                  icon={icon}
                  name={title}
                  second={`A rule does: ${clean(rule.settings.name)}`}
                />
              ) : (
                <LinkItem
                  to="/machines/$id/alerts/rules/new"
                  params={{ id: machine.id }}
                  search={partsOf(simple)}
                  icon={icon}
                  name={title}
                  second={second}
                />
              )}
            </li>
          );
        })}
      </ul>
    </Section>
  );
}

/** Asks first, then ends these processes and says why when one of them does not end. */
export function useEnd() {
  const { connection, machine } = useScreen();
  return (name: string, targets: Process[]) => {
    const { processes, services } = connection.getState().live;
    const one = targets.length === 1 ? targets[0] : undefined;
    const what = one ? `Process ${one.pid}` : `All ${targets.length} processes`;
    const on = clean(machine.name);
    askFirst({
      title: `End ${name}?`,
      text: [
        `${what} on ${on}. What ${one ? 'it has' : 'they have'} not saved is lost.`,
        ...endsWith(targets, processes, services),
      ].join(' '),
      action: one ? 'End process' : `End ${targets.length} processes`,
      working: 'Ending…',
      danger: true,
      done: `${name} was ended`,
      run: async () => {
        // Null while there is no list to look in: empty after a reconnect, old while it is lost.
        const runs = (which: Which) => {
          const { status, live } = connection.getState();
          return status === 'online' && live.processes.length ? live.processes.some((other) => same(other, which)) : null;
        };
        const ended = await endThem(
          targets,
          ({ pid, started }) => connection.act({ type: 'kill', pid, started }),
          runs,
        );
        const why = notEnded(ended, targets.length, on);
        if (why) throw new Error(why);
      },
    });
  };
}
