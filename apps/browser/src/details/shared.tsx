// What the pages of one measurement have in common: the live part on the dark stage, what uses it
// now, and below that what was recorded.
import { clean } from '@pocketop/client/check.ts';
import { count, speed } from '@pocketop/client/format.ts';
import { topApps, topTotals, type By } from '@pocketop/client/measures.ts';
import { summary } from '@pocketop/client/range.ts';
import type { Metric, Needs, Point, Program } from '@pocketop/protocol';
import { Link, useNavigate } from '@tanstack/react-router';
import { type ReactNode, useState } from 'react';

import { useScreen } from '../context.ts';
import { RANGES, type Range, timeWords } from '../graph.ts';
import { Icon, ProgramMark } from '../parts.tsx';
import { Ranges } from '../parts/controls.tsx';
import { GraphGroup } from '../parts/graph.tsx';
import { type Also, type Recorded as Data, useRecorded } from '../parts/history.ts';
import { PageHead, Section } from '../parts/page.tsx';
import { Fold, LinkItem } from '../parts/rows.tsx';
import { Figures } from '../parts/stage.tsx';
import { Answer, Nothing, Waiting } from '../parts/states.tsx';
import { type Column, Table } from '../parts/table.tsx';
import { useAsk } from '../use.ts';
import './details.css';

/** The head of a page, the live part on the dark stage, and the sheet below. */
export function Detail({
  title,
  second,
  actions,
  stage,
  children,
}: {
  title: string;
  second?: ReactNode;
  actions?: ReactNode;
  /** The large number and the live graph. Left out while the machine is gone. */
  stage?: ReactNode;
  children?: ReactNode;
}) {
  const { gone } = useScreen();
  return (
    <>
      <div className="details-top">
        <PageHead title={title} second={second} actions={actions} />
      </div>
      {stage && !gone ? <div className="details-stage">{stage}</div> : null}
      <div className="sheet page">{children}</div>
    </>
  );
}

/**
 * Whether a reading with these values has come. Until then an empty list says nothing about the
 * machine: it may only not have been asked yet, or the machine went away before it answered.
 */
export function useCame(need: keyof Needs): boolean {
  return useScreen().state.recent.at(-1)?.watched[need] === true;
}

export function NotYet() {
  return useScreen().online ? <Waiting /> : <Nothing>Shows when the machine is back.</Nothing>;
}

/** The programs that take the most of one thing now. */
export function Using({
  title = 'Using it now',
  note,
  programs,
  value,
  processes,
}: {
  title?: string;
  /** What has to be known to read it. */
  note?: string;
  /** The largest first, and only those that take anything. */
  programs: readonly Program[];
  value: (program: Program) => ReactNode;
  /** How many processes there are in all. */
  processes: number;
}) {
  const { machine } = useScreen();
  if (programs.length === 0) return null;
  return (
    <Section
      title={title}
      aside={
        <LinkItem to="/machines/$id/running" params={{ id: machine.id }} name={`All ${count(processes)} processes`} className="details-all" />
      }
    >
      {note ? <p className="quiet">{note}</p> : null}
      <Fold items={programs} keyOf={(one) => JSON.stringify([one.name, one.user, one.service, one.container])} label="Programs">
        {(program) => (
          <LinkItem
            to="/machines/$id/running/app/$name"
            params={{ id: machine.id, name: program.name }}
            mark={<ProgramMark name={program.name} inside={program.container ?? program.service} />}
            name={clean(program.name)}
            second={clean(program.container ?? program.service ?? program.user)}
            value={value(program)}
          />
        )}
      </Fold>
    </Section>
  );
}

export type RateRow = {
  name: string;
  /** What leads to it is the list of containers, not that of programs. */
  isContainer: boolean;
  /** One of the programs under this name, for its mark and where it belongs. */
  program: Program | undefined;
  first: number;
  second: number;
};

/** What moves data now, with what it takes in and gives out. */
export function UsingRates({ label, rows, columns }: { label: string; rows: RateRow[]; columns: [string, string] }) {
  const { machine } = useScreen();
  if (rows.length === 0) return null;
  const table: Column<RateRow>[] = [
    { id: 'name', name: 'Name', by: (row) => row.name },
    { id: 'first', name: columns[0], by: (row) => row.first, className: 'details-rate' },
    { id: 'second', name: columns[1], by: (row) => row.second, className: 'details-rate' },
  ];
  return (
    <Section title="Using it now">
      <Table label={label} columns={table} rows={rows} keyOf={(row) => row.name} initial={{ by: 'first', isDown: true }} noun="programs" first={6} isLive>
        {({ name, isContainer, program, first, second }) => (
          <tr key={name}>
            <th scope="row">
              <Link
                to={isContainer ? '/machines/$id/running/container/$name' : '/machines/$id/running/app/$name'}
                params={{ id: machine.id, name }}
                className="program"
              >
                <ProgramMark name={name} inside={isContainer ? (program?.name ?? null) : (program?.container ?? program?.service ?? null)} />
                <span className="words">
                  <span className="title">{clean(name)}</span>
                  {program ? <span className="second">{isContainer ? 'container' : clean(program.container ?? program.service ?? program.user)}</span> : null}
                </span>
              </Link>
            </th>
            <td className="details-rate">
              <b>{speed(first)}</b>
            </td>
            <td className="details-rate">
              <b>{speed(second)}</b>
            </td>
          </tr>
        )}
      </Table>
    </Section>
  );
}

/** The average and the peak of one curve. */
export function figuresOf(points: readonly Point[], text: (value: number) => string) {
  const found = summary([...points]);
  if (!found) return [];
  return [
    { name: 'Average', value: text(found.average) },
    { name: 'Peak', value: text(found.peak) },
  ];
}

const HOUR = 3_600_000;
export const ALL_RANGES: Range[] = ['1h', '24h', '7d', '30d', '1y'];

/** What the machine recorded, over an hour to a year. */
export function Recorded<A = undefined>({
  metrics,
  also,
  by,
  initial = '24h',
  draw,
}: {
  metrics: Metric[];
  /** What to ask for besides the metrics, over the same time. */
  also?: Also<A>;
  /** What the row "What ran" names first. Without it there is no such row. */
  by?: By;
  initial?: Range;
  draw: (data: Data & { also: A }, range: Range) => {
    figures?: { name: string; value: string; unit?: string }[];
    /** Stands above the graphs, such as which colour is which. */
    above?: ReactNode;
    graphs: ReactNode;
    /** The curve whose peak the row "What ran" is about. */
    main?: readonly Point[];
  };
}) {
  const { machine } = useScreen();
  const navigate = useNavigate();
  const [range, setRange] = useState<Range>(initial);
  const recorded = useRecorded(range, metrics, also);
  const pick = (time: number) =>
    void navigate({ to: '/machines/$id/history/at/$time', params: { id: machine.id, time: String(Math.round(time)) } });

  return (
    <Section title="Recorded" aside={<Ranges ranges={ALL_RANGES} value={range} onChange={setRange} />}>
      <Answer of={recorded} height={264}>
        {(data) => {
          const { figures, above, graphs, main } = draw(data, range);
          const peak = main ? summary([...main]) : null;
          return (
            <>
              {figures?.length ? <Figures figures={figures} /> : null}
              {above}
              <GraphGroup range={data.range} onPick={pick}>
                {graphs}
              </GraphGroup>
              {by && peak && peak.peak > 0 ? (
                <WhatRan time={peak.at} range={range} by={by} />
              ) : null}
            </>
          );
        }}
      </Answer>
    </Section>
  );
}

/** What used the most at the highest moment. It opens that moment in the history. */
function WhatRan({ time, range, by }: { time: number; range: Range; by: By }) {
  const { machine, connection } = useScreen();
  const { span, points } = RANGES[range];
  // A point that stands for hours holds too much for one reading of the processes.
  const covers = span / points >= 6 * HOUR ? span / points : 0;
  const ran = useAsk(`ran ${by} ${time} ${covers}`, async () =>
    covers
      ? topTotals(await connection.usage({ from: time, to: time + covers }), by)
      : topApps((await connection.processesAt(time)).processes, by),
  );
  return (
    <LinkItem
      to="/machines/$id/history/at/$time"
      params={{ id: machine.id, time: String(Math.round(time)) }}
      icon="history"
      name={`What ran at the peak, ${timeWords(time, span)}`}
      second={ran.data ? clean(ran.data.join(', ')) || 'Nothing used it' : undefined}
      value={<Icon name="next" size={16} />}
    />
  );
}
