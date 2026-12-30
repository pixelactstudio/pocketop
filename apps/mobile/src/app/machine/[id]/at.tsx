// Everything that ran at a moment of the past.
import { useLocalSearchParams, useRouter } from 'expo-router';
import { memo, useState } from 'react';
import { clean, cleanText } from '@pocketop/client/check.ts';
import { clock, count, day, share } from '@pocketop/client/format.ts';
import { appName } from '@pocketop/client/measures.ts';
import { asProcesses } from '@pocketop/client/past.ts';
import { rowsOfProcesses, shortService, shownValues, type Sort, SORTS } from '@pocketop/client/running.ts';

import { numberOf } from '@/lib/links';
import { TopBar } from '@/ui/bars';
import { Chips } from '@/ui/button';
import { useAnswer, useEntry } from '@/ui/machine';
import { LostLine, Page } from '@/ui/page';
import { usePull } from '@/ui/pull';
import { useOpenPage } from '@/ui/program-rows';
import { ProcessRow } from '@/ui/rows';
import { SheetList } from '@/ui/sheet-list';
import { Headline, SmallFigure } from '@/ui/stage';
import { useFrame, usePick, useWatch } from '@/ui/use-live';
import { Says, Waiting } from '@/ui/waiting';

/** To say which of them still run. */
const NEEDS = { processes: true };

export default function At() {
  const router = useRouter();
  const { machine, connection } = useEntry();
  const frame = useFrame(connection);
  const time = numberOf(useLocalSearchParams<{ time?: string }>().time) ?? 0;
  return (
    <Page
      scrolls={false}
      pull={usePull(connection, frame, true)}
      top={
        <>
          <TopBar title="What ran" sub={machine.name} onBack={() => router.back()} live="recorded" time={clock(time)} />
          <LostLine state={frame} live={false} />
        </>
      }
    >
      <Body time={time} />
    </Page>
  );
}

function Body({ time }: { time: number }) {
  const { connection } = useEntry();
  const frame = useFrame(connection);
  const online = frame.status === 'online';
  useWatch(connection, NEEDS);
  const [sort, setSort] = useState<Sort>('CPU');
  const { data, error, reload } = useAnswer(`everything at ${time}`, online, async () => {
    const at = await connection.processesAt(time);
    const around = await connection.history({
      range: { from: at.range.from - 60_000, to: at.range.to + 60_000 },
      points: 10,
      metrics: ['cpu.used_percent', 'memory.used_percent'],
    });
    // The closest value of each.
    const [cpu, memory] = (['cpu.used_percent', 'memory.used_percent'] as const).map((metric) => {
      const points = around.find((series) => series.metric === metric)?.points ?? [];
      return [...points].sort((a, b) => Math.abs(a.time - time) - Math.abs(b.time - time))[0]?.average;
    });
    return { at, cpu, memory, processes: asProcesses(at) };
  });
  // Read once: the list says which of them ended since, and does not follow them.
  const [running, setRunning] = useState<ReadonlySet<string> | null>(null);
  const arrived = usePick(connection, ({ live }) => live.processes.length > 0);
  if (arrived && running === null) {
    setRunning(new Set(connection.state.live.processes.map((one) => `${one.pid} ${one.started}`)));
  }

  if (!data) return error ? <Says text={cleanText(error, 300)} onRetry={reload} /> : <Waiting state={frame} />;

  const { at, processes } = data;
  const rows = rowsOfProcesses(processes, sort);
  return (
    <SheetList
      data={rows}
      keyExtractor={(row) => row.key}
      above={
        <>
          <Headline
            name={`${day(time)}, ${clock(time)}`}
            value={count(at.exact ? processes.length : rows.length)}
            unit={at.exact ? 'processes' : 'apps'}
          >
            {data.cpu === undefined ? null : <SmallFigure value={share(data.cpu)} label="CPU" />}
            {data.memory === undefined ? null : <SmallFigure value={share(data.memory)} label="memory" />}
          </Headline>
          <Chips label="Sort by" options={SORTS} value={sort} onChange={setSort} />
        </>
      }
      empty={<Says text="Nothing was recorded at this moment." />}
      renderItem={({ item }) => {
        const [first] = item.processes;
        const { pid, started, name, container, service, user } = first!;
        const ended = at.exact && running !== null && !item.processes.some((one) => running.has(`${one.pid} ${one.started}`));
        const { value, other } = shownValues(item.use, sort);
        return (
          <Line
            name={name}
            inside={container ?? service}
            title={clean(name)}
            second={`${clean(container ?? (service === null ? user : shortService(service)))}${ended ? ', ended since' : ''}`}
            value={value}
            other={other}
            pid={at.exact && !ended && item.processes.length === 1 ? pid : null}
            started={started}
            time={time}
          />
        );
      }}
    />
  );
}

const Line = memo(function Line({
  name,
  inside,
  title,
  second,
  value,
  other,
  pid,
  started,
  time,
}: {
  name: string;
  inside: string | null;
  title: string;
  second: string;
  value: string;
  other: string;
  /** Of one that still runs and can be opened. Null opens what was recorded of its program. */
  pid: number | null;
  started: number;
  time: number;
}) {
  const open = useOpenPage();
  return (
    <ProcessRow
      name={name}
      inside={inside}
      title={title}
      second={second}
      value={value}
      other={other}
      onPress={() =>
        pid === null
          ? open('app', { name: appName(name), span: 'Day', time: String(time) })
          : open('process', { pid: String(pid), started: String(started), name })
      }
    />
  );
});
