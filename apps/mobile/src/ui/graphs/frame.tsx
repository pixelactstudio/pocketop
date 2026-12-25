// What all graphs share: the area under a line, scales, times, keys, gaps and figures.
import { StyleSheet, View } from 'react-native';
import { Defs, LinearGradient, Stop } from 'react-native-svg';

import { Icon } from '../icon.tsx';
import { Text } from '../text.tsx';
import { radius, space, useTheme, type Color } from '../theme.ts';

/** The area below a line, at the line, running out at the foot. Fill with \`url(#area)\`. */
export function Fade({ color = 'accent', id = 'area' }: { color?: 'accent' | 'old' | 'charging'; id?: string }) {
  const theme = useTheme();
  const from = color === 'old' ? theme.oldFrom : color === 'charging' ? `${theme.charging}4d` : theme.fadeFrom;
  return (
    <Defs>
      <LinearGradient id={id} x1="0" y1="0" x2="0" y2="1">
        <Stop offset="0" stopColor={from.slice(0, 7)} stopOpacity={parseInt(from.slice(7), 16) / 255} />
        <Stop offset="1" stopColor={from.slice(0, 7)} stopOpacity={0} />
      </LinearGradient>
    </Defs>
  );
}

/** A thin line across the whole graph. */
export function Across({ y, color = 'line' }: { y: number; color?: Color }) {
  const theme = useTheme();
  return <View style={[styles.across, { top: y, backgroundColor: theme[color] }]} />;
}

/** A dashed line at a limit, with what it is called below it. */
export function LimitLine({ y, label, side = 'right' }: { y: number; label?: string; side?: 'left' | 'right' }) {
  const theme = useTheme();
  return (
    <>
      <View pointerEvents="none" style={[styles.limit, { top: y - 1, borderColor: theme.warningFill }]} />
      {label ? <ScaleText text={label} y={y + 4} side={side} /> : null}
    </>
  );
}

/** A value of the scale, small and grey, above its line. */
export function ScaleText({ text, y, side = 'right' }: { text: string; y: number; side?: 'left' | 'right' }) {
  return (
    <Text kind="small" color="textFaint" style={[styles.scale, { top: y }, side === 'left' ? styles.atLeft : styles.atRight]}>
      {text}
    </Text>
  );
}

export type Tick = {
  time: number;
  label: string;
  /** \`left\` starts at its time, \`right\` ends there. */
  align?: 'left' | 'right';
};

/** Clock times below recorded values. */
/** Room for a date such as `25 Nov` in text a third larger than usual. */
const TICK = 64;

export function TimeAxis({ range, ticks, width }: { range: { from: number; to: number }; ticks: readonly Tick[]; width: number }) {
  return (
    <View style={styles.axis} importantForAccessibility="no-hide-descendants">
      {width > 0
        ? ticks.map(({ time, label, align }) => {
            const x = ((time - range.from) / (range.to - range.from)) * width;
            const left = align === 'left' ? Math.max(space.margin, x) : align === 'right' ? Math.min(width - space.margin, x) - TICK : x - TICK / 2;
            return (
              <Text
                key={time}
                kind="small"
                color="textFaint"
                numberOfLines={1}
                maxFontSizeMultiplier={1.3}
                style={[styles.tick, { left, textAlign: align ?? 'center' }]}
              >
                {label}
              </Text>
            );
          })
        : null}
    </View>
  );
}

export type KeyColor = 'layer1' | 'layer2' | 'layer3' | 'layer4' | 'layer5' | 'layerRest' | 'accent' | 'accentSecond' | 'warningFill' | 'critical' | 'charging';

/** The colour of a part in a graph, before its name. \`limit\` is the upright line of a mark. */
export function Key({ color }: { color: KeyColor | 'limit' }) {
  const theme = useTheme();
  if (color === 'limit') {
    return (
      <View style={styles.key}>
        <View style={[styles.mark, { backgroundColor: theme.chosen }]} />
      </View>
    );
  }
  return <View style={[styles.key, { backgroundColor: theme[color] }]} />;
}

/** Above a graph with two kinds of values: what the colours mean. */
export function KeyLine({ entries }: { entries: readonly { color: KeyColor | 'limit'; name: string }[] }) {
  return (
    <View style={styles.keys}>
      {entries.map(({ color, name }) => (
        <View key={name} style={styles.entry}>
          <Key color={color} />
          <Text color="textQuiet">{name}</Text>
        </View>
      ))}
    </View>
  );
}

export type FigureOfRange = {
  name: string;
  value: string;
  unit?: string;
  /** When the graph has two lines. */
  second?: { value: string; unit?: string };
  /** When the figure is one of the two colours of the graph below. */
  color?: KeyColor;
};

/** Two figures about the chosen span, such as average and peak. */
export function TwoFigures({ figures }: { figures: readonly [FigureOfRange, FigureOfRange] }) {
  return (
    <View style={styles.figures}>
      {figures.map(({ name, value, unit, second, color }) => (
        <View
          key={name}
          accessible
          accessibilityLabel={[name, value, unit, second?.value, second?.unit].filter(Boolean).join(' ')}
          style={styles.figure}
        >
          <View style={styles.entry}>
            {color ? <Key color={color} /> : null}
            <Text color="textQuiet" numberOfLines={1}>
              {name}
            </Text>
          </View>
          <View style={styles.value}>
            <Text kind="figure">{value}</Text>
            {unit ? <Text color="textQuiet">{unit}</Text> : null}
          </View>
          {second ? <Text color="textQuiet">{[second.value, second.unit].filter(Boolean).join(' ')}</Text> : null}
        </View>
      ))}
    </View>
  );
}

/** Says in the middle of a gap why nothing was recorded, and when. Narrow: only the moon. */
export function GapSign({
  label,
  time,
  ground,
  narrow = false,
}: {
  label: string;
  time?: string;
  ground: 'stage' | 'sheet';
  narrow?: boolean;
}) {
  const theme = useTheme();
  return (
    <View
      accessible
      accessibilityLabel={[label, time].filter(Boolean).join(', ')}
      style={[styles.gap, { backgroundColor: theme[ground] }, narrow && styles.narrow]}
    >
      <View style={styles.gapLine}>
        <Icon name="asleep" size={14} color="textQuiet" />
        {narrow ? null : (
          <Text kind="secondLineMedium" color="textQuiet">
            {label}
          </Text>
        )}
      </View>
      {narrow || !time ? null : (
        <Text kind="small" color="textFaint">
          {time}
        </Text>
      )}
    </View>
  );
}

const styles = StyleSheet.create({
  across: { position: 'absolute', left: 0, right: 0, height: 1 },
  limit: { position: 'absolute', left: 0, right: 0, height: 0, borderTopWidth: 1.5, borderStyle: 'dashed' },
  scale: { position: 'absolute' },
  atLeft: { left: space.margin },
  atRight: { right: space.margin },
  axis: { height: 28 },
  tick: { position: 'absolute', top: 8, width: TICK },
  key: { width: 10, height: 10, borderRadius: 3 },
  mark: { position: 'absolute', left: 4, top: -2, width: 2, height: 14, borderRadius: 1 },
  keys: { flexDirection: 'row', flexWrap: 'wrap', columnGap: space.margin, paddingHorizontal: space.margin },
  entry: { flexDirection: 'row', alignItems: 'center', gap: 6 },
  figures: { flexDirection: 'row', gap: space.margin, paddingHorizontal: space.margin },
  figure: { flex: 1, gap: 2 },
  value: { flexDirection: 'row', alignItems: 'baseline', gap: 5 },
  gap: { alignItems: 'center', borderRadius: radius.mark, paddingVertical: 6, paddingHorizontal: 10 },
  narrow: { paddingHorizontal: 4 },
  gapLine: { flexDirection: 'row', alignItems: 'center', gap: 5 },
});
