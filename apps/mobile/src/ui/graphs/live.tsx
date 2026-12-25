// The graph on the stage: one value a second, moving evenly to the left, empty at first. It moves by
// about 18 pixels a second, so it is only drawn when it is one further, and not with every frame.
import { useLayoutEffect, useMemo, useRef, useState, type ComponentRef } from 'react';
import { PixelRatio, StyleSheet, View } from 'react-native';
import Animated, {
  cancelAnimation,
  Easing,
  useAnimatedProps,
  useAnimatedStyle,
  useSharedValue,
  withTiming,
  type SharedValue,
} from 'react-native-reanimated';
import Svg, { Path, type PathProps } from 'react-native-svg';

import { useCovered } from '../fold.tsx';
import { MS, useReducedMotion } from '../motion.ts';
import { Text } from '../text.tsx';
import { LAYERS, space, useTheme } from '../theme.ts';
import { isAway } from '../touched.ts';
import { Across, Fade, LimitLine, ScaleText } from './frame.tsx';
import { passes, paths, stack, type Sample } from './path.ts';

export type { Sample };

/** The values of the last minute fill the width. */
const SPAN = 60_000;

/** How high a value stands between the foot and the upper line. */
const partOf = (value: number, bottom: number, top: number) => Math.min(1, Math.max(0, (value - bottom) / (top - bottom || 1)));

const AnimatedPath = Animated.createAnimatedComponent(Path);

function Moving({ all, index, ...look }: PathProps & { all: SharedValue<string[]>; index: number }) {
  const props = useAnimatedProps(() => ({ d: all.get()[index] ?? '' }));
  return <AnimatedPath animatedProps={props} {...look} />;
}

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
  const theme = useTheme();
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

  const all = useSharedValue<string[]>([]);
  const shift = useSharedValue(0);
  const box = useRef<ComponentRef<typeof View>>(null);
  const covered = useCovered(box);
  useLayoutEffect(() => {
    // Under the sheet nothing moves and nothing is drawn, which spares the battery.
    if (covered) {
      cancelAnimation(shift);
      return;
    }
    all.set(drawn.list);
    // When nobody has touched the app for a while, one picture for each value has to do.
    if (still || isAway()) {
      shift.set(drawn.distance);
      return;
    }
    const pixels = Math.max(1, Math.round(PixelRatio.getPixelSizeForLayoutSize(drawn.distance)));
    shift.set(0);
    shift.set(withTiming(drawn.distance, { duration: MS.value, easing: Easing.steps(pixels, false) }));
  }, [drawn, still, covered, all, shift]);
  const moving = useAnimatedStyle(() => ({ transform: [{ translateX: -shift.get() }] }));

  const color = old ? 'old' : 'accent';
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
            // A little wider than the graph, because the newest value comes in from the right.
            <Animated.View style={[{ width: width * 1.1, height }, moving]}>
              <Svg width={width * 1.1} height={height}>
                <Fade color={color} />
                {Array.from({ length: drawn.count }, (_, part) =>
                  layers ? (
                    <Moving
                      key={part}
                      all={all}
                      index={part * 2 + 1}
                      fill={theme[LAYERS[part === drawn.count - 1 ? 5 : part]!]}
                    />
                  ) : part === 0 ? (
                    <Moving key="area" all={all} index={1} fill="url(#area)" />
                  ) : null,
                )}
                {Array.from({ length: drawn.count }, (_, part) =>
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
  times: { flexDirection: 'row', paddingHorizontal: space.margin, paddingTop: 8 },
  time: { flex: 1 },
  middle: { textAlign: 'center' },
  end: { textAlign: 'right' },
});
