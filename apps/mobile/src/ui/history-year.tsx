// The year of the tab History: a square for each day, the days of one month large, and what stands
// out.
import { useState, type ReactNode } from 'react';
import { StyleSheet, View } from 'react-native';
import type { Metric } from '@pocketop/protocol';
import { cleanText } from '@pocketop/client/check.ts';
import { inSteps } from '@pocketop/client/fired.ts';
import { date, dates, energy, heat, month, share, size, sizeParts, type Scale } from '@pocketop/client/format.ts';
import { inUnit } from '@pocketop/client/measures.ts';
import { levelOf, stepsOf } from '@pocketop/client/past.ts';
import { averageOf, daysOf, factsOf, YEAR_STEP, type Day } from '@pocketop/client/range.ts';
import { combine } from '@pocketop/client/series.ts';

import { useSettings } from '../settings.ts';
import { Chips, IconButton } from './button.tsx';
import { Stage } from './fold.tsx';
import { DayCell, SmallMonth, Steps, type Level } from './graphs/days.tsx';
import { UsedMost } from './history-summary.tsx';
import { useAnswer, useEntry } from './machine.tsx';
import { useNow } from './now.ts';
import { useForm } from './panes.ts';
import { FactRow, SectionTitle } from './rows.tsx';
import { Halves, Sheet } from './sheet.tsx';
import { Headline } from './stage.tsx';
import { Text } from './text.tsx';
import { space } from './theme.ts';
import { useFrame } from './use-live.ts';
import { Says } from './waiting.tsx';

const SHOWN = ['CPU', 'Memory', 'Data', 'Power', 'Temperature'] as const;
type Shown = (typeof SHOWN)[number];

type Kind = {
  metrics: Metric[];
  how: 'average' | 'sum';
  title: string;
  words: (value: number, scale: Scale) => string;
  /** Where the steps of blue begin. Without, the fifths of the year. */
  steps?: [number, number, number, number];
};

const KINDS: Record<Shown, Kind> = {
  CPU: { metrics: ['cpu.used_percent'], how: 'average', title: 'CPU, average of a day', words: share, steps: [10, 15, 20, 30] },
  Memory: { metrics: ['memory.used_percent'], how: 'average', title: 'Memory, average of a day', words: share, steps: [30, 45, 60, 75] },
  Data: { metrics: ['network.down_rate', 'network.up_rate'], how: 'sum', title: 'Data of a day', words: size },
  // Watts added up over time are joules.
  Power: { metrics: ['cpu.watts', 'gpu.watts'], how: 'sum', title: 'Energy of a day', words: (joules) => energy(joules / 3.6e6) },
  Temperature: { metrics: ['temperature.celsius'], how: 'average', title: 'Hottest sensor, average of a day', words: heat },
};

const WEEKDAYS = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];
/** Of the first of a month, Monday is 0. */
const startOf = (year: number, place: number) => (new Date(year, place, 1).getDay() + 6) % 7;

/** What the legend says below each step of blue. */
function legend(shown: Shown, steps: number[], scale: Scale): [string, string, string, string, string] {
  const [a, b, c, d] = steps as [number, number, number, number];
  if (shown === 'CPU' || shown === 'Memory') return ['less', share(a).slice(0, -1), share(b).slice(0, -1), share(c).slice(0, -1), share(d)];
  if (shown === 'Data') {
    const { unit } = sizeParts(d);
    return ['less', inUnit(a, unit), inUnit(b, unit), inUnit(c, unit), `${inUnit(d, unit)} ${unit}`];
  }
  if (shown === 'Power') {
    const kwh = (joules: number) => (joules / 3.6e6).toFixed(joules < 3.6e7 ? 1 : 0);
    return ['less', kwh(a), kwh(b), kwh(c), `${kwh(d)} kWh`];
  }
  const degrees = (celsius: number) => heat(celsius, scale).split(' ')[0]!;
  return ['less', degrees(a), degrees(b), degrees(c), heat(d, scale)];
}

export function Year({
  above,
  oldest,
  onDay,
}: {
  /** Stands on the stage above the year. */
  above: ReactNode;
  oldest: number | null;
  onDay: (day: number) => void;
}) {
  const { connection } = useEntry();
  const frame = useFrame(connection);
  const { scale } = useSettings();
  const now = useNow();
  const table = useForm().form === 'table';
  const current = new Date(now).getFullYear();
  const [year, setYear] = useState(current);
  const [shown, setShown] = useState<Shown>('CPU');
  const [picked, setPicked] = useState<number | null>(null);
  const place = picked ?? (year === current ? new Date(now).getMonth() : 11);
  const kind = KINDS[shown];
  const { data, error, reload } = useAnswer(
    `year ${year} ${shown} ${Math.floor(now / 1_800_000)}`,
    frame.status === 'online',
    async () => {
      const range = { from: new Date(year, 0, 1).getTime(), to: Math.min(new Date(year + 1, 0, 1).getTime(), Date.now()) };
      const series = await inSteps((query) => connection.history(query), kind.metrics, range, YEAR_STEP);
      const points = combine(series, shown === 'Temperature' ? 'max' : 'sum');
      return { year, shown, range, days: daysOf(points, range, kind.how, YEAR_STEP) };
    },
  );
  const found = data && data.year === year && data.shown === shown ? data : null;
  const days = found?.days ?? [];
  const values = days.flatMap(({ value }) => (value === null ? [] : [value]));
  const steps = kind.steps ?? stepsOf(values);
  const first = days.find(({ value }) => value !== null)?.time ?? Infinity;
  const byTime = new Map(days.map((one) => [one.time, one.value]));

  const levelAt = (time: number): Level => {
    if (time < first || time > now) return 'ahead';
    const value = byTime.get(time);
    return value === null || value === undefined ? 'off' : levelOf(value, steps);
  };
  const months = Array.from({ length: 12 }, (_, month) => {
    const times = Array.from({ length: new Date(year, month + 1, 0).getDate() }, (_, day) =>
      new Date(year, month, day + 1).getTime(),
    );
    const average = averageOf(times.map((time): Day => ({ time, value: byTime.get(time) ?? null })));
    return { times, start: startOf(year, month), average, name: new Date(year, month, 1).getTime() };
  });
  const chosen = months[place]!;
  const facts = found ? factsOf(days, now) : null;
  const words = (value: number) => kind.words(value, scale);
  const cells: (number | null)[] = [...Array.from({ length: chosen.start }, () => null), ...chosen.times];
  const weeks = Array.from({ length: Math.ceil(cells.length / 7) }, (_, week) =>
    Array.from({ length: 7 }, (_, day) => cells[week * 7 + day] ?? null),
  );
  const fact = (name: string, day: Day | null) =>
    day?.value === null || day === null ? null : (
      <FactRow name={name} value={`${date(day.time)}, ${words(day.value)}`} onPress={() => onDay(day.time)} />
    );
  const off = facts?.off[0];

  const headline = (
    <Headline name={kind.title} value={String(year)}>
      <View style={styles.arrows}>
        <IconButton
          icon="earlier"
          label="One year earlier"
          off={oldest === null || oldest >= new Date(year, 0, 1).getTime()}
          onPress={() => {
            setYear(year - 1);
            setPicked(null);
          }}
        />
        <IconButton
          icon="next"
          label="One year later"
          off={year >= current}
          onPress={() => {
            setYear(year + 1);
            setPicked(null);
          }}
        />
      </View>
    </Headline>
  );
  // On a table they are with the number below the fold, so that the months fit above it.
  const chips = <Chips label="What the days show" options={SHOWN} value={shown} onChange={setShown} top={8} bottom={table ? 0 : 14} />;
  const some = found !== null && values.length > 0;
  const calendar = some ? (
    <View>
      <SectionTitle
        title={new Date(chosen.name).toLocaleDateString('en', { month: 'long' })}
        note={chosen.average === null ? undefined : `${words(chosen.average)} on average`}
      />
      <View style={styles.week} importantForAccessibility="no-hide-descendants">
        {WEEKDAYS.map((name) => (
          <Text key={name} kind="small" color="textFaint" style={styles.weekday} maxFontSizeMultiplier={1.3}>
            {name}
          </Text>
        ))}
      </View>
      {weeks.map((week, index) => (
        <View key={index} style={styles.week}>
          {week.map((time, day) => {
            if (time === null) return <View key={day} style={styles.weekday} />;
            const value = byTime.get(time);
            const level = levelAt(time);
            return (
              <DayCell
                key={day}
                day={new Date(time).getDate()}
                level={level}
                today={date(time) === date(now) && year === current}
                label={`${date(time)}, ${value === null || value === undefined ? 'nothing recorded' : words(value)}`}
                onPress={level === 'ahead' || level === 'off' ? undefined : () => onDay(time)}
              />
            );
          })}
        </View>
      ))}
    </View>
  ) : null;
  const inYear = some ? (
    <View>
      <SectionTitle title="In this year" />
      {fact('Busiest day', facts?.busiest ?? null)}
      {fact('Quietest day', facts?.quietest ?? null)}
      {off ? (
        <FactRow
          name="Off"
          value={`${dates(off.from, off.to)}${facts!.off.length > 1 ? ` and ${facts!.off.length - 1} more` : ''}`}
          onPress={() => onDay(off.from)}
        />
      ) : null}
    </View>
  ) : null;
  const most = found ? <UsedMost id={`year ${year}`} range={found.range} span="Year" /> : null;

  return (
    <>
      <Stage
        after={
          table ? (
            <View style={styles.foot}>
              <View style={styles.column}>{headline}</View>
              <View style={styles.column}>
                {above}
                {chips}
              </View>
            </View>
          ) : null
        }
      >
        {table ? null : above}
        {table ? null : headline}
        {table ? null : chips}
        {!found ? (
          <View accessible={!error} accessibilityLabel={error ? undefined : 'Reading'} style={styles.wait}>
            {error ? <Says text={cleanText(error, 300)} onRetry={reload} /> : null}
          </View>
        ) : values.length === 0 ? (
          <Says text={shown === 'Power' ? 'Not measured in this year.' : 'Nothing was recorded in this year.'} />
        ) : (
          <>
            <View style={[styles.months, table && styles.sixes]}>
              {months.map((one, index) => (
                <SmallMonth
                  key={index}
                  name={month(one.name)}
                  note={one.average === null ? undefined : words(one.average)}
                  days={one.times.map(levelAt)}
                  start={one.start}
                  chosen={index === place}
                  onPress={() => setPicked(index)}
                />
              ))}
            </View>
            <Steps labels={legend(shown, steps, scale)} />
          </>
        )}
      </Stage>
      <Sheet tabs style={styles.sheet}>
        {table ? (
          <Halves
            left={calendar}
            right={
              <>
                {inYear}
                {most}
              </>
            }
          />
        ) : (
          <>
            {calendar}
            {inYear}
            {most}
          </>
        )}
      </Sheet>
    </>
  );
}

const styles = StyleSheet.create({
  arrows: { flexDirection: 'row', alignSelf: 'center' },
  wait: { height: 320 },
  // Four beside each other on a phone of the usual width, three on a narrow one.
  months: { flexDirection: 'row', flexWrap: 'wrap', justifyContent: 'space-evenly', rowGap: 14, paddingHorizontal: space.sign, paddingBottom: 14 },
  sheet: { marginTop: 14 },
  // Two rows of six: too narrow for a seventh.
  sixes: { alignSelf: 'center', width: 600, paddingTop: space.inner },
  foot: { flexDirection: 'row', alignItems: 'center', paddingTop: space.margin },
  column: { flex: 1 },
  week: { flexDirection: 'row', justifyContent: 'space-between', paddingHorizontal: space.sign },
  weekday: { width: 49, textAlign: 'center' },
});
