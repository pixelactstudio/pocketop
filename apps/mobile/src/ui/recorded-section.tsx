// The group "Recorded" of a sheet: a span of time, two figures about it, its graph with a chosen
// moment, and what ran then. For every page of something that is measured.
import { useRouter } from 'expo-router';
import { useState, type ReactNode } from 'react';
import { StyleSheet, View } from 'react-native';
import type { Point, TimeRange } from '@pocketop/protocol';
import { gapAt, gaps, type Gap } from '@pocketop/client/events.ts';
import { clock, dates, day, month } from '@pocketop/client/format.ts';
import {
  gapSentence,
  gapWords,
  momentText,
  ticksOf,
  topApps,
  topTotals,
  type By,
  type SpanName,
} from '@pocketop/client/measures.ts';
import { summary } from '@pocketop/client/range.ts';
import { RANGES } from '@pocketop/client/series.ts';

import { Segments } from './button.tsx';
import { KeyLine, TwoFigures, type FigureOfRange, type KeyColor } from './graphs/frame.tsx';
import type { Sample } from './graphs/path.ts';
import { RecordedGraph, type LineColor } from './graphs/recorded.tsx';
import { useAnswer, useEntry } from './machine.tsx';
import { useNow } from './now.ts';
import { ListRow, SectionTitle } from './rows.tsx';
import { space, type Color } from './theme.ts';
import { usePick } from './use-live.ts';
import { Says } from './waiting.tsx';

export type { By, SpanName };

export type Span = {
  name: SpanName;
  range: TimeRange;
  /** Between two points of the graph. */
  step: number;
  /** How many points to ask for. */
  points: number;
};

/** How to show one answer. */
export type Drawing = {
  /** In the order of time. With `layers`, the largest part first and the rest last. */
  samples: Sample[];
  top: number;
  bottom?: number;
  kind?: 'lines' | 'layers' | 'bars';
  colors?: readonly LineColor[];
  scale: { upper: string; middle?: string; lower?: string };
  /** What the graph says at one of its samples. */
  value: (sample: Sample) => string;
  figures?: readonly [FigureOfRange, FigureOfRange];
  keys?: readonly { color: KeyColor; name: string }[];
  limit?: { value: number; label?: string };
  barColor?: (time: number) => Color;
  /** What one bar stands for, such as an hour. Its sample is then in the middle of that time. */
  lasting?: number;
  /** When the graph shows another range than the one that was asked for, such as whole days. */
  range?: TimeRange;
  /** Times without values that the events of the machine do not tell, such as a sleeping card. */
  gaps?: Gap[];
};

const HOUR = 3_600_000;
const POINTS = 240;
const SPANS = RANGES.map(({ name }) => name);

/** How high a sample reaches: the sum of its layers, or the highest of its lines. */
const heightOf = ({ values }: Sample, layers: boolean) =>
  values.reduce<number>((high, value) => (layers ? high + (value ?? 0) : Math.max(high, value ?? 0)), 0);
const hasValue = ({ values }: Sample) => values.some((value) => value !== null);

/** "Average" and "Peak" of the points of one curve. */
export function figuresOf(
  points: Point[],
  text: (value: number) => string,
  names: readonly [string, string] = ['Average', 'Peak'],
): [FigureOfRange, FigureOfRange] | undefined {
  const found = summary(points);
  if (!found) return undefined;
  return [
    { name: names[0], value: text(found.average) },
    { name: names[1], value: text(found.peak) },
  ];
}

export function RecordedSection<T>({
  id,
  load,
  draw,
  by,
  label,
  initial = 'Day',
  title: heading = 'Recorded',
  children,
}: {
  /** Such as "Recorded for every ffmpeg". */
  title?: string;
  /** Names what is asked for. A change asks again. */
  id: string;
  load: (span: Span) => Promise<T>;
  /** Only from what `load` gave, because that can still be the answer before. */
  draw: (data: T, span: Span) => Drawing;
  /** What the row "What ran at …" names first. */
  by: By;
  /** What the graph shows, in words. */
  label: string;
  initial?: SpanName;
  /** Above the spans, such as chips of the sensors. */
  children?: ReactNode;
}) {
  const router = useRouter();
  // From the machine and not from the route: beside a tab the page has no route of its own.
  const { connection, machine } = useEntry();
  const online = usePick(connection, ({ status }) => status === 'online');
  const [name, setName] = useState<SpanName>(initial);
  const now = useNow();
  const ms = RANGES.find((range) => range.name === name)!.ms;
  // Asks again when so much time has passed that the graph has moved.
  const turn = Math.floor(now / Math.max(60_000, ms / POINTS));
  const { data, error } = useAnswer(`recorded ${id} ${name} ${turn}`, online, async () => {
    const range = { from: Date.now() - ms, to: Date.now() };
    const span: Span = { name, range, step: ms / POINTS, points: POINTS };
    const [values, events] = await Promise.all([load(span), connection.events(range, 500, ['agent']).catch(() => [])]);
    return { values, events, span };
  });

  const drawing = data ? draw(data.values, data.span) : null;
  const samples = drawing?.samples ?? [];
  const known = samples.filter(hasValue);
  const range = data?.span.range;
  const off = data ? gaps(data.events, known.map(({ time }) => ({ time, average: 0, peak: 0 }))) : [];
  // What the machine did not record at all has its own reason.
  const own = drawing?.gaps?.filter((gap) => !off.some((one) => one.from < gap.to && one.to > gap.from)) ?? [];
  const breaks = range ? [...off, ...own].filter((gap) => gap.to > range.from && gap.from < range.to) : [];

  // The highest moment, until a finger rests on another one.
  const layers = drawing?.kind === 'layers';
  const peak = known.reduce<Sample | null>(
    (best, one) => (best && heightOf(best, layers) >= heightOf(one, layers) ? best : one),
    null,
  );
  const [rested, setRested] = useState<{ of: string; time: number } | null>(null);
  const moment = rested?.of === `${id} ${name}` ? rested.time : (peak?.time ?? null);

  const step = data?.span.step ?? 0;
  const lasting = drawing?.lasting;
  // A step of hours holds too much for one reading of the processes.
  const covers = lasting ?? (step >= 6 * HOUR ? step : 0);
  const startOf = (time: number) => time - (lasting ?? 0) / 2;
  const inGap = moment === null ? null : gapAt(breaks, moment);
  const ran = useAnswer(
    moment === null || inGap ? null : `ran ${by} ${moment} ${covers}`,
    online,
    async () =>
      covers
        ? topTotals(await connection.usage({ from: startOf(moment!), to: startOf(moment!) + covers }), by)
        : topApps((await connection.processesAt(moment!)).processes, by),
  );

  const empty = drawing !== null && known.length === 0;
  const shown = drawing?.range ?? data?.span.range;
  /** A moment, or the start of what a bar stands for. */
  const words = (time: number) => {
    const start = startOf(time);
    if (lasting && lasting >= 20 * HOUR) return lasting > 48 * HOUR ? month(start) : day(start);
    return momentText(data!.span.name, start);
  };
  const title = () => {
    const start = startOf(moment!);
    if (covers >= 20 * HOUR) return `What ran ${dates(start, start + covers - 1)}`;
    if (lasting) return `What ran from ${clock(start)} to ${clock(start + lasting)}`;
    return `What ran at ${words(moment!)}`;
  };

  return (
    <View>
      <SectionTitle title={heading} />
      {children}
      {empty && name === initial ? null : (
        <View style={styles.spans}>
          <Segments label="Span" options={SPANS} value={name} onChange={setName} />
        </View>
      )}
      {!drawing || !data ? (
        error || !online ? (
          <Says text={error ?? 'Shows when the machine is back.'} />
        ) : (
          <View accessible accessibilityLabel="Reading" style={styles.wait} />
        )
      ) : empty ? (
        <Says text="Nothing recorded yet. Recording started a moment ago." />
      ) : (
        <>
          {drawing.figures ? (
            <View style={styles.figures}>
              <TwoFigures figures={drawing.figures} />
            </View>
          ) : null}
          {drawing.keys ? <KeyLine entries={drawing.keys} /> : null}
          <RecordedGraph
            range={shown!}
            samples={samples}
            kind={drawing.kind}
            colors={drawing.colors}
            top={drawing.top}
            bottom={drawing.bottom}
            scale={drawing.scale}
            limit={drawing.limit}
            barColor={drawing.barColor}
            {...ticksOf(data.span.name, shown!)}
            moment={moment}
            format={(time) => {
              const sample = samples.find((one) => one.time === time)!;
              return [words(time), hasValue(sample) ? drawing.value(sample) : '–'];
            }}
            onMoment={() => {}}
            onRest={(time) => setRested({ of: `${id} ${name}`, time })}
            gaps={breaks.map((gap) => ({ from: gap.from, to: gap.to, ...gapWords(gap, data.span.range.to) }))}
            label={label}
          />
          {moment === null ? null : (
            <ListRow
              icon="history"
              title={title()}
              second={inGap ? gapSentence(inGap) : ran.data?.join(', ') || (ran.data ? 'Nothing used it' : undefined)}
              onPress={() =>
                router.push({ pathname: '/machine/[id]/history', params: { id: machine.fingerprint, time: String(moment) } })
              }
            />
          )}
        </>
      )}
    </View>
  );
}

const styles = StyleSheet.create({
  spans: { paddingHorizontal: space.margin, paddingTop: 4, paddingBottom: 16 },
  figures: { paddingBottom: space.inner },
  // As high as figures and graph, so that nothing jumps when they arrive.
  wait: { height: 340 },
});
