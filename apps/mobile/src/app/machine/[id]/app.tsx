// What one app used in a stretch of time: over time, with which addresses, and in which processes.
import { useLocalSearchParams } from 'expo-router';
import { useState } from 'react';
import { StyleSheet, View } from 'react-native';
import type { Run, UsageTotal } from '@pocketop/protocol';
import { placeName } from '@pocketop/client/addresses.ts';
import { aboutProgram } from '@pocketop/client/alert-me.ts';
import { clean, cleanText } from '@pocketop/client/check.ts';
import { gaps } from '@pocketop/client/events.ts';
import { clock, cpuHours, date, dates, share, size, weekday } from '@pocketop/client/format.ts';
import { sum } from '@pocketop/client/live.ts';
import { appName, gapWords, momentText, ticksOf } from '@pocketop/client/measures.ts';
import { PAST_SPANS, shifted, windowOf, type PastSpan } from '@pocketop/client/past.ts';
import type { Measure } from '@pocketop/client/programs.ts';
import { shortService } from '@pocketop/client/running.ts';

import { numberOf } from '@/lib/links';
import { AlertMe } from '@/ui/alert-me';
import { Chips, IconButton, Segments } from '@/ui/button';
import { Stage } from '@/ui/fold';
import { RecordedGraph } from '@/ui/graphs/recorded';
import { useAnswer, useEntry } from '@/ui/machine';
import { useNow } from '@/ui/now';
import { MachinePage } from '@/ui/page';
import { useOpenPage } from '@/ui/program-rows';
import { drawUse } from '@/ui/recorded-use';
import { FactRow, ListRow, SectionTitle } from '@/ui/rows';
import { Sheet } from '@/ui/sheet';
import { Headline } from '@/ui/stage';
import { space } from '@/ui/theme';
import { useFrame } from '@/ui/use-live';
import { TitleOfTwoColumns, TwoValuesRow } from '@/ui/values';
import { Says, Waiting } from '@/ui/waiting';

const CHIPS = ['CPU time', 'Memory', 'Disk', 'Data'] as const;
type Chip = (typeof CHIPS)[number];
const MEASURE: Record<Chip, Measure> = { 'CPU time': 'cpu', Memory: 'memory', Disk: 'disk', Data: 'network' };
const POINTS: Record<PastSpan, number> = { Day: 288, Week: 336, Month: 240, Year: 365 };
const ADDRESSES = 5;
const RUNS = 5;
/** The processes that are asked for at once. */
const MOST_RUNS = 100;

export default function App() {
  const params = useLocalSearchParams<{ name?: string; span?: string; time?: string }>();
  const name = appName(params.name ?? '');
  const { connection } = useEntry();
  const frame = useFrame(connection);
  const open = useOpenPage();
  const now = useNow();
  const [span, setSpan] = useState<PastSpan>(PAST_SPANS.find((one) => one === params.span) ?? 'Week');
  const [end, setEnd] = useState(() => {
    const time = numberOf(params.time);
    if (time === null || time >= now - 600_000) return null;
    // Around the moment that the link names.
    const after = time + (windowOf(span, null, now).to - windowOf(span, null, now).from) / 2;
    return after >= now ? null : after;
  });
  const [chip, setChip] = useState<Chip>('CPU time');
  const [all, setAll] = useState(false);
  const [rested, setRested] = useState<{ of: string; time: number } | null>(null);

  const turn = end === null ? Math.floor(now / 300_000) : 0;
  const key = `${name} ${span} ${end}`;
  const { data, error, reload } = useAnswer(`app ${key} ${turn}`, frame.status === 'online', async () => {
    const range = windowOf(span, end, Date.now());
    const older = connection.state.tooOldFor;
    const [totals, addresses, series, runs, events] = await Promise.all([
      connection.usage(range),
      connection.usage(range, name),
      older.includes('usageOver')
        ? []
        : connection.usageOver({ range, by: 'app', names: [name], points: POINTS[span] }),
      older.includes('runs') ? ([] as Run[]) : connection.runs(range, name, MOST_RUNS),
      connection.events(range, 500, ['agent']),
    ]);
    const points = series[0]?.points ?? [];
    const traffic = (one: UsageTotal) => one.downBytes + one.upBytes;
    const most = addresses.filter((one) => traffic(one) > 0).sort((a, b) => traffic(b) - traffic(a)).slice(0, ADDRESSES);
    // What the app is shows in the processes of its busiest step, also when it does not run now.
    const busiest = [...points].sort((a, b) => b.cpuMs - a.cpuMs)[0];
    const [names, then] = await Promise.all([
      older.includes('names')
        ? new Map<string, string>()
        : connection.names(most.map((one) => one.name)).catch(() => new Map<string, string>()),
      busiest ? connection.processesAt(Math.round(busiest.time + busiest.lasting / 2)).catch(() => null) : null,
    ]);
    const process = then?.processes.find((one) => appName(one.name) === name);
    return {
      key,
      range,
      points,
      events,
      runs,
      total: totals.find((one) => one.name === name) ?? null,
      cpu: sum(totals, (one) => one.cpuMs),
      addresses: most.map((one) => ({ ...one, shown: names.get(one.name) ?? one.name })),
      service: process?.service ?? null,
      user: process?.user ?? null,
    };
  });
  const found = data?.key === key ? data : null;

  const total = found?.total ?? null;
  const range = found?.range ?? windowOf(span, end, now);
  const when = span === 'Day' && end === null ? 'the last 24 hours' : dates(range.from, range.to);
  const value = !total
    ? '–'
    : chip === 'CPU time'
      ? cpuHours(total.cpuMs)
      : chip === 'Memory'
        ? size(total.memoryAverage)
        : chip === 'Disk'
          ? size(total.readBytes + total.writtenBytes)
          : size(total.downBytes + total.upBytes);
  const below =
    chip === 'CPU time' && total && found && found.cpu > 0
      ? `${share((total.cpuMs / found.cpu) * 100)} of all, ${when}`
      : chip === 'Memory'
        ? `On average, ${when}`
        : when.charAt(0).toUpperCase() + when.slice(1);

  return (
    <MachinePage title={clean(name)} state={frame}>
      <Stage>
        <View style={styles.spans}>
          <Segments
            label="Span"
            options={PAST_SPANS}
            value={span}
            onChange={(next) => {
              setSpan(next);
              setEnd(null);
            }}
          />
        </View>
        <Headline name={chip} value={value} below={below}>
          <View style={styles.arrows}>
            <IconButton icon="earlier" label={`One ${span.toLowerCase()} earlier`} onPress={() => setEnd(shifted(span, end, -1, Date.now()))} />
            <IconButton icon="next" label={`One ${span.toLowerCase()} later`} off={end === null} onPress={() => setEnd(shifted(span, end, 1, Date.now()))} />
          </View>
        </Headline>
        {found && found.points.length > 0 ? (
          <Graph
            span={span}
            data={found}
            measure={MEASURE[chip]}
            rested={rested?.of === key ? rested.time : null}
            onRest={(time) => setRested({ of: key, time })}
          />
        ) : !found && !error && frame.status === 'online' ? (
          <View accessible accessibilityLabel="Reading" style={styles.wait} />
        ) : null}
        <Chips label="What the graph shows" options={CHIPS} value={chip} onChange={setChip} />
      </Stage>
      {!found && !error ? (
        <Waiting state={frame} />
      ) : (
        <Sheet>
          {error && !found ? <Says text={cleanText(error, 300)} onRetry={reload} /> : null}
          {found && !total ? <Says text="Nothing was recorded for it in this time." /> : null}
          {total ? (
            <View>
              <SectionTitle title={`In this ${span.toLowerCase()}`} />
              <FactRow
                name="Memory"
                value={`${size(total.memoryAverage)}, at most ${size(total.memoryPeak)}`}
                onPress={() => setChip('Memory')}
              />
              <FactRow
                name="Disk"
                value={`${size(total.readBytes)} read, ${size(total.writtenBytes)} written`}
                onPress={() => setChip('Disk')}
              />
              <FactRow
                name="Data"
                value={`${size(total.upBytes)} sent, ${size(total.downBytes)} received`}
                onPress={() => setChip('Data')}
              />
            </View>
          ) : null}
          {found && found.addresses.length > 0 ? (
            <View>
              <TitleOfTwoColumns title="Addresses" first="Received" last="Sent" keys={false} />
              {found.addresses.map((address) => (
                <TwoValuesRow
                  key={address.name}
                  title={clean(address.shown)}
                  second={placeName(address.name) ?? undefined}
                  first={size(address.downBytes)}
                  last={size(address.upBytes)}
                  columns={['received', 'sent']}
                />
              ))}
            </View>
          ) : null}
          {found && found.runs.length > 0 ? (
            <View>
              <TitleOfTwoColumns title="Processes" first="CPU time" last="Memory" keys={false} />
              {found.runs.slice(0, all ? MOST_RUNS : RUNS).map((run) => (
                <TwoValuesRow
                  key={`${run.pid} ${run.started}`}
                  title={ranFor(run, now)}
                  second={`Process ${run.pid}`}
                  first={cpuHours(run.cpuMs)}
                  last={size(run.memoryPeak)}
                  columns={['CPU time', 'memory']}
                  onPress={() =>
                    run.ended === null
                      ? open('process', { pid: String(run.pid), started: String(Math.floor(run.started / 1000)), name })
                      : open('history', { time: String(Math.round((run.started + run.ended) / 2)) })
                  }
                />
              ))}
              {!all && found.runs.length > RUNS ? (
                <ListRow icon="running" title={`All ${found.runs.length} processes`} onPress={() => setAll(true)} />
              ) : null}
            </View>
          ) : null}
          {found && (found.service || found.user) ? (
            <View>
              <SectionTitle title="This app" />
              {found.service ? (
                <FactRow
                  name="Service"
                  value={clean(shortService(found.service))}
                  onPress={() => open('service', { name: found.service! })}
                />
              ) : null}
              {found.user ? <FactRow name="User" value={clean(found.user)} /> : null}
            </View>
          ) : null}
          {total ? (
            <AlertMe
              about={clean(name)}
              second="When it stops, or needs too much"
              state={frame}
              wishes={() => aboutProgram(name)}
            />
          ) : null}
        </Sheet>
      )}
    </MachinePage>
  );
}

/** `Wed 02:00 to 03:40`, `Wed 08:02 to now`. */
function ranFor({ started, ended }: Pick<Run, 'started' | 'ended'>, now: number): string {
  const at = (time: number) => `${now - time < 6 * 86_400_000 ? weekday(time) : date(time)} ${clock(time)}`;
  if (ended === null) return `${at(started)} to now`;
  return `${at(started)} to ${ended - started < 86_400_000 ? clock(ended) : at(ended)}`;
}

type Found = {
  range: { from: number; to: number };
  points: Parameters<typeof drawUse>[0];
  events: Parameters<typeof gaps>[0];
};

function Graph({
  span,
  data,
  measure,
  rested,
  onRest,
}: {
  span: PastSpan;
  data: Found;
  measure: Measure;
  rested: number | null;
  onRest: (time: number) => void;
}) {
  const { range, points, events } = data;
  const drawing = drawUse(points, measure);
  const { samples } = drawing;
  const off = gaps(events, points.map(({ time }) => ({ time, average: 0, peak: 0 })));
  // The highest moment, until a finger rests on another one.
  const peak = samples.reduce((best, one) => ((one.values[0] ?? -1) > (best.values[0] ?? -1) ? one : best), samples[0]!);
  return (
    <RecordedGraph
      ground="stage"
      range={range}
      samples={samples}
      top={drawing.top}
      scale={drawing.scale}
      {...ticksOf(span, range)}
      moment={rested ?? peak.time}
      format={(time) => {
        const sample = samples.find((one) => one.time === time)!;
        return [momentText(span, time), sample.values[0] === null ? '–' : drawing.value(sample)];
      }}
      onMoment={() => {}}
      onRest={onRest}
      gaps={off.map((gap) => ({ from: gap.from, to: gap.to, ...gapWords(gap, range.to) }))}
      label="What the app used over time"
    />
  );
}

const styles = StyleSheet.create({
  spans: { paddingHorizontal: space.margin, paddingTop: space.inner },
  arrows: { flexDirection: 'row', alignSelf: 'center' },
  wait: { height: 220 },
});
