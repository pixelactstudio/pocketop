// Below the lanes: what ran at the moment of the line, or the busiest moments while it stands at the
// end. An answer for a moment that the line has left is not shown.
import { View } from 'react-native';
import type { Process, TimeRange } from '@pocketop/protocol';
import { clean } from '@pocketop/client/check.ts';
import { gapAt, type Gap } from '@pocketop/client/events.ts';
import { clock, cores, count, share, size, speed } from '@pocketop/client/format.ts';
import { appName, momentText, topApps, type By } from '@pocketop/client/measures.ts';
import { asProcesses } from '@pocketop/client/past.ts';
import { busiestMoments, type What } from '@pocketop/client/range.ts';
import { rowsOfProcesses } from '@pocketop/client/running.ts';

import { LONG_STEP, stepOf, type Curves, type Recorded } from './history-data.ts';
import type { IconName } from './icon.tsx';
import { useAnswer, useEntry } from './machine.tsx';
import { useOpenPage } from './program-rows.tsx';
import { ListRow, ProcessRow, SectionTitle, WaitingRow } from './rows.tsx';
import { useFrame } from './use-live.ts';
import { Says } from './waiting.tsx';

const SHOWN = 4;

const MOMENTS: Record<What, { icon: IconName; words: (value: number) => string; by: By }> = {
  cpu: { icon: 'processor', words: (value) => `CPU ${share(value)}`, by: 'cpu' },
  received: { icon: 'network', words: (value) => `Received ${speed(value)}`, by: 'network' },
  sent: { icon: 'network', words: (value) => `Sent ${speed(value)}`, by: 'network' },
  read: { icon: 'disk', words: (value) => `Read ${speed(value)}`, by: 'disk' },
  written: { icon: 'disk', words: (value) => `Written ${speed(value)}`, by: 'disk' },
  // What each process did with the card is not recorded.
  graphics: { icon: 'graphics', words: (value) => `Graphics card ${share(value)}`, by: 'cpu' },
};

export function Busiest({ data, curves, onPick }: { data: Recorded; curves: Curves; onPick: (time: number) => void }) {
  const { connection } = useEntry();
  const frame = useFrame(connection);
  const moments = busiestMoments(curves);
  const { data: who } = useAnswer(
    moments.length ? `busiest ${moments.map(({ what, time }) => `${what} ${time}`).join()}` : null,
    frame.status === 'online',
    () =>
      Promise.all(
        moments.map(({ what, time }) =>
          connection.processesAt(time).then(
            (at) => topApps(at.processes, MOMENTS[what].by, 1)[0],
            () => undefined,
          ),
        ),
      ),
  );
  if (moments.length === 0) return null;
  return (
    <View>
      <SectionTitle title="Busiest moments" />
      {moments.map(({ what, value, time }, index) => {
        const second = who?.[index];
        return (
          <ListRow
            key={what}
            icon={MOMENTS[what].icon}
            title={MOMENTS[what].words(value)}
            second={second ? clean(second) : undefined}
            value={momentText(data.span, time)}
            onPress={() => onPick(time)}
          />
        );
      })}
    </View>
  );
}

type Ran = {
  of: number;
  /** Over how long the values are, or null when they are those of one reading. */
  over: TimeRange | null;
  exact: boolean;
  rows: { key: string; name: string; where: string; inside?: string | null; cpu: number; memory: number }[];
  total: number;
};

export function RanAt({
  data,
  curves,
  gaps,
  moment,
}: {
  data: Recorded;
  curves: Curves;
  gaps: Gap[];
  moment: number;
}) {
  const { connection } = useEntry();
  const frame = useFrame(connection);
  const open = useOpenPage();
  const step = stepOf(curves);
  const gap = gapAt(gaps, moment);
  const online = frame.status === 'online';
  const { data: ran, error } = useAnswer(gap ? null : `ran ${moment} ${step}`, online, async (): Promise<Ran> => {
    const at = await connection.processesAt(moment);
    const processes = asProcesses(at);
    const whereOf = ({ container, service, user }: Process) => container ?? service ?? user;
    const insideOf = ({ container, service }: Process) => container ?? service;
    if (!at.exact || step < LONG_STEP) {
      const rows = rowsOfProcesses(processes, 'CPU');
      return {
        of: moment,
        over: null,
        exact: at.exact,
        total: at.exact ? processes.length : rows.length,
        rows: rows.slice(0, SHOWN).map(({ key, name, use, processes: [first] }) => ({
          key,
          name,
          where: whereOf(first!),
          inside: insideOf(first!),
          cpu: use.cpu,
          memory: use.memory,
        })),
      };
    }
    // A long step is added up by app. One reading of it says to whom each one belongs.
    const over = { from: moment, to: moment + step };
    const totals = (await connection.usage(over)).sort((a, b) => b.cpuMs - a.cpuMs);
    return {
      of: moment,
      over,
      exact: true,
      total: totals.length,
      rows: totals.slice(0, SHOWN).map((total) => {
        const found = processes.find((one) => appName(one.name) === total.name);
        return {
          key: total.name,
          name: total.name,
          where: found ? whereOf(found) : '',
          inside: found && insideOf(found),
          cpu: (total.cpuMs / step) * 100,
          memory: total.memoryAverage,
        };
      }),
    };
  });
  // The answer for the moment before stays until the next one is here. Its rows are not shown.
  const found = ran?.of === moment ? ran : null;
  const title = found?.over ? `What ran from ${clock(found.over.from)} to ${clock(found.over.to)}` : `What ran at ${clock(moment)}`;
  const all = () => open('at', { time: String(moment) });

  return (
    <View>
      <SectionTitle
        title={title}
        link={
          found && !gap
            ? { label: `All ${count(found.total)}${found.exact && !found.over ? '' : ' apps'}`, onPress: all }
            : undefined
        }
      />
      {gap ? (
        <Says
          text={`Nothing was recorded from ${clock(gap.from)} to ${clock(gap.to)}. ${
            gap.why === 'agent' ? 'Pocketop did not run.' : 'The machine was asleep, off or did not respond.'
          }`}
        />
      ) : !online && !found ? (
        <Says text="What ran cannot be read without a connection." />
      ) : !found ? (
        error ? (
          <Says text={error} />
        ) : (
          Array.from({ length: SHOWN }, (_, row) => <WaitingRow key={row} />)
        )
      ) : (
        <>
          {found.exact ? null : (
            <Says text="Older than two weeks: averages of 15 minutes, and apps in place of single processes." />
          )}
          {found.rows.length === 0 ? <Says text="Nothing was recorded at this moment." /> : null}
          {found.rows.map((row) => (
            <ProcessRow
              key={row.key}
              name={row.name}
              inside={row.inside}
              title={clean(row.name)}
              second={clean(row.where) || undefined}
              value={cores(row.cpu)}
              other={size(row.memory)}
              onPress={() => open('app', { name: appName(row.name), span: data.span, time: String(moment) })}
            />
          ))}
        </>
      )}
    </View>
  );
}
