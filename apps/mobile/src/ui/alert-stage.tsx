// What one alert is about, on the stage: its value with the time around it, or its state with when
// it fired. For the tab Alerts and for the page of the alert.
import { useState, type ReactNode } from 'react';
import { Pressable, StyleSheet, View } from 'react-native';
import type { AlertRule } from '@pocketop/protocol';
import { clean, cleanText } from '@pocketop/client/check.ts';
import { same, testsOf } from '@pocketop/client/condition.ts';
import { thingOf, type PastAlert } from '@pocketop/client/events.ts';
import { capacity, clock, since, span, when } from '@pocketop/client/format.ts';
import { ticksOf } from '@pocketop/client/measures.ts';
import { needsOf, valuesOf } from '@pocketop/client/readings.ts';
import { capital, saidOf } from '@pocketop/client/said.ts';
import { nowText, valueText } from '@pocketop/client/sentence.ts';
import { boundsOf, isRoom, metricOf, unitWord } from '@pocketop/client/watching.ts';

import { useSettings } from '../settings.ts';
import { ThirtyDays } from './graphs/days.tsx';
import { KeyLine } from './graphs/frame.tsx';
import { LimitGraph } from './graphs/limit.tsx';
import { Moment } from './graphs/recorded.tsx';
import { useAnswer, useEntry } from './machine.tsx';
import { StateWord } from './notifications.tsx';
import { useNow } from './now.ts';
import { Headline, SmallFigure } from './stage.tsx';
import { space, useTheme } from './theme.ts';
import { usePick, useWatch } from './use-live.ts';

const HOUR = 3_600_000;
const DAY = 24 * HOUR;
const POINTS = 240;

/** The time that the graph shows: the last day, or more around an alert that is longer ago. */
function rangeOf({ from, to }: PastAlert, now: number) {
  const end = to === null ? now : Math.min(now, Math.round(to + (to - from) / 4 + HOUR));
  const length = end - from < 20 * HOUR ? DAY : Math.max(7 * DAY, Math.round((end - from) * 1.2));
  return { from: end - length, to: end };
}

const spanName = ({ from, to }: { from: number; to: number }) => (to - from > 36 * HOUR ? 'Week' : 'Day');

export function AlertStage({
  alert,
  rule,
  fired,
  old = false,
  onPress,
}: {
  alert: PastAlert;
  /** Null when the rule was removed, or the machine does not tell it. */
  rule: AlertRule | null;
  /** Every time that this rule fired for this thing, for the strip. */
  fired: readonly PastAlert[];
  old?: boolean;
  /** Opens the alert. Its own page has none: there the line marks when it began. */
  onPress?: () => void;
}) {
  const condition = rule ? testsOf(rule.settings.when) : null;
  const test = condition && !condition.state ? condition.tests[0]! : null;
  if (test && metricOf(test.what)) {
    return <ValueStage alert={alert} rule={rule!} old={old} onPress={onPress} />;
  }
  return <StateStage alert={alert} fired={fired} onPress={onPress} />;
}

export function Lasted({ alert }: { alert: PastAlert }) {
  const now = useNow();
  const firing = alert.to === null;
  return <SmallFigure value={span((alert.to ?? now) - alert.from)} label={firing ? 'firing' : 'lasted'} />;
}

/** `Media disk, since 05:20`, and for one that is over `Media disk, 05:20 to 08:14`. */
function useSaid({ rule, from, to }: PastAlert): string {
  const now = useNow();
  return `${capital(clean(rule))}, ${to === null ? since(from, now) : `${when(from, now)} to ${when(to, now)}`}`;
}

function ValueStage({
  alert,
  rule,
  old,
  onPress,
}: {
  alert: PastAlert;
  rule: AlertRule;
  old: boolean;
  onPress?: () => void;
}) {
  const { connection } = useEntry();
  const { scale } = useSettings();
  const now = useNow();
  const said = useSaid(alert);
  const condition = testsOf(rule.settings.when)!;
  const { what, compare, limit } = condition.tests[0]!;
  const firing = alert.to === null;
  const online = usePick(connection, ({ status }) => status === 'online');
  useWatch(connection, needsOf([condition]));
  const isThing = (name: string) => name === '' || same(name, alert.subject);
  const live = usePick(connection, ({ live }) => valuesOf(live, what).find(({ name }) => isThing(name))?.value ?? null);
  const left = usePick(connection, ({ live }) => {
    const disk = isRoom(what) ? live.disks.find(({ mount }) => same(mount, alert.subject)) : undefined;
    return disk ? Math.max(0, disk.total - disk.used) : null;
  });
  const range = rangeOf(alert, now);
  const { data } = useAnswer(`alert ${what} ${alert.subject} ${alert.from} ${Math.floor(now / 60_000)}`, online, async () => {
    const series = await connection.history({ range, points: POINTS, metrics: [metricOf(what)!] });
    const found = series.find(({ label }) => isThing(label));
    return { range, points: (found?.points ?? []).map(({ time, average }) => ({ time, value: average })) };
  });
  const points = data?.points ?? [];

  const start = points.find(({ time }) => time >= alert.from)?.value ?? null;
  const value = firing ? (live ?? points.at(-1)?.value ?? null) : start;
  // The word behind the number already says "free".
  const text = value === null ? '–' : nowText(what, value, scale).replace(/ free$/, '');
  const format = (value: number) => valueText(what, value, scale);
  const bounds = boundsOf(what, points.map((point) => point.value), limit);
  const thing = clean(thingOf(alert.message));
  const severity = firing && alert.severity !== 'info' ? alert.severity : undefined;

  const graph = data ? (
    <LimitGraph
      range={data.range}
      points={points}
      {...bounds}
      limit={limit}
      below={compare.startsWith('<')}
      bad={alert.severity === 'critical' ? 'critical' : 'warningFill'}
      format={format}
      scale={{ upper: format(bounds.top), lower: bounds.bottom ? format(bounds.bottom) : undefined }}
      {...ticksOf(spanName(data.range), data.range)}
      mark={onPress || start === null ? undefined : { time: alert.from, words: [clock(alert.from), format(start)] }}
      label={`${thing} around the alert`}
    />
  ) : (
    <View style={styles.wait} />
  );

  return (
    <View>
      <Headline
        name={onPress ? thing : undefined}
        value={text}
        unit={unitWord(what) || undefined}
        below={onPress ? said : left === null || !firing ? thing : `${thing}, ${capacity(left)} free`}
        alert={severity}
        old={old}
        onPress={onPress}
      >
        <Lasted alert={alert} />
      </Headline>
      {onPress ? (
        <Pressable accessibilityRole="button" accessibilityLabel="Graph, open the alert" onPress={onPress}>
          {graph}
        </Pressable>
      ) : (
        graph
      )}
    </View>
  );
}

function StateStage({
  alert,
  fired,
  onPress,
}: {
  alert: PastAlert;
  fired: readonly PastAlert[];
  onPress?: () => void;
}) {
  const now = useNow();
  const { thing, what } = saidOf(cleanText(alert.message, 200));
  const firing = alert.to === null;
  const kind = firing ? ({ critical: 'failed', warning: 'warning', info: 'info' } as const)[alert.severity] : 'ended';
  return (
    <View>
      <StateWord
        state={kind}
        word={what || capital(clean(alert.rule))}
        second={onPress && firing ? `${thing}, ${since(alert.from, now)}` : thing}
        onPress={onPress}
      >
        <Lasted alert={alert} />
      </StateWord>
      {/* The tab has one strip for all alerts of the week. */}
      {onPress ? null : (
        <FiredStrip
          range={rangeOf(alert, now)}
          fired={fired}
          severity={alert.severity}
          // Only when the rule fired is known, not whether the thing ran at all other times.
          word={null}
          mark={alert.from}
        />
      )}
    </View>
  );
}

/** A strip from edge to edge: when a rule fired. With `word`, the rest is when the thing ran. */
export function FiredStrip({
  range,
  fired,
  severity,
  word,
  mark,
  keys = true,
  axis = spanName(range),
  height,
  ground = 'stage',
}: {
  range: { from: number; to: number };
  fired: readonly { from: number; to: number | null }[];
  severity: PastAlert['severity'];
  /** `Failed` or `Stopped`. Null for a rule that is not about a state. */
  word: 'Failed' | 'Stopped' | null;
  /** A moment that stands out. */
  mark?: number;
  keys?: boolean;
  /** What the labels below name. */
  axis?: 'Day' | 'Week' | 'Year';
  height?: number;
  ground?: 'stage' | 'sheet';
}) {
  const theme = useTheme();
  const [width, setWidth] = useState(0);
  const bad = severity === 'critical' ? 'critical' : severity === 'warning' ? 'warningFill' : 'accent';
  const parts: { from: number; to: number; state: 'running' | 'failed' }[] = [];
  let end = range.from;
  for (const one of [...fired].sort((a, b) => a.from - b.from)) {
    const [from, to] = [Math.max(one.from, end), Math.min(one.to ?? range.to, range.to)];
    if (to <= from) continue;
    if (from > end) parts.push({ from: end, to: from, state: 'running' });
    parts.push({ from, to, state: 'failed' });
    end = to;
  }
  if (range.to > end) parts.push({ from: end, to: range.to, state: 'running' });
  const times = parts.filter(({ state }) => state === 'failed').length;
  const x = mark === undefined ? 0 : ((mark - range.from) / (range.to - range.from)) * width;
  const pill = (children: ReactNode) => (
    <View style={styles.pillPlace}>
      <View style={[styles.pill, { left: Math.max(8, Math.min(width - 68, x - 30)) }]}>{children}</View>
    </View>
  );
  return (
    <View onLayout={({ nativeEvent }) => setWidth(nativeEvent.layout.width)}>
      {mark !== undefined && width > 0 ? pill(<Moment time={clock(mark)} />) : null}
      <ThirtyDays
        range={range}
        parts={parts}
        bad={bad}
        quiet={word === null ? 'track' : 'layer3'}
        ground={ground}
        height={height}
        ticks={ticksOf(axis, range).ticks}
        label={`Fired ${times} ${times === 1 ? 'time' : 'times'} in the time that is shown`}
      />
      {mark !== undefined && width > 0 ? (
        <View pointerEvents="none" style={[styles.line, { left: x - 0.75, backgroundColor: theme.chosen }]} />
      ) : null}
      {keys ? (
        <KeyLine
          entries={
            word === null
              ? [{ color: bad, name: 'Fired' }]
              : [
                  { color: 'layer3', name: 'Ran' },
                  { color: bad, name: word },
                ]
          }
        />
      ) : null}
    </View>
  );
}

const styles = StyleSheet.create({
  // As high as the graph, so that nothing jumps when it arrives.
  wait: { height: 220 },
  pillPlace: { height: 34 },
  pill: { position: 'absolute', top: 2 },
  line: { position: 'absolute', top: 30, width: 1.5, height: 46 - space.sign },
});
