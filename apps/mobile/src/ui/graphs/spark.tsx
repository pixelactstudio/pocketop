// The small line of a measurement, such as the CPU of the last 24 hours in a row of a machine.
import Svg, { Path } from 'react-native-svg';

import { useTheme } from '../theme.ts';
import { Fade } from './frame.tsx';
import { paths, usualStep, type Point } from './path.ts';

export function Spark({
  points,
  range,
  top = 100,
  width = 92,
  height = 48,
  old = false,
}: {
  points: readonly Point[];
  range: { from: number; to: number };
  top?: number;
  /** 92 by 48 in a machine row, 72 by 36 in a small one. */
  width?: number;
  height?: number;
  old?: boolean;
}) {
  const theme = useTheme();
  const times = points.map((point) => point.time);
  // A line that is 1.8 wide stays inside, also at zero.
  const xs = times.map((time) => 1 + ((time - range.from) / (range.to - range.from)) * (width - 2));
  const ys = points.map((point) => height - 1 - Math.min(1, Math.max(0, point.value / (top || 1))) * (height - 2));
  const { line, area } = paths(times, xs, ys, height - 1, usualStep(times) * 2.5);
  return (
    <Svg width={width} height={height}>
      <Fade color={old ? 'old' : 'accent'} />
      <Path d={area} fill="url(#area)" />
      <Path d={line} fill="none" stroke={theme[old ? 'old' : 'accent']} strokeWidth={1.8} strokeLinecap="round" strokeLinejoin="round" />
    </Svg>
  );
}
