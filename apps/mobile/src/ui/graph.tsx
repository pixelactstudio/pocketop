import type { Point, TimeRange } from '@pocketop/protocol';
import { useState } from 'react';
import { Pressable, StyleSheet, View } from 'react-native';
import Svg, { Circle, Line, Path } from 'react-native-svg';

import { TREND_MS, type Sample } from '../lib/live.ts';
import { draw, nearest, niceTop } from '../lib/series.ts';
import { styles as shared, Text } from './kit.tsx';
import { useColors, type Colors } from './theme.ts';

/** The highest value is a percentage, a rate in bytes, or any other number. */
type Scale = 'percent' | 'bytes' | 'number';

function topOf(scale: Scale, points: Point[]): number {
  if (scale === 'percent') return 100;
  let highest = 0;
  for (const point of points) highest = Math.max(highest, point.peak);
  return niceTop(highest, scale === 'bytes' ? 1024 : 10);
}

type LineColor = 'first' | 'second';

function Plot({
  lines,
  range,
  top,
  width,
  height,
}: {
  lines: { color: LineColor; points: Point[] }[];
  range: TimeRange;
  top: number;
  width: number;
  height: number;
}) {
  const colors = useColors();
  return lines.map(({ color, points }) => {
    const { line, peaks } = draw(points, { width, height, range, top });
    return [
      <Path key={`${color}-peaks`} d={peaks} fill={colors[color]} fillOpacity={0.14} />,
      <Path
        key={color}
        d={line}
        fill="none"
        stroke={colors[color]}
        strokeWidth={2}
        strokeLinecap="round"
        strokeLinejoin="round"
      />,
    ];
  });
}

/** The last two minutes, growing from the right. The number next to it carries the meaning. */
export function Trend({
  samples,
  lines,
  scale,
  height = 48,
}: {
  samples: Sample[];
  lines: { of: Exclude<keyof Sample, 'time'>; color: LineColor }[];
  scale: Scale;
  height?: number;
}) {
  const [width, setWidth] = useState(0);
  const to = samples.at(-1)?.time ?? 0;
  const series = lines.map(({ of, color }) => ({
    color,
    points: samples.flatMap((sample) => {
      const value = sample[of];
      return value === null ? [] : [{ time: sample.time, average: value, peak: value }];
    }),
  }));
  const top = topOf(scale, series.flatMap(({ points }) => points));
  return (
    <View
      accessible={false}
      importantForAccessibility="no-hide-descendants"
      onLayout={({ nativeEvent }) => setWidth(nativeEvent.layout.width)}
      style={{ height }}
    >
      {width > 0 ? (
        <Svg width={width} height={height}>
          <Plot lines={series} range={{ from: to - TREND_MS, to }} top={top} width={width} height={height - 1} />
        </Svg>
      ) : null}
    </View>
  );
}

export type ChartLine = { name: string; color: LineColor; points: Point[] };

const CHART_HEIGHT = 104;

/** One metric over a range. A tap selects a moment, which all charts of a screen share. */
export function Chart({
  title,
  lines,
  range,
  scale,
  format,
  selected,
  onSelect,
}: {
  title: string;
  lines: ChartLine[];
  range: TimeRange;
  scale: Scale;
  format: (value: number) => string;
  selected: number | null;
  onSelect: (time: number) => void;
}) {
  const colors = useColors();
  const [width, setWidth] = useState(0);
  const all = lines.flatMap(({ points }) => points);
  const top = topOf(scale, all);
  const x = (time: number) => ((time - range.from) / (range.to - range.from)) * width;
  const y = (value: number) => CHART_HEIGHT - Math.min(1, value / top) * CHART_HEIGHT;
  const values = lines.map(({ name, color, points }) => {
    const point = selected === null ? null : nearest(points, selected);
    const average = points.reduce((total, { average }) => total + average, 0) / (points.length || 1);
    const peak = points.reduce((highest, { peak }) => Math.max(highest, peak), 0);
    return {
      name,
      color,
      point,
      text: point ? format(point.average) : `${format(average)} avg · ${format(peak)} peak`,
    };
  });

  return (
    <View style={styles.chart}>
      <View
        accessible
        accessibilityLabel={`${title}: ${values.map(({ name, text }) => `${name} ${text}`).join(', ')}`}
      >
        <Text strong>{title}</Text>
        <View style={styles.legend}>
          {values.map(({ name, color, text }) => (
            <View key={name} style={shared.row}>
              {lines.length > 1 ? <View style={[styles.key, { backgroundColor: colors[color] }]} /> : null}
              <Text size="small" color="muted">
                {lines.length > 1 ? `${name} ${text}` : text}
              </Text>
            </View>
          ))}
        </View>
      </View>
      <Pressable
        accessible={false}
        onLayout={({ nativeEvent }) => setWidth(nativeEvent.layout.width)}
        onPress={({ nativeEvent }) => {
          const time = range.from + (nativeEvent.locationX / width) * (range.to - range.from);
          const point = nearest(all, time);
          if (point) onSelect(point.time);
        }}
        style={{ height: CHART_HEIGHT }}
      >
        {width > 0 ? (
          <View pointerEvents="none">
            <Svg width={width} height={CHART_HEIGHT}>
              {[0.5, CHART_HEIGHT / 2, CHART_HEIGHT - 0.5].map((height) => (
                <Line key={height} x1={0} x2={width} y1={height} y2={height} stroke={colors.line} strokeWidth={1} />
              ))}
              <Plot lines={lines} range={range} top={top} width={width} height={CHART_HEIGHT} />
              {selected === null ? null : (
                <Line
                  x1={x(selected)}
                  x2={x(selected)}
                  y1={0}
                  y2={CHART_HEIGHT}
                  stroke={colors.muted}
                  strokeWidth={1}
                />
              )}
              {values.map(({ name, color, point }) =>
                point ? (
                  <Circle
                    key={name}
                    cx={x(point.time)}
                    cy={y(point.average)}
                    r={5}
                    fill={colors[color]}
                    stroke={colors.surface}
                    strokeWidth={2}
                  />
                ) : null,
              )}
            </Svg>
            <Text size="small" color="muted" style={styles.top} accessible={false}>
              {format(top)}
            </Text>
          </View>
        ) : null}
      </Pressable>
    </View>
  );
}

/** One bar per core. */
export function Cores({ cores }: { cores: number[] }) {
  const colors: Colors = useColors();
  return (
    <View
      accessible
      accessibilityLabel={`${cores.length} cores, the busiest at ${Math.max(0, ...cores).toFixed(0)} percent`}
      style={styles.cores}
    >
      {cores.map((usage, core) => (
        <View key={core} style={[styles.core, { backgroundColor: colors.line }]}>
          <View
            style={{
              height: `${Math.min(100, Math.max(0, usage))}%`,
              backgroundColor: colors.first,
              borderRadius: 2,
            }}
          />
        </View>
      ))}
    </View>
  );
}

const styles = StyleSheet.create({
  chart: { gap: 8 },
  legend: { flexDirection: 'row', flexWrap: 'wrap', columnGap: 16 },
  key: { width: 10, height: 10, borderRadius: 5 },
  top: { position: 'absolute', top: 2, right: 4 },
  cores: { flexDirection: 'row', gap: 2, height: 36 },
  core: { flex: 1, maxWidth: 24, justifyContent: 'flex-end', borderRadius: 2, overflow: 'hidden' },
});
