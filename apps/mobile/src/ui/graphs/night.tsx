// The one large graph of the night watch: drawn once for each value, without scales and movement.
import { useMemo } from 'react';
import Svg, { Path } from 'react-native-svg';

import { useTheme } from '../theme.ts';
import { Fade } from './frame.tsx';
import { paths, type Point } from './path.ts';

const SPAN = 60_000;

/** `values` in percent, the newest last. */
export function NightGraph({ values, width, height, old }: { values: readonly Point[]; width: number; height: number; old: boolean }) {
  const theme = useTheme();
  const { line, area } = useMemo(() => {
    const last = values.at(-1)?.time ?? 0;
    const times = values.map(({ time }) => time);
    return paths(
      times,
      times.map((time) => width - ((last - time) / SPAN) * width),
      values.map(({ value }) => height * (1 - Math.min(100, value) / 100)),
      height,
      2500,
    );
  }, [values, width, height]);
  return (
    <Svg width={width} height={height} opacity={0.75}>
      <Fade color={old ? 'old' : 'accent'} />
      <Path d={area} fill="url(#area)" />
      <Path d={line} fill="none" stroke={theme[old ? 'old' : 'accent']} strokeWidth={3} strokeLinecap="round" strokeLinejoin="round" />
    </Svg>
  );
}
