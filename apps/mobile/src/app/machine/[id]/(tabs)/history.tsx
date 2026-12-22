import { useRouter } from 'expo-router';
import { useState } from 'react';
import { FlatList, Pressable, ScrollView, StyleSheet, View } from 'react-native';
import type { HistoryQuery, Metric, ProcessUsage, Series, TimeRange, UsageTotal } from '@pocketop/protocol';

import { bytes, celsius, cpuTime, moment, percentage, rate } from '@/lib/format';
import { combine, RANGES } from '@/lib/series';
import { useMachineState } from '@/machines';
import { Chart, type ChartLine } from '@/ui/graph';
import { Bar, Card, Choice, Icon, IconButton, Notice, styles as shared, Text } from '@/ui/kit';
import { ConnectionNote, useAnswer, useEntry } from '@/ui/machine';
import { useNow } from '@/ui/now';
import { useColors } from '@/ui/theme';

/** About one point for every few pixels of a phone. */
const POINTS = 150;

type ChartKind = {
  title: string;
  scale: 'percent' | 'bytes' | 'number';
  format: (value: number) => string;
  lines: { name: string; metric: Metric; how: 'sum' | 'max' }[];
};

const CHARTS: ChartKind[] = [
  {
    title: 'CPU',
    scale: 'percent',
    format: percentage,
    lines: [{ name: 'CPU', metric: 'cpu.used_percent', how: 'max' }],
  },
  {
    title: 'Memory',
    scale: 'percent',
    format: percentage,
    lines: [{ name: 'Memory', metric: 'memory.used_percent', how: 'max' }],
  },
  {
    title: 'Network',
    scale: 'bytes',
    format: rate,
    lines: [
      { name: 'Down', metric: 'network.down_rate', how: 'sum' },
      { name: 'Up', metric: 'network.up_rate', how: 'sum' },
    ],
  },
  {
    title: 'Disk activity',
    scale: 'bytes',
    format: rate,
    lines: [
      { name: 'Read', metric: 'disk.read_rate', how: 'sum' },
      { name: 'Write', metric: 'disk.write_rate', how: 'sum' },
    ],
  },
  {
    title: 'Fullest disk',
    scale: 'percent',
    format: percentage,
    lines: [{ name: 'Fullest disk', metric: 'disk.used_percent', how: 'max' }],
  },
  {
    title: 'GPU',
    scale: 'percent',
    format: percentage,
    lines: [{ name: 'GPU', metric: 'gpu.used_percent', how: 'max' }],
  },
  {
    title: 'Hottest sensor',
    scale: 'number',
    format: celsius,
    lines: [{ name: 'Hottest sensor', metric: 'temperature.celsius', how: 'max' }],
  },
  {
    title: 'Battery',
    scale: 'percent',
    format: percentage,
    lines: [{ name: 'Battery', metric: 'battery.percent', how: 'max' }],
  },
];

const METRICS = CHARTS.flatMap(({ lines }) => lines.map(({ metric }) => metric));

const TOTALS = {
  CPU: { by: (app: UsageTotal) => app.cpuMs, text: (app: UsageTotal) => cpuTime(app.cpuMs) },
  Memory: { by: (app: UsageTotal) => app.memoryAverage, text: (app: UsageTotal) => bytes(app.memoryAverage) },
  Network: {
    by: (app: UsageTotal) => app.downBytes + app.upBytes,
    text: (app: UsageTotal) => bytes(app.downBytes + app.upBytes),
  },
  Disk: {
    by: (app: UsageTotal) => app.readBytes + app.writtenBytes,
    text: (app: UsageTotal) => bytes(app.readBytes + app.writtenBytes),
  },
};
type Total = keyof typeof TOTALS;

type RangeName = (typeof RANGES)[number]['name'];
const rangeEndingNow = (name: RangeName): TimeRange => {
  const to = Date.now();
  return { from: to - RANGES.find((range) => range.name === name)!.ms, to };
};

export default function History() {
  const { machine, connection } = useEntry();
  const router = useRouter();
  const state = useMachineState(connection);
  const online = state.status === 'online';
  const [name, setName] = useState<RangeName>('Hour');
  const [range, setRange] = useState(() => rangeEndingNow('Hour'));
  const [selected, setSelected] = useState<number | null>(null);
  const [total, setTotal] = useState<Total>('CPU');

  const show = (next: RangeName) => {
    setName(next);
    setRange(rangeEndingNow(next));
    setSelected(null);
  };

  const key = `${range.from}-${range.to}`;
  const history = useAnswer(key, online, async () => {
    const query: HistoryQuery = { range, points: POINTS, metrics: METRICS };
    // With its range, because the charts stay until the next answer is here.
    return { range, series: await connection.history(query) };
  });
  const usage = useAnswer(key, online, () => connection.usage(range));

  const { by, text } = TOTALS[total];
  const apps = (usage.data ?? []).filter((app) => by(app) > 0).sort((a, b) => by(b) - by(a));
  const most = apps[0] ? by(apps[0]) : 1;

  return (
    <View style={shared.grow}>
      <View style={styles.header}>
        <Choice label="Range" options={RANGES.map((range) => range.name)} value={name} onChange={show} />
      </View>
      <FlatList
        data={apps}
        keyExtractor={(app) => app.name}
        renderItem={({ item }) => (
          <AppRow
            name={item.name}
            text={text(item)}
            share={by(item) / most}
            onPress={() =>
              router.push({
                pathname: '/machine/[id]/app',
                params: { id: machine.fingerprint, name: item.name, from: range.from, to: range.to },
              })
            }
          />
        )}
        contentContainerStyle={styles.list}
        refreshing={history.loading && history.data !== null}
        onRefresh={() => show(name)}
        ListHeaderComponent={
          <View style={styles.header}>
            {online ? null : <ConnectionNote state={state} empty={history.data === null} />}
            {history.error ? <Notice icon="error" title="The history did not arrive" text={history.error} /> : null}
            {history.data ? (
              <Charts {...history.data} selected={selected} onSelect={setSelected} />
            ) : history.loading ? (
              <Notice busy title="Reading the history…" />
            ) : null}
            {usage.data ? (
              <>
                <Text size="title" accessibilityRole="header" style={styles.title}>
                  What used the most
                </Text>
                <Choice
                  label="Order apps by"
                  options={Object.keys(TOTALS) as Total[]}
                  value={total}
                  onChange={setTotal}
                />
                <Text size="small" color="muted" style={styles.title}>
                  Tap an app to see which addresses it talked to.
                </Text>
              </>
            ) : null}
          </View>
        }
        ListEmptyComponent={
          usage.error ? (
            <Notice icon="error" title="The totals did not arrive" text={usage.error} />
          ) : usage.data ? (
            <Notice title="Nothing was recorded" text="Pocketop measured none of this in this range." />
          ) : undefined
        }
      />
      {history.data && selected !== null ? (
        <Moment time={selected} times={timesOf(history.data.series)} onSelect={setSelected} />
      ) : null}
    </View>
  );
}

/** The moments that have data, from the line that always exists. */
const timesOf = (series: Series[]) =>
  (series.find(({ metric }) => metric === 'cpu.used_percent') ?? series[0])?.points.map(({ time }) => time) ?? [];

function Charts({
  range,
  series,
  selected,
  onSelect,
}: {
  range: TimeRange;
  series: Series[];
  selected: number | null;
  onSelect: (time: number) => void;
}) {
  const now = useNow();
  const charts = CHARTS.map((chart) => ({
    ...chart,
    lines: chart.lines.map(
      ({ name, metric, how }, index): ChartLine => ({
        name,
        color: index === 0 ? 'first' : 'second',
        points: combine(
          series.filter((one) => one.metric === metric),
          how,
        ),
      }),
    ),
  })).filter(({ lines }) => lines.some(({ points }) => points.length > 0));

  if (charts.length === 0) {
    return (
      <Notice
        icon="history"
        title="Nothing was recorded"
        text="Pocketop did not run on the machine in this time, or the data has expired."
      />
    );
  }

  return (
    <>
      <Text size="small" color="muted" style={styles.title}>
        The line is the average, the shade above it the peak. Tap a chart to see what ran at that moment.
      </Text>
      <Card>
        {charts.map(({ title, scale, format, lines }) => (
          <Chart
            key={title}
            title={title}
            lines={lines}
            range={range}
            scale={scale}
            format={format}
            selected={selected}
            onSelect={onSelect}
          />
        ))}
        <View style={shared.between}>
          <Text size="small" color="muted">
            {moment(range.from, now)}
          </Text>
          <Text size="small" color="muted">
            {moment(range.to, now)}
          </Text>
        </View>
      </Card>
    </>
  );
}

const TOP = 20;

/** What ran at one moment. Stays at the bottom, in reach of the thumb, while the charts scroll. */
function Moment({
  time,
  times,
  onSelect,
}: {
  time: number;
  times: number[];
  onSelect: (time: number | null) => void;
}) {
  const { connection } = useEntry();
  const colors = useColors();
  const now = useNow();
  const { status } = useMachineState(connection);
  const { data, error, loading } = useAnswer(String(time), status === 'online', () => connection.processesAt(time));
  const before = times.findLast((other) => other < time);
  const after = times.find((other) => other > time);

  const length = data ? Math.max(1, data.range.to - data.range.from) : 1;
  const usage = (process: ProcessUsage) => (process.cpuMs / length) * 100;
  const busiest = [...(data?.processes ?? [])].sort((a, b) => b.cpuMs - a.cpuMs || b.memory - a.memory).slice(0, TOP);

  return (
    <View style={[styles.moment, { backgroundColor: colors.surface, borderColor: colors.line }]}>
      <View style={shared.row}>
        <IconButton
          name="chevron_left"
          label="Earlier"
          disabled={before === undefined}
          onPress={() => onSelect(before ?? null)}
        />
        <View style={shared.grow} accessible accessibilityLiveRegion="polite">
          <Text size="title" style={shared.center}>
            {moment(time, now)}
          </Text>
          {data && !data.exact ? (
            <Text size="small" color="muted" style={shared.center}>
              Average of {Math.max(1, Math.round(length / 60_000))} min, finer data has expired
            </Text>
          ) : null}
        </View>
        <IconButton
          name="chevron_right"
          label="Later"
          disabled={after === undefined}
          onPress={() => onSelect(after ?? null)}
        />
        <IconButton name="close" label="Clear the selected moment" onPress={() => onSelect(null)} />
      </View>
      <ScrollView contentContainerStyle={styles.ran}>
        {error ? (
          <Text color="muted">{error}</Text>
        ) : !data ? (
          <Text color="muted">{loading ? 'Reading what ran…' : 'Not connected.'}</Text>
        ) : busiest.length === 0 ? (
          <Text color="muted">No processes were recorded at this moment.</Text>
        ) : (
          busiest.map((process) => (
            <View key={`${process.pid} ${process.started}`} accessible style={[shared.row, loading && styles.old]}>
              <Text numberOfLines={1} style={shared.grow}>
                {process.name}
              </Text>
              <Text style={styles.number}>{percentage(usage(process))}</Text>
              <Text color="muted" style={styles.number}>
                {bytes(process.memory)}
              </Text>
            </View>
          ))
        )}
      </ScrollView>
    </View>
  );
}

function AppRow({
  name,
  text,
  share,
  onPress,
}: {
  name: string;
  text: string;
  share: number;
  onPress: () => void;
}) {
  const colors = useColors();
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={`${name}, ${text}`}
      accessibilityHint="Shows the addresses it talked to"
      android_ripple={{ color: colors.ripple }}
      onPress={onPress}
      style={styles.app}
    >
      <View style={shared.between}>
        <Text numberOfLines={1} style={shared.grow}>
          {name}
        </Text>
        <Text>{text}</Text>
        <Icon name="chevron_right" size={20} />
      </View>
      <Bar percent={share * 100} />
    </Pressable>
  );
}

const styles = StyleSheet.create({
  header: { padding: 12, gap: 12 },
  list: { paddingBottom: 16 },
  title: { paddingHorizontal: 4 },
  moment: {
    maxHeight: 264,
    borderTopLeftRadius: 16,
    borderTopRightRadius: 16,
    borderWidth: StyleSheet.hairlineWidth,
    paddingTop: 4,
  },
  ran: { paddingHorizontal: 16, paddingBottom: 16, gap: 8 },
  number: { minWidth: 64, textAlign: 'right' },
  old: { opacity: 0.5 },
  app: { paddingHorizontal: 16, paddingVertical: 8, gap: 6 },
});
