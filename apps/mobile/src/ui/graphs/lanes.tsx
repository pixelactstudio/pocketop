// History: low graphs below each other that share one time and one line, which a finger moves.
import { useEffect, useMemo, useState } from 'react';
import { Pressable, StyleSheet, View, type ViewStyle, useWindowDimensions } from 'react-native';
import { Gesture, GestureDetector } from 'react-native-gesture-handler';
import Animated, { useAnimatedStyle, useSharedValue, type AnimatedStyle } from 'react-native-reanimated';
import Svg, { Circle, Line, Path } from 'react-native-svg';
import { scheduleOnRN } from 'react-native-worklets';

import { Arrow, Icon } from '../icon.tsx';
import { useForm } from '../panes.ts';
import { SIGNS } from '../rows.tsx';
import { Text } from '../text.tsx';
import { space, useTheme } from '../theme.ts';
import { Across, Fade, GapSign, TimeAxis, type Tick } from './frame.tsx';
import { nearest, paths, usualStep, type Point } from './path.ts';
import { Moment, type Gap } from './recorded.tsx';

const PLOT = 44;
/** Where the lanes have less room, their graphs get lower, down to this. */
export const LOW_PLOT = 16;
/** Two columns above the fold of a table have room for higher ones. */
const TALL_PLOT = 48;
/** Above the first lane, and between two. */
const TOP = 14;
const BETWEEN = 4;
const EVENTS = 24;
/** Below the lanes: the time axis, with the grip on it or without. */
const AXIS = 40;
const AXIS_ALONE = 28;

/** The height of the words above a graph. The line and its dots need to know it, so it is set and not measured. */
const useWordsHeight = () => 24 * Math.max(1, useWindowDimensions().fontScale);

type Range = { from: number; to: number };

/** Words of a value. A pair is drawn in the colour of its line, such as "down". */
export type Said = string | readonly (string | readonly [word: string, color: 'accent' | 'accentSecond'])[];

const spoken = (said?: Said) =>
  typeof said === 'string' || said === undefined ? said : said.map((part) => (typeof part === 'string' ? part : part[0])).join('');

export type LaneData = {
  name: string;
  points: readonly Point[];
  /** A second line, such as up beside down. */
  second?: readonly Point[];
  /** The value at the upper line. With a limit, the limit. */
  top: number;
  /** The upper value in words, small at the right, such as "100%". */
  scale?: string;
  /** The value at a moment in words, and what it is of, such as "of 95 °C". */
  value: (time: number) => readonly [value: Said, of?: string];
  /** Opens the page of the measurement at the same moment. */
  onOpen?: () => void;
};

const height = (value: number, top: number, plot: number) => plot - Math.min(1, Math.max(0, value / (top || 1))) * plot;

function Words({
  name,
  value,
  of,
  sign,
  scale,
  onOpen,
}: {
  name: string;
  value?: Said;
  of?: string;
  sign?: 'warning' | 'critical';
  scale?: string;
  onOpen?: () => void;
}) {
  const theme = useTheme();
  // With large system text a value in two parts needs the room of the scale and of the name column.
  const crowded = useWindowDimensions().fontScale > 1.15 && typeof value === 'object';
  // A pane or a column can be narrower than a phone. There the value gives the scale its room.
  const large = useForm().form !== 'phone';
  return (
    <View style={[styles.words, { height: useWordsHeight() }]}>
      <Pressable
        accessibilityRole={onOpen ? 'link' : 'text'}
        accessibilityLabel={[name, spoken(value), of, sign].filter(Boolean).join(' ')}
        disabled={!onOpen}
        onPress={onOpen}
        hitSlop={{ top: 12, bottom: 12 }}
        style={[styles.name, crowded && styles.close]}
      >
        <Text color="textQuiet" numberOfLines={1}>
          {name}
        </Text>
        {onOpen ? <Arrow size={14} /> : null}
      </Pressable>
      {value ? (
        // Its ground hides the line of the moment behind the value.
        <View style={[styles.value, { backgroundColor: theme.stage }]} importantForAccessibility="no-hide-descendants">
          {sign ? <Icon name={SIGNS[sign].icon} size={16} color={SIGNS[sign].color} /> : null}
          <Text
            // Android does not let a shrunk text grow again.
            key={large ? spoken(value)?.length : undefined}
            kind="textMedium"
            color={sign && SIGNS[sign].color}
            numberOfLines={1}
            adjustsFontSizeToFit={crowded || large}
            style={large && styles.shrinks}
          >
            {typeof value === 'string'
              ? value
              : value.map((part, index) =>
                  typeof part === 'string' ? (
                    part
                  ) : (
                    <Text key={index} kind="textMedium" color={part[1]}>
                      {part[0]}
                    </Text>
                  ),
                )}
          </Text>
          {of ? <Text color="textQuiet">{of}</Text> : null}
        </View>
      ) : null}
      {scale && !crowded ? (
        <Text kind="small" color="textFaint" style={large ? styles.after : styles.scale}>
          {scale}
        </Text>
      ) : null}
    </View>
  );
}

function Plot({
  lane,
  range,
  width,
  upright,
  later,
  plot = PLOT,
}: {
  lane: LaneData;
  range: Range;
  width: number;
  plot?: number;
  upright: readonly number[];
  /** Where what comes after the chosen moment begins. */
  later?: AnimatedStyle<ViewStyle>;
}) {
  const theme = useTheme();
  const curves = useMemo(
    () =>
      [lane.points, lane.second ?? []].map((points) => {
        const times = points.map((point) => point.time);
        const xs = times.map((time) => ((time - range.from) / (range.to - range.from)) * width);
        const ys = points.map((point) => height(point.value, lane.top, plot));
        return paths(times, xs, ys, plot, usualStep(times) * 2.5);
      }),
    [lane, range.from, range.to, width, plot],
  );
  return (
    <View style={{ height: plot }}>
      <Across y={0} />
      {width > 0 ? (
        <Svg width={width} height={plot}>
          <Fade />
          {upright.map((time) => {
            const x = ((time - range.from) / (range.to - range.from)) * width;
            return <Line key={time} x1={x} x2={x} y1={0} y2={plot} stroke={theme.line} strokeWidth={1} />;
          })}
          <Path d={curves[0]!.area} fill="url(#area)" />
          {curves.map(({ line }, place) => (
            <Path
              key={place}
              d={line}
              fill="none"
              stroke={place ? theme.accentSecond : theme.accent}
              strokeWidth={2}
              strokeLinecap="round"
              strokeLinejoin="round"
            />
          ))}
        </Svg>
      ) : null}
      {later ? (
        <Animated.View pointerEvents="none" style={[styles.later, { width, backgroundColor: theme.stage }, later]} />
      ) : null}
    </View>
  );
}

/** One low graph on its own, such as the temperature of a graphics card. */
export function Lane({
  lane,
  range,
  at = range.to,
  sign,
}: {
  lane: LaneData;
  range: Range;
  /** The moment of its value. */
  at?: number;
  /** The value is worth a look. */
  sign?: 'warning' | 'critical';
}) {
  const [width, setWidth] = useState(0);
  const [value, of] = lane.value(at);
  return (
    <View onLayout={({ nativeEvent }) => setWidth(nativeEvent.layout.width)}>
      <Words name={lane.name} value={value} of={of} sign={sign} scale={lane.scale} onOpen={lane.onOpen} />
      <Plot lane={lane} range={range} width={width} upright={[]} />
    </View>
  );
}

/** The foot of the line. A tap on an arrow goes one step, that is one recorded value. */
export function Grip({
  held = false,
  now = false,
  onEarlier,
  onLater,
}: {
  held?: boolean;
  /** There is nothing later. */
  now?: boolean;
  onEarlier?: () => void;
  onLater?: () => void;
}) {
  const theme = useTheme();
  const arrows = (
    <View style={[styles.grip, { backgroundColor: theme.chosen }]}>
      <Pressable accessibilityRole="button" accessibilityLabel="One step earlier" onPress={onEarlier} hitSlop={{ top: 8, bottom: 8, left: 10 }}>
        <Icon name="earlier" size={18} color="onChosen" />
      </Pressable>
      <Pressable
        accessibilityRole="button"
        accessibilityLabel="One step later"
        accessibilityState={{ disabled: now }}
        disabled={now}
        onPress={onLater}
        hitSlop={{ top: 8, bottom: 8, right: 10 }}
        style={now && styles.faint}
      >
        <Icon name="next" size={18} color="onChosen" />
      </Pressable>
    </View>
  );
  return held ? <View style={[styles.gripHeld, { backgroundColor: theme.segment }]}>{arrows}</View> : arrows;
}

export type Happened = { time: number; severity: 'info' | 'warning' | 'critical' };

/** The events on the same time as the lanes above it. A dot is an event, the others have their sign. */
export function EventLane({
  events,
  range,
  width,
  onOpen,
}: {
  events: readonly Happened[];
  range: Range;
  width: number;
  onOpen?: () => void;
}) {
  const theme = useTheme();
  const x = (time: number) => ((time - range.from) / (range.to - range.from)) * width;
  return (
    <View>
      <Words name="Events" value={String(events.length)} onOpen={onOpen} />
      <View style={styles.dots}>
        {width > 0 ? (
          <Svg width={width} height={24}>
            <Line x1={0} x2={width} y1={12} y2={12} stroke={theme.line} strokeWidth={1} />
            {events.map(({ time, severity }, index) =>
              severity === 'info' ? <Circle key={index} cx={x(time)} cy={12} r={2.5} fill={theme.textQuiet} /> : null,
            )}
          </Svg>
        ) : null}
        {events.map(({ time, severity }, index) =>
          severity === 'info' || width === 0 ? null : (
            <View key={index} style={[styles.sign, { left: x(time) - 10, backgroundColor: theme.stage }]}>
              <Icon
                name={severity === 'critical' ? 'critical' : 'warning'}
                size={16}
                color={severity === 'critical' ? 'critical' : 'warning'}
              />
            </View>
          ),
        )}
      </View>
    </View>
  );
}

export function Lanes({
  range,
  lanes,
  events,
  onOpenEvents,
  ticks,
  moment,
  onMoment,
  onRest,
  onHold,
  heldLabel,
  gaps = [],
  plot: asked = PLOT,
  rows,
  grip: gripped = true,
}: {
  range: Range;
  lanes: readonly LaneData[];
  events?: readonly Happened[];
  onOpenEvents?: () => void;
  ticks: readonly Tick[];
  moment: number;
  /** At every step of the finger. */
  onMoment: (time: number) => void;
  /** When the finger rests, to ask for the list below. */
  onRest?: (time: number) => void;
  onHold?: (held: boolean) => void;
  /** Above the line while the finger is down, such as "20:41". */
  heldLabel?: (time: number) => string;
  gaps?: readonly Gap[];
  /** How high a graph is. With `fit`, as high as the room of the parent allows. */
  plot?: number | 'fit';
  /** How many lanes `fit` counts with, so that two beside each other are as high. */
  rows?: number;
  /** Whether the line has its foot on the time axis. */
  grip?: boolean;
}) {
  const theme = useTheme();
  const [{ width, height: room }, setSize] = useState({ width: 0, height: 0 });
  const words = useWordsHeight();
  const fits = asked === 'fit';
  const axisHeight = gripped ? AXIS : AXIS_ALONE;
  // What the height is, whatever the graphs are.
  const around = TOP + axisHeight + (events ? words + EVENTS + BETWEEN : 0);
  const counted = rows ?? lanes.length;
  const plot =
    asked === 'fit' ? Math.min(gripped ? PLOT : TALL_PLOT, Math.max(LOW_PLOT, Math.floor((room - around) / counted) - words - BETWEEN)) : asked;
  const x = (time: number) => ((time - range.from) / (range.to - range.from)) * width;
  // Every time that was recorded in one of the lanes: one step of the line each. The line can also
  // stand where nothing was recorded.
  const times = useMemo(() => {
    const recorded = [...new Set(lanes.flatMap((lane) => lane.points.map((point) => point.time)))].sort((a, b) => a - b);
    const step = usualStep(recorded);
    const between: number[] = [];
    for (const gap of step > 0 ? gaps : []) {
      for (let time = Math.max(range.from, gap.from) + step; time < Math.min(range.to, gap.to); time += step) {
        between.push(time);
      }
    }
    return between.length > 0 ? [...new Set([...recorded, ...between])].sort((a, b) => a - b) : recorded;
  }, [lanes, gaps, range.from, range.to]);
  const xs = times.map(x);
  const chosen = times.length ? nearest(times, moment) : -1;
  const [index, setIndex] = useState(chosen);
  const [from, setFrom] = useState(chosen);
  if (from !== chosen) {
    setFrom(chosen);
    setIndex(chosen);
  }
  const [held, setHeld] = useState(false);
  const at = useSharedValue(chosen);
  useEffect(() => at.set(chosen), [chosen, at]);

  const step = (next: number) => {
    setIndex(next);
    onMoment(times[next]!);
  };
  const hold = () => {
    setHeld(true);
    onHold?.(true);
  };
  const rest = (last: number) => {
    setHeld(false);
    onHold?.(false);
    if (last >= 0) onRest?.(times[last]!);
  };
  const move = (by: number) => {
    const next = Math.min(times.length - 1, Math.max(0, index + by));
    at.set(next);
    step(next);
    rest(next);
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
      .onStart((event) => {
        scheduleOnRN(hold);
        scrub(event.x);
      })
      .onUpdate((event) => scrub(event.x))
      .onFinalize((_, success) => {
        // Also when the gesture was taken over, so that nothing stays held.
        scheduleOnRN(rest, success ? at.get() : -1);
      }),
    Gesture.Tap().onEnd((event) => {
      scrub(event.x);
      scheduleOnRN(rest, at.get());
    }),
  );

  const line = useAnimatedStyle(() => ({ transform: [{ translateX: (xs[at.get()] ?? -10) - 0.75 }] }));
  const later = useAnimatedStyle(() => ({ transform: [{ translateX: xs[at.get()] ?? width }] }));
  const grip = useAnimatedStyle(() => ({
    transform: [{ translateX: Math.min(width - 68, Math.max(4, (xs[at.get()] ?? 0) - 28)) }],
  }));

  const label = useAnimatedStyle(() => ({
    transform: [{ translateX: Math.min(width - 80, Math.max(0, (xs[at.get()] ?? 0) - 40)) }],
  }));

  const time = times[index];
  const lane = words + plot + BETWEEN;
  const lanesHeight = lanes.length * lane;
  const lineHeight = lanesHeight + (events ? words + EVENTS + BETWEEN : 0);
  const axisAt = TOP + lineHeight;
  const upright = ticks.map((tick) => tick.time);
  // The grip stands on the time axis. A label below it would show through at its sides.
  const under = !gripped || time === undefined ? -100 : Math.min(width - 68, Math.max(4, x(time) - 28)) + 28;

  return (
    // Where the graphs fit the room, they lie in it, so that their height does not add to it.
    <View
      onLayout={({ nativeEvent }) => setSize(nativeEvent.layout)}
      style={fits && { flexGrow: 1, minHeight: around + counted * (words + LOW_PLOT + BETWEEN) }}
    >
      <GestureDetector gesture={gesture}>
        <View style={[{ height: axisAt + axisHeight }, fits && styles.lying]} collapsable={false}>
          <Animated.View pointerEvents="none" style={[styles.line, { height: lineHeight, backgroundColor: theme.chosen }, line]} />
          <View style={styles.stack}>
            {lanes.map((lane) => {
              const [value, of] = time === undefined ? [undefined, undefined] : lane.value(time);
              return (
                <View key={lane.name}>
                  <Words name={lane.name} value={value} of={of} scale={lane.scale} onOpen={lane.onOpen} />
                  <Plot lane={lane} range={range} width={width} upright={upright} later={later} plot={plot} />
                </View>
              );
            })}
            {events ? <EventLane events={events} range={range} width={width} onOpen={onOpenEvents} /> : null}
          </View>
          {/* A dot on each curve where the line crosses it. */}
          {time === undefined
            ? null
            : lanes.map(({ name, points: first, second: other, top }, place) =>
                [first, other].map((points, second) => {
                  const point = points?.[nearest(points.map((p) => p.time), time)];
                  if (!point || Math.abs(x(point.time) - x(time)) > 6) return null;
                  return (
                    <View
                      key={`${name}-${second}`}
                      pointerEvents="none"
                      style={[
                        styles.point,
                        {
                          left: x(time) - 5,
                          top: TOP + place * lane + words + height(point.value, top, plot) - 5,
                          backgroundColor: theme.chosen,
                        },
                      ]}
                    >
                      <View style={[styles.core, { backgroundColor: second ? theme.accentSecond : theme.accent }]} />
                    </View>
                  );
                }),
              )}
          {gaps.map((gap) => {
            const [from, to] = [x(Math.max(range.from, gap.from)), x(Math.min(range.to, gap.to))];
            return (
              <View key={gap.from} pointerEvents="none" style={[styles.gap, { top: TOP + lanesHeight / 2 - 23, left: (from + to) / 2 - 80 }]}>
                <GapSign label={gap.label} time={gap.time} ground="stage" narrow={to - from < 100} />
              </View>
            );
          })}
          {held && heldLabel && time !== undefined ? (
            <Animated.View pointerEvents="none" style={[styles.held, label]}>
              <Moment time={heldLabel(time)} />
            </Animated.View>
          ) : null}
          <View
            style={[styles.axis, { top: axisAt }]}
            // Without the grip and its two buttons, a screen reader steps on the axis.
            {...(gripped
              ? null
              : {
                  accessible: true,
                  accessibilityRole: 'adjustable' as const,
                  accessibilityLabel: 'Moment',
                  accessibilityValue: { text: time === undefined ? '' : heldLabel?.(time) },
                  accessibilityActions: [{ name: 'increment' }, { name: 'decrement' }],
                  onAccessibilityAction: ({ nativeEvent }: { nativeEvent: { actionName: string } }) =>
                    move(nativeEvent.actionName === 'increment' ? 1 : -1),
                })}
          >
            <TimeAxis range={range} ticks={ticks.filter((tick) => Math.abs(x(tick.time) - under) >= 52)} width={width} />
          </View>
          {gripped ? (
            <Animated.View style={[styles.gripPlace, { top: axisAt - (held ? 4 : 0) }, grip]}>
              <Grip held={held} now={index >= times.length - 1} onEarlier={() => move(-1)} onLater={() => move(1)} />
            </Animated.View>
          ) : null}
        </View>
      </GestureDetector>
    </View>
  );
}

const styles = StyleSheet.create({
  words: { flexDirection: 'row', alignItems: 'center', paddingHorizontal: space.margin },
  name: { minWidth: 124, flexDirection: 'row', alignItems: 'center', gap: 5 },
  close: { minWidth: 0, marginRight: 8 },
  value: { flexShrink: 1, minHeight: 24, flexDirection: 'row', alignItems: 'center', gap: 5, paddingLeft: 5, paddingRight: 6 },
  stack: { paddingTop: TOP, gap: BETWEEN },
  scale: { position: 'absolute', right: space.margin },
  shrinks: { flexShrink: 1 },
  after: { marginLeft: 'auto' },
  later: { position: 'absolute', left: 0, top: 1, bottom: 0, opacity: 0.6 },
  line: { position: 'absolute', left: 0, top: TOP, width: 1.5 },
  dots: { height: EVENTS },
  sign: { position: 'absolute', top: 2, width: 20, height: 20, borderRadius: 10, alignItems: 'center', justifyContent: 'center' },
  point: { position: 'absolute', width: 10, height: 10, borderRadius: 5, alignItems: 'center', justifyContent: 'center' },
  core: { width: 5, height: 5, borderRadius: 2.5 },
  gap: { position: 'absolute', width: 160, alignItems: 'center' },
  axis: { position: 'absolute', left: 0, right: 0 },
  lying: { position: 'absolute', left: 0, right: 0, top: 0 },
  gripPlace: { position: 'absolute', left: 0 },
  held: { position: 'absolute', left: 0, top: -TOP, width: 80, alignItems: 'center' },
  grip: { width: 56, height: 32, borderRadius: 16, flexDirection: 'row', alignItems: 'center', justifyContent: 'center', gap: 4 },
  gripHeld: { borderRadius: 20, padding: 4, marginLeft: -8 },
  faint: { opacity: 0.3 },
});
