// When something ran in the last 30 days, and the year in months and days.
import { useState } from 'react';
import { Pressable, StyleSheet, View } from 'react-native';
import Svg, { Rect } from 'react-native-svg';

import { Text } from '../text.tsx';
import { LAYERS, space, useTheme } from '../theme.ts';
import { TimeAxis, type Tick } from './frame.tsx';

/** From edge to edge, the right edge is now. A gap is a stop, red is a failure. */
export function ThirtyDays({
  range,
  parts,
  ticks,
  ground = 'sheet',
  bad = 'critical',
  quiet = 'layer3',
  height = 36,
  label,
}: {
  range: { from: number; to: number };
  /** One after the other. What was not recorded is left out. */
  parts: readonly { from: number; to: number; state: 'running' | 'stopped' | 'failed' }[];
  ticks: readonly Tick[];
  ground?: 'stage' | 'sheet';
  /** Of what is `failed`, such as amber for a warning. */
  bad?: 'critical' | 'warningFill' | 'accent';
  /** Of what is `running`. */
  quiet?: 'layer3' | 'track';
  height?: number;
  /** Such as "Running 98% of the last 30 days, failed twice". */
  label: string;
}) {
  const theme = useTheme();
  const [width, setWidth] = useState(0);
  const x = (time: number) => Math.min(width, Math.max(0, ((time - range.from) / (range.to - range.from)) * width));
  return (
    <View
      accessible
      accessibilityRole="image"
      accessibilityLabel={label}
      onLayout={({ nativeEvent }) => setWidth(nativeEvent.layout.width)}
    >
      <Svg width={width} height={height}>
        {parts.map(({ from, to, state }) =>
          state === 'running' ? <Rect key={from} x={x(from)} width={x(to) - x(from)} height={height} fill={theme[quiet]} /> : null,
        )}
        {parts.map(({ from, to, state }) => {
          if (state === 'running') return null;
          // A failure is seen however short it was: at least 3 wide, with the ground beside it.
          const wide = Math.max(state === 'failed' ? 4 : 2, x(to) - x(from));
          const left = Math.min(x(from), width - wide - 1);
          return state === 'failed' ? (
            [
              <Rect key={`${from}-gap`} x={left - 1} width={wide + 2} height={height} fill={theme[ground]} />,
              <Rect key={from} x={left} width={wide} height={height} fill={theme[bad]} />,
            ]
          ) : (
            <Rect key={from} x={left} width={wide} height={height} fill={theme[ground]} />
          );
        })}
      </Svg>
      <TimeAxis range={range} ticks={ticks} width={width} />
    </View>
  );
}

/** From little (1) to much (5), a day on which the machine did not run, or one to come. */
export type Level = 1 | 2 | 3 | 4 | 5 | 'off' | 'ahead';

const fill = (level: 1 | 2 | 3 | 4 | 5) => LAYERS[5 - level]!;

/** A month of the year on the stage: one square for each day, the week begins on Monday. */
export function SmallMonth({
  name,
  note,
  days,
  start,
  chosen = false,
  onPress,
}: {
  name: string;
  /** Such as "26%". */
  note?: string;
  days: readonly Level[];
  /** Of the first day of the month, Monday is 0. */
  start: number;
  chosen?: boolean;
  onPress: () => void;
}) {
  const theme = useTheme();
  const side = (86 - 6 * 2) / 7;
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityState={{ selected: chosen }}
      accessibilityLabel={[name, note].filter(Boolean).join(', ')}
      onPress={onPress}
      style={styles.month}
    >
      {chosen ? <View style={[styles.chosen, { backgroundColor: theme.raised }]} /> : null}
      <View style={styles.head}>
        <Text kind="secondLineMedium" numberOfLines={1} style={styles.grow}>
          {name}
        </Text>
        {note ? (
          <Text kind="small" color="textFaint">
            {note}
          </Text>
        ) : null}
      </View>
      <Svg width={86} height={6 * (side + 2) - 2}>
        {days.map((level, day) => {
          if (level === 'ahead') return null;
          const at = day + start;
          const off = level === 'off';
          return (
            <Rect
              key={day}
              x={(at % 7) * (side + 2) + (off ? 0.5 : 0)}
              y={Math.floor(at / 7) * (side + 2) + (off ? 0.5 : 0)}
              width={side - (off ? 1 : 0)}
              height={side - (off ? 1 : 0)}
              rx={3}
              fill={off ? 'none' : theme[fill(level)]}
              stroke={off ? theme.chevron : 'none'}
              strokeWidth={1}
            />
          );
        })}
      </Svg>
    </Pressable>
  );
}

/** A day of the chosen month, large enough for a finger. Opens that day. */
export function DayCell({
  day,
  level,
  today = false,
  label,
  onPress,
}: {
  day: number;
  level: Level;
  today?: boolean;
  /** The day and its value in words. */
  label: string;
  onPress?: () => void;
}) {
  const theme = useTheme();
  const measured = typeof level === 'number';
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={today ? `${label}, today` : label}
      accessibilityState={{ disabled: level === 'ahead' }}
      disabled={level === 'ahead' || !onPress}
      onPress={onPress}
      style={[styles.day, { borderColor: today ? theme.chosen : 'transparent' }]}
    >
      <Text kind="small" color={measured ? 'text' : 'textFaint'} maxFontSizeMultiplier={1.3}>
        {day}
      </Text>
      <View
        style={[
          styles.level,
          measured && { backgroundColor: theme[fill(level)] },
          level === 'off' && { borderWidth: 1.5, borderColor: theme.chevron },
        ]}
      />
    </Pressable>
  );
}

/** What the steps of blue in a year mean: each number is where its step begins. */
export function Steps({ labels, off = 'off' }: { labels: readonly [string, string, string, string, string]; off?: string }) {
  const theme = useTheme();
  return (
    <View accessible accessibilityLabel={`Steps of blue from ${labels.join(', ')}, ${off}`} style={styles.steps}>
      {labels.map((label, step) => (
        <View key={label} style={styles.step}>
          <View style={[styles.colour, { backgroundColor: theme[fill((step + 1) as 1)] }]} />
          <Text kind="small" color="textFaint">
            {label}
          </Text>
        </View>
      ))}
      <View style={styles.step}>
        <View style={[styles.colour, { borderWidth: 1.5, borderColor: theme.chevron }]} />
        <Text kind="small" color="textFaint">
          {off}
        </Text>
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  grow: { flex: 1 },
  month: { width: 86, gap: 5 },
  chosen: { position: 'absolute', left: -6, top: -6, right: -6, bottom: -6, borderRadius: 12 },
  head: { flexDirection: 'row', alignItems: 'center' },
  day: { width: 49, minHeight: 50, borderRadius: 10, borderWidth: 1.5, alignItems: 'center', justifyContent: 'center', gap: 3 },
  level: { width: 41, height: 24, borderRadius: 6 },
  steps: { flexDirection: 'row', justifyContent: 'space-between', paddingHorizontal: space.margin },
  step: { flexDirection: 'row', alignItems: 'center', gap: 5 },
  colour: { width: 12, height: 12, borderRadius: 3 },
});
