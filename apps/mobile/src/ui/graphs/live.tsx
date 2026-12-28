// The graph on the stage: one value a second, moving evenly to the left, empty at first. It moves by
// about 18 pixels a second, so it is only drawn when it is one further, and not with every frame.
import { memo, useLayoutEffect, useMemo, useRef, useState, type ComponentRef } from 'react';
import { PixelRatio, StyleSheet, View } from 'react-native';
import Animated, { useAnimatedProps, useAnimatedStyle, useSharedValue, type SharedValue } from 'react-native-reanimated';
import { scheduleOnUI } from 'react-native-worklets';
import Svg, { Path, type PathProps } from 'react-native-svg';

import { useScrolledOff } from '../fold.tsx';
import { MS, useReducedMotion } from '../motion.ts';
import { Text } from '../text.tsx';
import { LAYERS, space, useTheme } from '../theme.ts';
import { isAway } from '../touched.ts';
import { Across, Fade, LimitLine, ScaleText } from './frame.tsx';
import { inSteps, passes, paths, stack, type Sample } from './path.ts';

export type { Sample };

/** The values of the last minute fill the width. */
const SPAN = 60_000;

/** How high a value stands between the foot and the upper line. */
const partOf = (value: number, bottom: number, top: number) => Math.min(1, Math.max(0, (value - bottom) / (top - bottom || 1)));

const AnimatedPath = Animated.createAnimatedComponent(Path);

// Its path comes from `all`, so it need not render with each value.
const Moving = memo(function Moving({ all, index, ...look }: PathProps & { all: SharedValue<string[]>; index: number }) {
  const props = useAnimatedProps(() => ({ d: all.get()[index] ?? '' }));
  return <AnimatedPath animatedProps={props} {...look} />;
});

/**
 * The picture that moves. There are two, which take turns: a new path can arrive a frame later than
 * the move back to where it begins, so it is drawn into the hidden one and shown a moment later.
 */
const Drawing = memo(function Drawing({
  width,
  height,
  count,
  layers,
  old,
  ground,
  all,
  turn,
  shown,
  shift,
}: {
  width: number;
  height: number;
  count: number;
  layers: boolean;
  old: boolean;
  ground: 'stage' | 'sheet';
  all: SharedValue<string[]>;
  /** Which of the two this is, and which one is seen. */
  turn: number;
  shown: SharedValue<number>;
  shift: SharedValue<number>;
}) {
  const theme = useTheme();
  const moving = useAnimatedStyle(() => ({ opacity: shown.get() === turn ? 1 : 0, transform: [{ translateX: -shift.get() }] }));
  return (
    // A little wider than the graph, because the newest value comes in from the right.
    <Animated.View style={[styles.turn, { width: width * 1.1, height }, moving]}>
      <Svg width={width * 1.1} height={height}>
        <Fade color={old ? 'old' : 'accent'} />
        {Array.from({ length: count }, (_, part) =>
          layers ? (
            <Moving key={part} all={all} index={part * 2 + 1} fill={theme[LAYERS[part === count - 1 ? 5 : part]!]} />
          ) : part === 0 ? (
            <Moving key="area" all={all} index={1} fill="url(#area)" />
          ) : null,
        )}
        {Array.from({ length: count }, (_, part) =>
          layers && part === 0 ? null : (
            <Moving
              key={`line-${part}`}
              all={all}
              index={part * 2}
              fill="none"
              stroke={layers ? theme[ground] : theme[old ? 'old' : part ? 'accentSecond' : 'accent']}
              strokeWidth={layers ? 1.5 : 2.5}
              strokeLinecap="round"
              strokeLinejoin="round"
            />
          ),
        )}
      </Svg>
    </Animated.View>
  );
});

export function LiveGraph({
  samples,
  top,
  layers = false,
  tall = false,
  old = false,
  scale,
  times = ['1 min ago', '30 s ago', 'Now'],
  ground = 'stage',
  bottom = 0,
  limit,
  label,
}: {
  /** The newest last. With \`layers\`, the parts of each are given the largest first, the rest last. */
  samples: readonly Sample[];
  /** The value at the upper line. A share goes to 100 also on a machine that does nothing. */
  top: number;
  layers?: boolean;
  /** For the layers of the memory, where the parts are the subject. */
  tall?: boolean;
  /** The connection was lost: grey, and clock times in \`times\`. */
  old?: boolean;
  /** Without it, the graph has no scale. */
  scale?: { upper: string; middle?: string; lower?: string };
  /** Below the left edge, the middle and the right edge. */
  times?: readonly [string, string, string];
  /** What lies behind the layers, for the gaps between them. */
  ground?: 'stage' | 'sheet';
  /** The value at the foot, such as 30 for a temperature. */
  bottom?: number;
  /** A dashed line, such as the limit of a sensor. */
  limit?: { value: number; label?: string };
  /** What the graph shows, in words, such as "CPU over the last minute, between 3 and 92 percent". */
  label: string;
}) {
  const still = useReducedMotion();
  const [width, setWidth] = useState(0);
  const height = tall ? 264 : 176;
  const upper = 22;

  const drawn = useMemo(() => {
    const last = samples.at(-1)?.time ?? 0;
    const shown = samples.filter((sample) => sample.time > last - SPAN - 3000);
    const times = shown.map((sample) => sample.time);
    // How far the drawing moves until the next value: as far as the newest value is from the one before.
    const way = shown.length > 1 ? Math.min(3000, last - times.at(-2)!) : 0;
    const distance = (way / SPAN) * width;
    const xs = times.map((time) => width - ((last - time) / SPAN) * width + distance);
    const count = Math.max(0, ...shown.map((sample) => sample.values.length));
    const parts = Array.from({ length: count }, (_, part) => shown.map((sample) => sample.values[part] ?? null));
    const lines = (layers ? stack(parts) : parts).map((values) =>
      values.map((value) => (value === null ? null : height - partOf(value, bottom, top) * height)),
    );
    const list = lines.map((ys) => paths(times, xs, ys, height, 2500));
    // The word of the middle line stands at the right, above it, and gives way to a line.
    const covered = lines.some((ys) =>
      passes(xs, ys, [width - 52, width + distance], [height / 2 - 22, height / 2 - 2]),
    );
    return { count, distance, list: list.flatMap(({ line, area }) => [line, area]), last, covered };
  }, [samples, top, bottom, layers, width, height]);

  const first = useSharedValue<string[]>([]);
  const second = useSharedValue<string[]>([]);
  const shown = useSharedValue(0);
  const shift = useSharedValue(0);
  // The hidden one, which is drawn next.
  const hidden = useRef(1);
  const box = useRef<ComponentRef<typeof View>>(null);
  const off = useScrolledOff(box);
  useLayoutEffect(() => {
    // Out of sight nothing moves and nothing is drawn, which spares the battery.
    if (off) return;
    const turn = hidden.current;
    (turn ? second : first).set(drawn.list);
    let stop: (() => void) | undefined;
    const show = () => {
      hidden.current = 1 - turn;
      // When nobody has touched the app for a while, one picture for each value has to do.
      const moves = !still && !isAway();
      const start = moves ? 0 : drawn.distance;
      scheduleOnUI(() => {
        'worklet';
        shown.value = turn;
        shift.value = start;
      });
      if (!moves) return;
      const pixels = Math.max(1, Math.round(PixelRatio.getPixelSizeForLayoutSize(drawn.distance)));
      stop = inSteps(pixels, MS.value, (step) => shift.set((drawn.distance * step) / pixels));
    };
    // Two frames, and the new path is there.
    let frame = requestAnimationFrame(() => {
      frame = requestAnimationFrame(show);
    });
    return () => {
      cancelAnimationFrame(frame);
      stop?.();
    };
  }, [drawn, still, off, first, second, shown, shift]);

  return (
    <View
      ref={box}
      accessible
      accessibilityRole="image"
      accessibilityLabel={label}
      onLayout={({ nativeEvent }) => setWidth(nativeEvent.layout.width)}
    >
      <View style={{ height: upper + height }}>
        <Across y={upper} />
        {tall ? null : <Across y={upper + height / 2} />}
        {tall ? null : <Across y={upper + height - 1} />}
        <View style={[styles.drawing, { top: upper, height }]}>
          {width > 0 ? (
            [first, second].map((all, turn) => (
              <Drawing
                key={turn}
                width={width}
                height={height}
                count={drawn.count}
                layers={layers}
                old={old}
                ground={ground}
                all={all}
                turn={turn}
                shown={shown}
                shift={shift}
              />
            ))
          ) : null}
        </View>
        {limit ? <LimitLine y={upper + height - partOf(limit.value, bottom, top) * height} label={limit.label} /> : null}
        {scale ? <ScaleText text={scale.upper} y={2} /> : null}
        {scale?.middle && !drawn.covered ? <ScaleText text={scale.middle} y={upper + height / 2 - 20} /> : null}
        {scale?.lower ? <ScaleText text={scale.lower} y={upper + height - 20} /> : null}
      </View>
      <View style={styles.times}>
        {times.map((time, place) => (
          <Text
            key={place}
            kind="small"
            color="textFaint"
            maxFontSizeMultiplier={1.3}
            style={[styles.time, place === 1 && styles.middle, place === 2 && styles.end]}
          >
            {time}
          </Text>
        ))}
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  drawing: { position: 'absolute', left: 0, right: 0, overflow: 'hidden' },
  turn: { position: 'absolute', left: 0, top: 0 },
  times: { flexDirection: 'row', paddingHorizontal: space.margin, paddingTop: 8 },
  time: { flex: 1 },
  middle: { textAlign: 'center' },
  end: { textAlign: 'right' },
});
