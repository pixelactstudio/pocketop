// The limit of a rule on recorded values. A finger moves it, and the graph shows at once how often
// the rule would have fired.
import { useEffect, useMemo, useState } from 'react';
import { StyleSheet, View } from 'react-native';
import { Gesture, GestureDetector } from 'react-native-gesture-handler';
import Animated, { useAnimatedProps, useAnimatedStyle, useSharedValue } from 'react-native-reanimated';
import Svg, { ClipPath, Defs, G, Line, Path, Rect } from 'react-native-svg';
import { scheduleOnRN } from 'react-native-worklets';

import { Icon } from '../icon.tsx';
import { Text } from '../text.tsx';
import { useTheme } from '../theme.ts';
import { Across, Fade, ScaleText, TimeAxis, type Tick } from './frame.tsx';
import { over, paths, usualStep, type Point } from './path.ts';
import { Moment } from './recorded.tsx';

const HEIGHT = 192;
const UPPER = 40;
const AnimatedPath = Animated.createAnimatedComponent(Path);

/** The white handle with the value of the limit. */
export function LimitGrip({ value, held = false }: { value: string; held?: boolean }) {
  const theme = useTheme();
  return (
    <View style={[styles.holder, held && [styles.held, { backgroundColor: theme.segment }]]}>
      <View style={[styles.grip, { backgroundColor: theme.chosen }]}>
        <Text kind="textStrong" color="onChosen" maxFontSizeMultiplier={1.3}>
          {value}
        </Text>
        <Icon name="drag" size={16} color="onChosen" />
      </View>
    </View>
  );
}

/** The curve up to the limit in blue, what is past it in amber or red, and the limit as a dashed line. */
function Shown({
  curve,
  xs,
  ys,
  limit,
  below,
  width,
  bad,
}: {
  bad: 'warningFill' | 'critical';
  curve: { line: string; area: string };
  xs: readonly number[];
  ys: readonly number[];
  /** Its height on the screen. Null draws the curve alone. */
  limit: number | null;
  below: boolean;
  width: number;
}) {
  const theme = useTheme();
  // The round end of the line reaches past the first and last point, and must have their colour.
  const spans = (limit === null ? [] : over(xs, ys, limit, below).spans).map(
    ([from, to]): [number, number] => [from <= xs[0]! ? 0 : from, to >= xs.at(-1)! ? width : to],
  );
  // The stretches between the spans, from one edge to the other.
  const fine = spans.reduce<[number, number][]>(
    (between, [from, to]) => [...between.slice(0, -1), [between.at(-1)![0], from], [to, width]],
    [[0, width]],
  );
  const clip = (id: string, parts: readonly [number, number][]) => (
    <ClipPath id={id}>
      {parts.map(([from, to]) => (
        <Rect key={from} x={from} y={0} width={Math.max(0, to - from)} height={HEIGHT} />
      ))}
    </ClipPath>
  );
  const line = { fill: 'none', strokeWidth: 2.5, strokeLinejoin: 'round', strokeLinecap: 'round' } as const;
  return (
    <Svg width={width} height={HEIGHT} style={StyleSheet.absoluteFill}>
      <Fade />
      <Defs>
        {clip('fine', fine)}
        {clip('past', spans)}
      </Defs>
      <G clipPath="url(#fine)">
        <Path d={curve.area} fill="url(#area)" />
        <Path d={curve.line} stroke={theme.accent} {...line} />
      </G>
      <G clipPath="url(#past)">
        <Path d={curve.area} fill={theme[bad]} opacity={0.2} />
        <Path d={curve.line} stroke={theme[bad]} {...line} />
      </G>
      {limit === null ? null : (
        <Line x1={0} x2={width} y1={limit} y2={limit} stroke={theme.warning} strokeWidth={1.5} strokeDasharray="4 4" />
      )}
    </Svg>
  );
}

export function LimitGraph({
  range,
  points,
  top,
  bottom = 0,
  limit,
  step = 1,
  below = false,
  format,
  onLimit,
  scale,
  ticks,
  upright,
  mark,
  label,
  onHold,
  bad = 'warningFill',
  fired,
}: {
  range: { from: number; to: number };
  points: readonly Point[];
  top: number;
  bottom?: number;
  /** Null while there is none yet, such as a rule without a number. */
  limit: number | null;
  /** The smallest change. */
  step?: number;
  /** The rule fires below the limit, not above it. */
  below?: boolean;
  format: (value: number) => string;
  /** Without it, the limit is only shown, as a dashed line. */
  onLimit?: (value: number) => void;
  scale: { upper: string; middle?: string; lower?: string };
  ticks: readonly Tick[];
  /** Times of upright lines, such as the days of a week. */
  upright?: readonly number[];
  /** A moment that stands out, such as when an alert began. Only for a limit that is shown. */
  mark?: { time: number; words: readonly [time: string, value: string] };
  label: string;
  /** While a finger is on the line. */
  onHold?: (held: boolean) => void;
  /** Of what is past a limit that is only shown: red for an alert that is critical. */
  bad?: 'warningFill' | 'critical';
  /** When the rule would have fired with this limit, marked at the foot. Only with `onLimit`. */
  fired?: readonly { from: number; to: number }[];
}) {
  const theme = useTheme();
  const [width, setWidth] = useState(0);
  const [held, setHeld] = useState(false);
  const [markWidth, setMarkWidth] = useState(0);
  const span = HEIGHT - UPPER;
  const x = (time: number) => ((time - range.from) / (range.to - range.from)) * width;
  const y = (value: number) => HEIGHT - Math.min(1, Math.max(0, (value - bottom) / (top - bottom || 1))) * span;

  const { xs, ys, curve } = useMemo(() => {
    const times = points.map((point) => point.time);
    const xs = times.map(x);
    const ys = points.map((point) => y(point.value));
    return { xs, ys, curve: paths(times, xs, ys, HEIGHT, usualStep(times) * 2.5) };
    // x and y only depend on these.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [points, top, bottom, range.from, range.to, width]);

  const shown = limit ?? bottom;
  const at = useSharedValue(y(shown));
  const start = useSharedValue(0);
  const value = useSharedValue(shown);
  useEffect(() => {
    // Under the finger the line leads: what comes back from the page can be a step behind.
    if (held) return;
    value.set(shown);
    at.set(y(shown));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [shown, top, bottom, held, at, value]);

  const hold = (next: boolean) => {
    setHeld(next);
    onHold?.(next);
  };
  const drag = Gesture.Pan()
    .activeOffsetY([-4, 4])
    .onStart(() => {
      start.set(at.get());
      scheduleOnRN(hold, true);
    })
    .onUpdate(({ translationY }) => {
      const to = Math.min(HEIGHT, Math.max(UPPER, start.get() + translationY));
      const next = Math.round((bottom + ((HEIGHT - to) / span) * (top - bottom)) / step) * step;
      at.set(to);
      if (next === value.get() || !onLimit) return;
      value.set(next);
      scheduleOnRN(onLimit, next);
    })
    .onFinalize(() => {
      at.set(HEIGHT - ((value.get() - bottom) / (top - bottom || 1)) * span);
      scheduleOnRN(hold, false);
    });

  const past = useAnimatedProps(() => ({ d: over(xs, ys, at.get(), below).area }));
  // Short ones stay wide enough to be seen.
  const marks = (fired ?? [])
    .map(({ from, to }) => `M${x(from) + 2.5} ${HEIGHT - 2.5}H${Math.max(x(from) + 2.5, x(to) - 2.5)}`)
    .join('');
  const line = useAnimatedStyle(() => ({ transform: [{ translateY: at.get() - 0.75 }] }));
  const band = useAnimatedStyle(() => ({ transform: [{ translateY: at.get() - 24 }] }));

  const moves = onLimit && limit !== null;
  return (
    <View
      accessible
      accessibilityRole={moves ? 'adjustable' : 'image'}
      accessibilityLabel={label}
      accessibilityValue={limit === null ? undefined : { text: `limit ${format(limit)}` }}
      accessibilityActions={moves ? [{ name: 'increment' }, { name: 'decrement' }] : undefined}
      onAccessibilityAction={({ nativeEvent }) =>
        onLimit?.(Math.min(top, Math.max(bottom, shown + (nativeEvent.actionName === 'increment' ? step : -step))))
      }
      onLayout={({ nativeEvent }) => setWidth(nativeEvent.layout.width)}
    >
      <View style={{ height: HEIGHT }} collapsable={false}>
        <Across y={UPPER} />
        <Across y={(UPPER + HEIGHT) / 2} />
        <Across y={HEIGHT - 1} />
        {upright?.map((time) => (
          <View key={time} style={[styles.upright, { left: x(time), backgroundColor: theme.line }]} />
        ))}
        {width > 0 && moves ? (
          <Svg width={width} height={HEIGHT} style={StyleSheet.absoluteFill}>
            <Fade />
            <Path d={curve.area} fill="url(#area)" />
            <Path d={curve.line} fill="none" stroke={theme.accent} strokeWidth={2} strokeLinejoin="round" strokeLinecap="round" />
            <AnimatedPath animatedProps={past} fill={theme.warningFill} />
            <Path d={marks} fill="none" stroke={theme.warningFill} strokeWidth={5} strokeLinecap="round" />
          </Svg>
        ) : null}
        {width > 0 && !moves ? (
          <Shown curve={curve} xs={xs} ys={ys} limit={limit === null ? null : y(limit)} below={below} width={width} bad={bad} />
        ) : null}
        {moves || limit === null ? null : (
          <Text color="textQuiet" style={[styles.limit, { top: y(limit) - 20 }]}>
            {`Limit, ${format(limit)}`}
          </Text>
        )}
        <ScaleText text={scale.upper} y={UPPER - 20} side="left" />
        {scale.middle ? <ScaleText text={scale.middle} y={(UPPER + HEIGHT) / 2 - 20} side="left" /> : null}
        {scale.lower ? <ScaleText text={scale.lower} y={HEIGHT - 20} side="left" /> : null}
        {mark && width > 0 ? (
          <>
            <View pointerEvents="none" style={[styles.mark, { left: x(mark.time) - 0.75, backgroundColor: theme.chosen }]} />
            <View
              pointerEvents="none"
              onLayout={({ nativeEvent }) => setMarkWidth(nativeEvent.layout.width)}
              style={[styles.pill, { left: Math.max(8, Math.min(width - markWidth - 8, x(mark.time) - markWidth / 2)) }]}
            >
              <Moment time={mark.words[0]} value={mark.words[1]} />
            </View>
          </>
        ) : null}
        {moves ? (
          <>
            <Animated.View pointerEvents="none" style={[styles.line, { backgroundColor: theme.chosen }, line]} />
            {/* The whole line can be taken, not only the handle. */}
            <GestureDetector gesture={drag}>
              <Animated.View style={[styles.band, band]}>
                <View style={held ? styles.atHeld : styles.atRest}>
                  <LimitGrip value={format(limit)} held={held} />
                </View>
              </Animated.View>
            </GestureDetector>
          </>
        ) : null}
      </View>
      <TimeAxis range={range} ticks={ticks} width={width} />
    </View>
  );
}

const styles = StyleSheet.create({
  holder: { alignSelf: 'flex-start' },
  upright: { position: 'absolute', top: UPPER, bottom: 0, width: 1 },
  held: { borderRadius: 20, padding: 4 },
  grip: { minHeight: 32, borderRadius: 16, flexDirection: 'row', alignItems: 'center', gap: 4, paddingLeft: 13, paddingRight: 8 },
  line: { position: 'absolute', left: 0, right: 0, top: 0, height: 1.5 },
  band: { position: 'absolute', left: 0, right: 0, top: 0, height: 48, justifyContent: 'center' },
  atRest: { paddingLeft: 16 },
  atHeld: { paddingLeft: 12 },
  limit: { position: 'absolute', left: 16 },
  mark: { position: 'absolute', top: UPPER / 2, bottom: 0, width: 1.5 },
  pill: { position: 'absolute', top: 2 },
});
