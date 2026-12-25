// What is to come: a dashed line from now to where it is expected to reach, such as a battery until
// it is empty.
import { useState } from 'react';
import { StyleSheet, View } from 'react-native';
import Svg, { Path } from 'react-native-svg';

import { Text } from '../text.tsx';
import { space, useTheme } from '../theme.ts';
import { Across, Fade, ScaleText } from './frame.tsx';

const HEIGHT = 176;
const UPPER = 22;

export function AheadGraph({
  from,
  to,
  charging = false,
  times,
  label,
}: {
  /** In percent, now and at the end. */
  from: number;
  to: number;
  charging?: boolean;
  /** Below the left edge, the middle and the right edge. */
  times: readonly [string, string, string];
  /** What the graph shows, in words. */
  label: string;
}) {
  const theme = useTheme();
  const [width, setWidth] = useState(0);
  const y = (percent: number) => UPPER + HEIGHT - (Math.min(100, Math.max(0, percent)) / 100) * HEIGHT;
  const color = charging ? 'charging' : 'accent';
  const line = `M0 ${y(from)}L${width} ${y(to)}`;
  return (
    <View
      accessible
      accessibilityRole="image"
      accessibilityLabel={label}
      onLayout={({ nativeEvent }) => setWidth(nativeEvent.layout.width)}
    >
      <View style={{ height: UPPER + HEIGHT }}>
        <Across y={UPPER} />
        <Across y={UPPER + HEIGHT / 2} />
        <Across y={UPPER + HEIGHT - 1} />
        {width > 0 ? (
          <Svg width={width} height={UPPER + HEIGHT}>
            <Fade color={color} />
            <Path d={`${line}L${width} ${UPPER + HEIGHT}L0 ${UPPER + HEIGHT}Z`} fill="url(#area)" />
            <Path d={line} stroke={theme[color]} strokeWidth={2.5} strokeDasharray="7 6" fill="none" />
          </Svg>
        ) : null}
        <ScaleText text="100%" y={2} />
        <ScaleText text="50%" y={UPPER + HEIGHT / 2 - 20} />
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
  times: { flexDirection: 'row', paddingHorizontal: space.margin, paddingTop: 8 },
  time: { flex: 1 },
  middle: { textAlign: 'center' },
  end: { textAlign: 'right' },
});
