// Recorded values from edge to edge with one chosen moment, which a finger moves.
import { useEffect, useMemo, useState } from 'react';
import { StyleSheet, View } from 'react-native';
import { Gesture, GestureDetector } from 'react-native-gesture-handler';
import Animated, { useAnimatedStyle, useSharedValue } from 'react-native-reanimated';
import Svg, { Path, Rect } from 'react-native-svg';
import { scheduleOnRN } from 'react-native-worklets';

import { Text } from '../text.tsx';
import { LAYERS, useTheme, type Color } from '../theme.ts';
import { Across, Fade, GapSign, LimitLine, ScaleText, TimeAxis, type Tick } from './frame.tsx';
import { nearest, passes, paths, type Sample, stack, usualStep } from './path.ts';

/** The drawing is 192 high, with 40 above its upper line for the moment. */
const HEIGHT = 192;
const UPPER = 40;

export type Gap = {
  from: number;
  to: number;
  /** Why, such as "Asleep". */
  label: string;
  /** From when to when. */
  time?: string;
};

export type LineColor = 'accent' | 'accentSecond' | 'charging';

/** The chosen moment, above its line. */
export function Moment({ time, value }: { time: string; value?: string }) {
  const theme = useTheme();
  return (
    <View style={[styles.pill, { backgroundColor: theme.chosen }]}>
      <Text color="onChosen" maxFontSizeMultiplier={1.3}>
        {time}
      </Text>
      {value ? (
        <Text kind="textStrong" color="onChosen" maxFontSizeMultiplier={1.3}>
          {value}
        </Text>
      ) : null}
    </View>
  );
}

export function RecordedGraph({
  range,
  samples,
  kind = 'lines',
  colors = ['accent', 'accentSecond'],
  top,
  bottom = 0,
  scale,
  ticks,
  upright,
  ground = 'sheet',
  moment = null,
  format,
  onMoment,
  onRest,
  gaps = [],
  until,
  limit,
  barColor,
  label,
}: {
  range: { from: number; to: number };
  /** In the order of time. With \`layers\`, the parts of each are given the largest first, the rest last. */
  samples: readonly Sample[];
  /** Bars stand side by side for each time. */
  kind?: 'lines' | 'layers' | 'bars';
  /** Of the lines or bars, in the order of the values. A line in \`accentSecond\` has no area. */
  colors?: readonly LineColor[];
  /** The values at the upper and the lower line. */
  top: number;
  bottom?: number;
  scale: { upper: string; middle?: string; lower?: string };
  ticks: readonly Tick[];
  /** Times of the upright lines when they are not those of the ticks, such as the days of a week. */
  upright?: readonly number[];
  ground?: 'stage' | 'sheet';
  /** The chosen moment. Null shows none. */
  moment?: number | null;
  /** The moment in words: its time and its value. */
  format: (time: number) => readonly [time: string, value: string];
  /** At every step of the finger. */
  onMoment: (time: number) => void;
  /** When the finger rests, to ask for what belongs to the moment. */
  onRest?: (time: number) => void;
  gaps?: readonly Gap[];
  /** Where the line is expected to reach, such as a battery that is charging. */
  until?: { time: number; value: number };
  /** A dashed line, such as the limit of a rule. */
  limit?: { value: number; label?: string };
  /** Of the bars of a time, such as today beside yesterday. */
  barColor?: (time: number) => Color;
  /** What the graph shows, in words. */
  label: string;
}) {
  const theme = useTheme();
  const [width, setWidth] = useState(0);
  const x = (time: number) => ((time - range.from) / (range.to - range.from)) * width;
  const y = (value: number) => HEIGHT - Math.min(1, Math.max(0, (value - bottom) / (top - bottom || 1))) * (HEIGHT - UPPER);

  const { times, xs, drawn, tops, covered } = useMemo(() => {
    const times = samples.map((sample) => sample.time);
    const xs = times.map(x);
    const count = Math.max(0, ...samples.map((sample) => sample.values.length));
    const parts = Array.from({ length: count }, (_, part) => samples.map((sample) => sample.values[part] ?? null));
    const lines = (kind === 'layers' ? stack(parts) : parts).map((values) => values.map((v) => (v === null ? null : y(v))));
    const longest = usualStep(times) * 2.5;
    const drawn = lines.map((ys) => paths(times, xs, ys, HEIGHT, longest));
    // Where the dot of the moment lies: on the highest line, which for layers is their sum.
    const tops = times.map((_, i) => {
      const found = lines.flatMap((ys) => ys[i] ?? []);
      return found.length ? Math.min(...found) : null;
    });
    // The word of the middle line stands at the left, above it, and gives way to a line or a bar.
    const half = (UPPER + HEIGHT) / 2;
    const covered = lines.some((ys) =>
      kind === 'bars'
        ? ys.some((top, i) => top !== null && xs[i]! < 56 && top < half - 2)
        : passes(xs, ys, [12, 56], [half - 22, half - 2]),
    );
    return { times, xs, drawn, tops, covered };
    // x and y only depend on these.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [samples, kind, top, bottom, range.from, range.to, width]);

  const chosen = moment === null || !times.length ? -1 : nearest(times, moment);
  const [index, setIndex] = useState(chosen);
  const [from, setFrom] = useState(chosen);
  if (from !== chosen) {
    setFrom(chosen);
    setIndex(chosen);
  }
  const at = useSharedValue(chosen);
  useEffect(() => at.set(chosen), [chosen, at]);

  const step = (next: number) => {
    setIndex(next);
    onMoment(times[next]!);
  };
  const rest = (last: number) => {
    if (last >= 0) onRest?.(times[last]!);
  };
  const scrub = (to: number) => {
    'worklet';
    if (!xs.length) return;
    const next = nearest(xs, to);
    if (next === at.get()) return;
    at.set(next);
    scheduleOnRN(step, next);
  };
  const gesture = Gesture.Race(
    Gesture.Pan()
      .activeOffsetX([-6, 6])
      .failOffsetY([-10, 10])
      .onStart((event) => scrub(event.x))
      .onUpdate((event) => scrub(event.x))
      .onEnd(() => scheduleOnRN(rest, at.get())),
    Gesture.Tap().onEnd((event) => {
      scrub(event.x);
      scheduleOnRN(rest, at.get());
    }),
  );

  const [pillWidth, setPillWidth] = useState(0);
  const line = useAnimatedStyle(() => ({
    opacity: at.get() >= 0 ? 1 : 0,
    transform: [{ translateX: (xs[at.get()] ?? 0) - 0.75 }],
  }));
  // As wide as the time between two bars allows.
  const slot = times.length > 1 ? (usualStep(times) / (range.to - range.from)) * width : width / 8;
  const barWidth = Math.max(1, (slot - 2) / Math.max(1, colors.length));
  // A chosen bar stays whole, so what steps back begins behind it.
  const past = kind === 'bars' ? slot / 2 : 0;
  const later = useAnimatedStyle(() => ({
    opacity: at.get() >= 0 ? 0.6 : 0,
    transform: [{ translateX: xs[at.get()] === undefined ? width : xs[at.get()]! + past }],
  }));
  const dot = useAnimatedStyle(() => ({
    opacity: kind !== 'bars' && tops[at.get()] !== null && tops[at.get()] !== undefined ? 1 : 0,
    transform: [{ translateX: (xs[at.get()] ?? 0) - 6 }, { translateY: (tops[at.get()] ?? 0) - 6 }],
  }));
  const pill = useAnimatedStyle(() => ({
    opacity: at.get() >= 0 && pillWidth ? 1 : 0,
    transform: [{ translateX: Math.max(8, Math.min(width - pillWidth - 8, (xs[at.get()] ?? 0) - pillWidth / 2)) }],
  }));

  const words = index >= 0 && times[index] !== undefined ? format(times[index]) : null;
  const move = (by: number) => {
    const next = Math.min(times.length - 1, Math.max(0, (index < 0 ? times.length - 1 : index) + by));
    if (next < 0) return;
    at.set(next);
    step(next);
    rest(next);
  };

  return (
    <View
      accessible
      accessibilityRole="adjustable"
      accessibilityLabel={label}
      accessibilityValue={{ text: words ? words.join(', ') : 'no moment chosen' }}
      accessibilityActions={[{ name: 'increment' }, { name: 'decrement' }]}
      onAccessibilityAction={(event) => move(event.nativeEvent.actionName === 'increment' ? 1 : -1)}
      onLayout={({ nativeEvent }) => setWidth(nativeEvent.layout.width)}
    >
      <GestureDetector gesture={gesture}>
        <View style={{ height: HEIGHT }} collapsable={false}>
          <Across y={UPPER} />
          <Across y={(UPPER + HEIGHT) / 2} />
          <Across y={HEIGHT - 1} />
          {width > 0
            ? (upright ?? ticks.map((tick) => tick.time)).map((time) => (
                <View
                  key={time}
                  style={[styles.upright, { left: x(time), backgroundColor: theme[upright ? 'line' : 'grid'] }]}
                />
              ))
            : null}
          {width > 0 ? (
            <Svg width={width} height={HEIGHT} style={StyleSheet.absoluteFill}>
              <Fade />
              <Fade color="charging" id="charging" />
              {kind === 'layers' ? (
                <>
                  {drawn.map(({ area }, part) => (
                    <Path key={part} d={area} fill={theme[LAYERS[part === drawn.length - 1 ? 5 : part]!]} />
                  ))}
                  {drawn.slice(1).map(({ line }, part) => (
                    <Path key={part} d={line} fill="none" stroke={theme[ground]} strokeWidth={1.5} />
                  ))}
                </>
              ) : kind === 'bars' ? (
                samples.map(({ time, values }) =>
                  values.map((value, part) =>
                    value === null ? null : (
                      <Rect
                        key={`${time}-${part}`}
                        x={x(time) - (barWidth * values.length) / 2 + barWidth * part}
                        y={y(value)}
                        width={Math.max(1, barWidth - (values.length > 1 ? 2 : 0))}
                        height={HEIGHT - y(value)}
                        rx={Math.min(4, barWidth / 4)}
                        fill={theme[barColor?.(time) ?? (part === 0 ? 'accent' : 'layer3')]}
                      />
                    ),
                  ),
                )
              ) : (
                <>
                  {drawn.map(({ area }, part) =>
                    colors[part] === 'accentSecond' ? null : (
                      <Path key={part} d={area} fill={colors[part] === 'charging' ? 'url(#charging)' : 'url(#area)'} />
                    ),
                  )}
                  {drawn.map(({ line }, part) => (
                    <Path
                      key={part}
                      d={line}
                      fill="none"
                      stroke={theme[colors[part] ?? 'accent']}
                      strokeWidth={2.5}
                      strokeLinecap="round"
                      strokeLinejoin="round"
                    />
                  ))}
                  {until && tops.length ? (
                    <Projection
                      from={[xs.at(-1)!, [...tops].reverse().find((top) => top !== null) ?? HEIGHT]}
                      to={[x(until.time), y(until.value)]}
                      foot={HEIGHT}
                    />
                  ) : null}
                </>
              )}
            </Svg>
          ) : null}
          {limit ? <LimitLine y={y(limit.value)} label={limit.label} side="left" /> : null}
          <ScaleText text={scale.upper} y={UPPER - 20} side="left" />
          {scale.middle && !covered ? <ScaleText text={scale.middle} y={(UPPER + HEIGHT) / 2 - 20} side="left" /> : null}
          {scale.lower ? <ScaleText text={scale.lower} y={HEIGHT - 20} side="left" /> : null}
          {/* What comes after the moment steps back. */}
          <Animated.View pointerEvents="none" style={[styles.later, { width, backgroundColor: theme[ground] }, later]} />
          {gaps.map((gap) => {
            const [from, to] = [x(Math.max(range.from, gap.from)), x(Math.min(range.to, gap.to))];
            return (
              <View key={gap.from} pointerEvents="none" style={[styles.gap, { left: (from + to) / 2 - 80 }]}>
                <GapSign label={gap.label} time={gap.time} ground={ground} narrow={to - from < 100} />
              </View>
            );
          })}
          <Animated.View pointerEvents="none" style={[styles.line, { backgroundColor: theme.chosen }, line]} />
          <Animated.View pointerEvents="none" style={[styles.dot, { backgroundColor: theme.chosen }, dot]}>
            <View style={[styles.inner, { backgroundColor: theme.accent }]} />
          </Animated.View>
          <Animated.View
            pointerEvents="none"
            onLayout={({ nativeEvent }) => setPillWidth(nativeEvent.layout.width)}
            style={[styles.moment, pill]}
          >
            {words ? <Moment time={words[0]} value={words[1]} /> : null}
          </Animated.View>
        </View>
      </GestureDetector>
      <TimeAxis range={range} ticks={ticks} width={width} />
    </View>
  );
}

/** A dashed line into the future, with a faint area. */
function Projection({ from, to, foot }: { from: [number, number]; to: [number, number]; foot: number }) {
  const theme = useTheme();
  return (
    <>
      <Path d={`M${from[0]} ${foot}L${from.join(' ')}L${to.join(' ')}L${to[0]} ${foot}Z`} fill="url(#charging)" opacity={0.3} />
      <Path d={`M${from.join(' ')}L${to.join(' ')}`} stroke={theme.charging} strokeWidth={2.5} strokeDasharray="7 6" fill="none" />
    </>
  );
}

const styles = StyleSheet.create({
  upright: { position: 'absolute', top: UPPER, bottom: 0, width: 1 },
  later: { position: 'absolute', left: 0, top: UPPER, bottom: 0 },
  gap: { position: 'absolute', top: UPPER + (HEIGHT - UPPER - 46) / 2, width: 160, alignItems: 'center' },
  line: { position: 'absolute', left: 0, top: 34, bottom: 0, width: 1.5 },
  dot: { position: 'absolute', left: 0, top: 0, width: 12, height: 12, borderRadius: 6, alignItems: 'center', justifyContent: 'center' },
  inner: { width: 6, height: 6, borderRadius: 3 },
  moment: { position: 'absolute', left: 0, top: 6 },
  pill: { minHeight: 28, borderRadius: 14, paddingHorizontal: 10, flexDirection: 'row', alignItems: 'center', gap: 6 },
});
